//! Atlas Link groups (TODO.md §8.1): players whose markers stay in step. A player using an unbound
//! Atlas Link binds it to themselves (a group of one); another player using that Link joins the
//! group. Members' markers are merged, and from then on every marker edit reaches every member:
//! at once for those online, when they next join for those away (the group keeps the shared set).
//! A member unlinks from the Atlas screen.

use super::markers::{Atlas, Edit};
use super::net::{self, LinkState};
use super::records::{LINK_ITEM, LINK_KEY, merge, Take};
use super::shared;
use mod_api::{Hand, PlayerRef, ServerHost, Text};

fn online(host: &mut dyn ServerHost, uuid: u128) -> Option<PlayerRef> {
    host.player(uuid)
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.tell(host, Text::literal(line.to_owned()));
}

/// Tell `player` whom they are linked with.
pub fn send_state(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(t) = net::TOKENS.get() else { return };
    let members = shared::with(host, |s| {
        (
            s.group_of(player.uuid())
                .map(|g| g.members.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>())
                .unwrap_or_default(),
            false,
        )
    });
    let _ = t.link_state.send(host, player, &LinkState { members });
}

/// The union of two marker sets, `a`'s first, without duplicates.
fn union(a: &Atlas, b: &Atlas) -> Atlas {
    let mut out = a.clone();
    merge(&mut out, &b.markers, Take::All, false);
    out
}

/// A member's markers brought up to date with their group's: the group has seen every edit since,
/// so its copy of a marker they both have is the newer one (its name, its icon, its colour).
fn catch_up(own: &Atlas, group: &Atlas) -> Atlas {
    let mut out = own.clone();
    for m in &mut out.markers {
        if let Some(newer) = group.markers.iter().find(|g| g.id == m.id) {
            *m = newer.clone();
        }
    }
    union(&out, group)
}

/// Give every online member of `player`'s group (and the group) the marker set `atlas`.
fn share(host: &mut dyn ServerHost, player: PlayerRef, atlas: &Atlas) {
    let members = shared::with(host, |s| match s.group_of_mut(player.uuid()) {
        Some(g) => {
            g.markers = atlas.markers.clone();
            (g.members.iter().map(|(p, _)| *p).collect::<Vec<_>>(), true)
        }
        None => (Vec::new(), false),
    });
    for uuid in members {
        if uuid == player.uuid() {
            continue;
        }
        if let Some(other) = online(host, uuid) {
            super::server::set_atlas(host, other, atlas.clone());
        }
    }
}

/// A member's marker edit reaches the rest of their group.
pub fn spread(host: &mut dyn ServerHost, player: PlayerRef, edit: &Edit) {
    let members = shared::with(host, |s| match s.group_of_mut(player.uuid()) {
        Some(g) => {
            let mut atlas = Atlas {
                markers: std::mem::take(&mut g.markers),
            };
            atlas.apply(edit);
            g.markers = atlas.markers;
            (g.members.iter().map(|(p, _)| *p).collect::<Vec<_>>(), true)
        }
        None => (Vec::new(), false),
    });
    for uuid in members {
        if uuid == player.uuid() {
            continue;
        }
        if let Some(other) = online(host, uuid) {
            super::server::edit(host, other, edit);
        }
    }
}

/// A member's whole set changed (a merge): the group takes it.
pub fn spread_all(host: &mut dyn ServerHost, player: PlayerRef, atlas: &Atlas) {
    let group = shared::with(host, |s| {
        (s.group_of(player.uuid()).map(|g| Atlas { markers: g.markers.clone() }), false)
    });
    if let Some(group) = group {
        let merged = union(atlas, &group);
        if merged != *atlas {
            super::server::set_atlas(host, player, merged.clone());
        }
        share(host, player, &merged);
    }
}

/// A member joined the server: they and their group catch up with each other.
pub fn login(host: &mut dyn ServerHost, player: PlayerRef) {
    let group = shared::with(host, |s| {
        (s.group_of(player.uuid()).map(|g| Atlas { markers: g.markers.clone() }), false)
    });
    if let Some(group) = group {
        let own = super::server::atlas_of(host, player);
        let merged = catch_up(&own, &group);
        if merged != own {
            super::server::set_atlas(host, player, merged.clone());
        }
        share(host, player, &merged);
    }
}

/// A player used an Atlas Link (bound to group `bound`, or not yet) held in `hand`.
pub fn use_link(host: &mut dyn ServerHost, player: PlayerRef, name: &str, hand: Hand, bound: Option<i64>) {
    let uuid = player.uuid();
    let own = super::server::atlas_of(host, player);
    let slot = match hand {
        Hand::Main => "weapon.mainhand",
        Hand::Off => "weapon.offhand",
    };
    match bound {
        None => {
            // Bind it: to the player's group, or a new group of one.
            let id = shared::with(host, |s| {
                if let Some(g) = s.group_of(uuid) {
                    return (g.id, false);
                }
                let id = s.new_id();
                s.groups.push(shared::Group {
                    id,
                    members: vec![(uuid, name.to_owned())],
                    markers: own.markers.clone(),
                });
                (id, true)
            });
            let lore = format!("{{text:\"Bound to {name}\",italic:false}}");
            host.commands().run_command(&format!(
                "item replace entity {name} {slot} with {LINK_ITEM}[minecraft:custom_data={{{LINK_KEY}:{id}L}},minecraft:lore=[{lore}]]"
            ));
            tell(host, player, "Atlas Link bound to you. Another player using it links your atlases.");
        }
        Some(id) => {
            let joined = shared::with(host, |s| {
                if !s.groups.iter().any(|g| g.id == id) {
                    return (None, false);
                }
                if s.group_of(uuid).is_some_and(|g| g.id == id) {
                    return (Some(false), false);
                }
                // Leave any other group first.
                if let Some(g) = s.group_of_mut(uuid) {
                    g.members.retain(|(p, _)| *p != uuid);
                }
                s.groups.retain(|g| !g.members.is_empty());
                let g = s.groups.iter_mut().find(|g| g.id == id).unwrap();
                g.members.push((uuid, name.to_owned()));
                (Some(true), true)
            });
            match joined {
                None => tell(host, player, "This Atlas Link's group is gone."),
                Some(false) => tell(host, player, "You are already linked through this Atlas Link."),
                Some(true) => {
                    spread_all(host, player, &own);
                    let members = shared::with(host, |s| {
                        (s.group_of(uuid).map(|g| g.members.iter().map(|(p, _)| *p).collect::<Vec<_>>()).unwrap_or_default(), false)
                    });
                    for m in members {
                        if let Some(p) = online(host, m) {
                            send_state(host, p);
                            tell(host, p, &format!("{name} linked their atlas with yours."));
                        }
                    }
                }
            }
        }
    }
}

/// The player unlinked from the Atlas screen.
pub fn unlink(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    let rest = shared::with(host, |s| {
        let Some(g) = s.group_of_mut(uuid) else {
            return (Vec::new(), false);
        };
        g.members.retain(|(p, _)| *p != uuid);
        let rest: Vec<u128> = g.members.iter().map(|(p, _)| *p).collect();
        s.groups.retain(|g| !g.members.is_empty());
        (rest, true)
    });
    send_state(host, player);
    tell(host, player, "Your atlas is no longer linked.");
    for m in rest {
        if let Some(p) = online(host, m) {
            send_state(host, p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::icons::Style;
    use super::super::markers::Marker;
    use super::*;

    #[test]
    fn a_member_who_was_away_gets_the_groups_names_icons_and_colours() {
        let m = |id: i64, name: &str, icon| Marker {
            id,
            name: name.into(),
            pos: [id as i32 * 100, 64, 0],
            auto: false,
            style: Style::parse(Some(icon), Some("blue")),
        };
        let own = Atlas {
            markers: vec![m(1, "Home", "dot"), m(2, "Mine", "dot")],
        };
        let group = Atlas {
            markers: vec![m(1, "Base", "house"), m(2, "Mine", "pickaxe"), m(3, "Farm", "crop")],
        };
        assert_eq!(catch_up(&own, &group), group);
    }
}

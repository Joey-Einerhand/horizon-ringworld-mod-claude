//! Atlas Records (TODO.md §8.1): using a book on a cartography table makes it Atlas Records, a
//! snapshot of the player's markers kept on the server by the item's id. Another player using it
//! is asked which markers to merge into their own atlas.

use super::markers::{Atlas, Marker};
use super::net::{self, OpenMerge};
use super::shared::{self, Records};
use mod_api::{ItemStack, PlayerRef, ServerHost, Tag, Text};

pub const RECORDS_ITEM: &str = "ringworld:atlas_records";
pub const LINK_ITEM: &str = "ringworld:atlas_link";
/// The custom data keys the items carry.
pub const RECORDS_KEY: &str = "ringworld_records";
pub const LINK_KEY: &str = "ringworld_link";

/// The `minecraft:custom_data` number `key` of `stack`, if it has one.
pub fn custom_long(stack: &ItemStack, key: &str) -> Option<i64> {
    let components = stack.components()?.as_nbt();
    let Some(Tag::Compound(data)) = components.get(&"minecraft:custom_data".into()) else {
        return None;
    };
    match data.get(&key.into()) {
        Some(Tag::Long(v)) => Some(*v),
        Some(Tag::Int(v)) => Some(i64::from(*v)),
        _ => None,
    }
}

/// Which markers a merge takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    All,
    Waypoints,
    Structures,
    Nothing,
}

impl Take {
    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Waypoints,
            2 => Self::Structures,
            3 => Self::Nothing,
            _ => Self::All,
        }
    }
    pub fn takes(self, m: &Marker) -> bool {
        match self {
            Self::All => true,
            Self::Waypoints => !m.auto,
            Self::Structures => m.auto,
            Self::Nothing => false,
        }
    }
}

/// Two markers are the same place when they lie within two blocks of each other and have the same
/// name (or one has none).
pub fn same_place(a: &Marker, b: &Marker) -> bool {
    let near = (0..3).all(|i| (a.pos[i] - b.pos[i]).abs() <= 2);
    near && (a.name == b.name || a.name.is_empty() || b.name.is_empty())
}

/// Merge `incoming` into `atlas`: those `take` takes; duplicates of a marker already there are left
/// out unless `keep_duplicates`. New ids where an id is already taken. How many were added.
pub fn merge(atlas: &mut Atlas, incoming: &[Marker], take: Take, keep_duplicates: bool) -> usize {
    let mut added = 0;
    for m in incoming.iter().filter(|m| take.takes(m)) {
        // A structure's marker has the same id in every atlas: never twice.
        if m.auto && atlas.markers.iter().any(|o| o.auto && o.id == m.id) {
            continue;
        }
        if !keep_duplicates && atlas.markers.iter().any(|o| same_place(o, m)) {
            continue;
        }
        if !atlas.has_room(m.auto) {
            continue;
        }
        let mut m = m.clone();
        while atlas.markers.iter().any(|o| o.id == m.id) {
            m.id = m.id.wrapping_mul(31).wrapping_add(17);
        }
        atlas.markers.push(m);
        added += 1;
    }
    added
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, line: &str) {
    let _ = player.tell(host, Text::literal(line.to_owned()));
}

/// A player used a book on a cartography table: the book becomes Atlas Records of their markers.
pub fn make(host: &mut dyn ServerHost, player: PlayerRef, name: &str) {
    let atlas = super::server::atlas_of(host, player);
    let count = atlas.markers.len();
    let id = shared::with(host, |s| {
        let id = s.new_id();
        s.records.insert(
            id,
            Records {
                owner: player.uuid(),
                owner_name: name.to_owned(),
                markers: atlas.markers.clone(),
            },
        );
        (id, true)
    });
    let lore = format!("{{text:\"{name}'s atlas: {count} markers\",italic:false}}");
    let removed = host.commands().run_command(&format!("clear {name} minecraft:book 1"));
    if !removed {
        return;
    }
    host.commands().run_command(&format!(
        "give {name} {RECORDS_ITEM}[minecraft:custom_data={{{RECORDS_KEY}:{id}L}},minecraft:lore=[{lore}]]"
    ));
    tell(host, player, &format!("Atlas Records made: {count} markers."));
}

/// A player used Atlas Records `id`: unless they are its owner, ask them what to merge.
pub fn use_records(host: &mut dyn ServerHost, player: PlayerRef, id: i64) {
    let found = shared::with(host, |s| (s.records.get(&id).cloned(), false));
    let Some(records) = found else {
        tell(host, player, "These Atlas Records are blank.");
        return;
    };
    if records.owner == player.uuid() {
        return;
    }
    let Some(t) = net::TOKENS.get() else { return };
    let auto = records.markers.iter().filter(|m| m.auto).count() as i32;
    let value = OpenMerge {
        records: id,
        owner: records.owner_name.clone(),
        markers: records.markers.len() as i32,
        structures: auto,
    };
    if let Err(e) = t.open_merge.send(host, player, &value) {
        eprintln!("ringworld atlas: merge dialog not sent: {e:?}");
    }
}

/// The player chose what to merge from Atlas Records `id`.
pub fn merge_chosen(host: &mut dyn ServerHost, player: PlayerRef, id: i64, take: Take, keep: bool, single_use: bool) {
    let found = shared::with(host, |s| (s.records.get(&id).cloned(), false));
    let Some(records) = found else { return };
    if records.owner == player.uuid() {
        return;
    }
    let mut atlas = super::server::atlas_of(host, player);
    let before = atlas.clone();
    let added = merge(&mut atlas, &records.markers, take, keep);
    if atlas != before {
        super::server::set_atlas(host, player, atlas.clone());
        super::link::spread_all(host, player, &atlas);
    }
    if single_use
        && let Some(name) = player.name(&*host)
    {
        host.commands().run_command(&format!(
            "clear {name} {RECORDS_ITEM}[minecraft:custom_data={{{RECORDS_KEY}:{id}L}}] 1"
        ));
    }
    tell(host, player, &format!("Merged {added} markers from {}'s atlas.", records.owner_name));
}

#[cfg(test)]
mod tests {
    use super::super::icons::Style;
    use super::*;

    fn m(id: i64, name: &str, x: i32, auto: bool) -> Marker {
        Marker {
            id,
            name: name.into(),
            pos: [x, 64, 0],
            auto,
            style: Style::default(),
        }
    }

    #[test]
    fn a_merged_marker_keeps_its_icon_and_colour() {
        let style = Style::parse(Some("skull"), Some("red"));
        let theirs = Marker { style, ..m(1, "Mine", 500, false) };
        let mut a = Atlas {
            markers: vec![m(1, "Home", 0, false)],
        };
        assert_eq!(merge(&mut a, &[theirs], Take::All, false), 1);
        assert_eq!((a.markers[0].style, a.markers[1].style), (Style::default(), style));
    }

    #[test]
    fn a_merge_takes_what_is_chosen_and_skips_duplicates() {
        let mut a = Atlas {
            markers: vec![m(1, "Home", 0, false)],
        };
        let incoming = vec![
            m(1, "Home", 1, false),
            m(2, "Mine", 500, false),
            m(3, "Village", 900, true),
        ];
        assert_eq!(merge(&mut a.clone(), &incoming, Take::Nothing, false), 0);
        assert_eq!(merge(&mut a.clone(), &incoming, Take::Structures, false), 1);
        let mut w = a.clone();
        assert_eq!(merge(&mut w, &incoming, Take::Waypoints, false), 1);
        assert_eq!(w.markers.len(), 2);
        assert_eq!(merge(&mut a, &incoming, Take::All, true), 3);
        // The duplicate kept got an id of its own.
        let ids: std::collections::BTreeSet<i64> = a.markers.iter().map(|m| m.id).collect();
        assert_eq!(ids.len(), a.markers.len());
    }
}

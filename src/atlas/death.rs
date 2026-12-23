//! The death marker: a skull in a player's atlas where they last died on the ring.

use super::icons::Style;
use super::markers::{Edit, Marker, clean_name};
use super::{hud, link, server};
use mod_api::{PlayerRef, ServerHost};

/// A player's death marker's id: always the same, so a new death moves it, and each player's own,
/// so linked players keep one each. Positive: negative ids are the structures'.
fn marker_id(player: u128) -> i64 {
    let mixed = (player as u64) ^ ((player >> 64) as u64).rotate_left(31) ^ 0x6465_6174_6821;
    ((mixed & i64::MAX as u64) as i64).max(1)
}

fn marker(player: u128, name: &str, pos: [f64; 3]) -> Marker {
    Marker {
        id: marker_id(player),
        name: clean_name(&format!("{name}'s death")),
        pos: pos.map(|v| v.floor() as i32),
        auto: false,
        style: Style::parse(Some("skull"), Some("red")),
    }
}

/// Entity `id` died: when it is a player on the ring, their death marker comes here.
pub fn died(host: &mut dyn ServerHost, id: u32) {
    let player: Option<PlayerRef> =
        host.players().server_players().into_iter().find(|p| p.entity().id() == id);
    let Some(player) = player else { return };
    if player.dimension(&*host).is_none_or(|d| d.to_string() != crate::OVERWORLD) {
        return;
    }
    let (Some(pos), Some(name)) = (player.entity().position(&*host), player.name(&*host)) else {
        return;
    };
    let marker = marker(player.uuid(), &name, pos);
    let edit = Edit::Put(marker.clone());
    if server::edit(host, player, &edit) {
        link::spread(host, player, &edit);
    }
    let atlas = server::atlas_of(host, player);
    if atlas.markers.iter().any(|m| m.id == marker.id) {
        hud::track_if_idle(host, player, &atlas, &marker);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::markers::Atlas;

    #[test]
    fn a_new_death_moves_the_players_marker() {
        let mut atlas = Atlas::default();
        assert!(atlas.apply(&Edit::Put(marker(5, "Alex", [10.9, 64.0, -3.2]))));
        assert!(atlas.apply(&Edit::Put(marker(5, "Alex", [-20.5, 70.0, 8.0]))));
        assert_eq!(atlas.markers.len(), 1);
        assert_eq!(atlas.markers[0].pos, [-21, 70, 8]);
        assert_eq!(atlas.markers[0].name, "Alex's death");
        assert_eq!(atlas.markers[0].style.icon.name(), "skull");
    }

    #[test]
    fn linked_players_keep_one_each() {
        let ids = [marker_id(5), marker_id(5 << 64), marker_id(6), marker_id(u128::MAX)];
        for (i, a) in ids.iter().enumerate() {
            assert!(*a > 0);
            assert!(!ids[i + 1..].contains(a));
        }
    }
}

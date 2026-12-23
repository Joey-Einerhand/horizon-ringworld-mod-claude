//! Structure markers: the game adds one to a player's atlas (and their link group's) when they first
//! come near a structure, from the structure index. They can't be renamed, restyled or removed, only
//! hidden, a kind at a time. A kind's icon and colour are its own, so the client tells a marker's
//! kind by its style.

use super::icons::Style;
use super::markers::{Edit, Marker};
use crate::create::options::pretty;
use crate::ring::Ring;
use crate::structures::{self, Start};
use mod_api::ServerHost;

/// How often to look, in ticks.
pub const CHECK_TICKS: u64 = 20;

/// A kind of structure: its label, icon and colour, and how its structures' names start.
pub struct Kind {
    pub label: &'static str,
    icon: &'static str,
    colour: &'static str,
    names: &'static [&'static str],
}

const fn kind(label: &'static str, icon: &'static str, colour: &'static str, names: &'static [&'static str]) -> Kind {
    Kind { label, icon, colour, names }
}

/// The last is for every structure no other names (a data pack's, say).
pub const KINDS: [Kind; 13] = [
    kind("Villages", "house", "yellow", &["village"]),
    kind("Abandoned camps", "house", "brown", &["abandoned_camp"]),
    kind("Outposts and mansions", "flag", "gray", &["pillager_outpost", "mansion"]),
    kind("Temples, huts and igloos", "star", "lime", &["desert_pyramid", "jungle_pyramid", "swamp_hut", "igloo"]),
    kind("Ruined portals", "portal", "purple", &["ruined_portal"]),
    kind("Mineshafts", "pickaxe", "orange", &["mineshaft"]),
    kind("Trial chambers", "sword", "red", &["trial_chambers"]),
    kind("Trail ruins", "crop", "green", &["trail_ruins"]),
    kind("Ancient cities", "skull", "cyan", &["ancient_city"]),
    kind("Strongholds", "portal", "green", &["stronghold"]),
    kind("Ocean monuments and ruins", "star", "blue", &["monument", "ocean_ruin"]),
    kind("Shipwrecks and treasure", "chest", "light_blue", &["shipwreck", "buried_treasure"]),
    kind("Other structures", "dot", "white", &[]),
];

impl Kind {
    pub fn style(&self) -> Style {
        Style::parse(Some(self.icon), Some(self.colour))
    }
}

/// The place in `KINDS` of structure `id`.
fn kind_of(id: &str) -> usize {
    let path = id.rsplit(':').next().unwrap_or(id);
    let named = |k: &Kind| k.names.iter().any(|n| path.starts_with(n));
    // Another mod's structure may only share a name.
    let known = id.starts_with("minecraft:").then(|| KINDS.iter().position(named)).flatten();
    known.unwrap_or(KINDS.len() - 1)
}

/// The place in `KINDS` of a structure marker with this style.
pub fn kind_of_style(style: Style) -> usize {
    KINDS.iter().position(|k| k.style() == style).unwrap_or(KINDS.len() - 1)
}

/// A start's marker id: the same for everyone, so linked and merged atlases hold it once. Negative,
/// where the ids players' own markers get never are.
fn marker_id(start: &Start) -> i64 {
    let chunk = start.chunk.iter().flat_map(|c| c.to_le_bytes());
    hashed_id(start.id.bytes().chain(chunk))
}

/// A negative marker id told by `bytes` alone.
pub fn hashed_id(bytes: impl Iterator<Item = u8>) -> i64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for b in bytes {
        h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3);
    }
    (h | 1 << 63) as i64
}

pub fn marker(start: &Start, ring: &Ring) -> Marker {
    let [x, z] = start.centre();
    Marker {
        id: marker_id(start),
        name: super::markers::clean_name(&pretty(&start.id)),
        pos: [ring.wrap_x(x), start.centre_y().unwrap_or(64), z],
        auto: true,
        style: KINDS[kind_of(&start.id)].style(),
    }
}

/// Mark what each player in the Overworld has newly come near; called every `CHECK_TICKS`.
pub fn check(host: &mut dyn ServerHost, ring: &Ring) {
    for player in host.players().server_players() {
        if player.dimension(&*host).is_none_or(|d| d.to_string() != crate::OVERWORLD) {
            continue;
        }
        let Some(pos) = player.entity().position(&*host) else { continue };
        let found = structures::take_newly_near(player.uuid(), pos);
        if found.is_empty() {
            continue;
        }
        let edits: Vec<Edit> = found.iter().map(|s| Edit::Put(marker(s, ring))).collect();
        let mut atlas = super::server::atlas_of(host, player);
        let mut changed = false;
        for e in &edits {
            changed |= atlas.apply(e);
        }
        if changed {
            super::server::set_atlas(host, player, atlas);
        }
        for e in &edits {
            super::link::spread(host, player, e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_told_by_its_style() {
        for (i, k) in KINDS.iter().enumerate() {
            assert_eq!(kind_of_style(k.style()), i, "{}", k.label);
            // A misspelt icon or dye would read back as the default.
            assert_eq!((k.style().icon.name(), k.style().colour.name()), (k.icon, k.colour));
        }
    }

    #[test]
    fn structures_get_their_kind() {
        let label = |id: &str| KINDS[kind_of(id)].label;
        assert_eq!(label("minecraft:village_plains"), "Villages");
        assert_eq!(label("minecraft:ruined_portal_desert"), "Ruined portals");
        assert_eq!(label("minecraft:mineshaft_mesa"), "Mineshafts");
        assert_eq!(label("minecraft:ocean_ruin_warm"), "Ocean monuments and ruins");
        assert_eq!(label("othermod:village_hall"), "Other structures");
    }

    #[test]
    fn every_overworld_structure_of_the_game_has_a_kind() {
        // Minecraft 26.4.1's.
        let all = "abandoned_camp_forest ancient_city buried_treasure desert_pyramid igloo jungle_pyramid \
            mansion mineshaft mineshaft_mesa monument ocean_ruin_cold ocean_ruin_warm pillager_outpost \
            ruined_portal ruined_portal_desert ruined_portal_jungle ruined_portal_mountain ruined_portal_ocean \
            ruined_portal_swamp shipwreck shipwreck_beached stronghold swamp_hut trail_ruins trial_chambers \
            village_desert village_plains village_savanna village_snowy village_taiga";
        for name in all.split_whitespace() {
            assert_ne!(kind_of(&format!("minecraft:{name}")), KINDS.len() - 1, "{name}");
        }
    }

    #[test]
    fn a_marker_has_the_same_id_for_everyone_and_none_of_a_players_own() {
        let start = |id: &str, chunk| Start::present(id, chunk);
        let a = marker_id(&start("minecraft:igloo", [3, -2]));
        assert_eq!(a, marker_id(&start("minecraft:igloo", [3, -2])));
        assert_ne!(a, marker_id(&start("minecraft:igloo", [3, -3])));
        assert_ne!(a, marker_id(&start("minecraft:swamp_hut", [3, -2])));
        assert!(a < 0);
    }
}

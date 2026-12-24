//! The Overworld biomes and structures of the Minecraft versions the mod has been gone through for
//! (docs/MINECRAFT-UPDATES.md). Nothing newer needs to be here to work: this is what the unit tests
//! hold the game's data against, and what tells a world saved before new content came from one after.

/// A Minecraft version: what it added, without `minecraft:`.
pub struct Added {
    pub version: &'static str,
    pub biomes: &'static str,
    pub structures: &'static str,
}

/// Oldest first; the first is everything the version had.
pub const VERSIONS: [Added; 2] = [
    Added {
        version: "26.3",
        biomes: "badlands bamboo_jungle beach birch_forest cherry_grove cold_ocean dappled_forest dark_forest \
            deep_cold_ocean deep_dark deep_frozen_ocean deep_lukewarm_ocean deep_ocean desert dripstone_caves \
            eroded_badlands flower_forest forest frozen_ocean frozen_peaks frozen_river grove ice_spikes \
            jagged_peaks jungle lukewarm_ocean lush_caves mangrove_swamp meadow mushroom_fields ocean \
            old_growth_birch_forest old_growth_pine_taiga old_growth_spruce_taiga pale_garden plains river \
            savanna savanna_plateau snowy_beach snowy_plains snowy_slopes snowy_taiga sparse_jungle stony_peaks \
            stony_shore sulfur_caves sunflower_plains swamp taiga warm_ocean windswept_forest \
            windswept_gravelly_hills windswept_hills windswept_savanna wooded_badlands",
        structures: "abandoned_camp_bamboo_jungle abandoned_camp_birch_forest abandoned_camp_cherry_grove \
            abandoned_camp_dappled_forest abandoned_camp_flower_forest abandoned_camp_forest abandoned_camp_meadow \
            abandoned_camp_old_growth_birch_forest abandoned_camp_old_growth_pine_taiga \
            abandoned_camp_old_growth_spruce_taiga abandoned_camp_pale_garden abandoned_camp_savanna \
            abandoned_camp_snowy_taiga abandoned_camp_sparse_jungle abandoned_camp_swamp abandoned_camp_taiga \
            abandoned_camp_windswept_forest abandoned_camp_wooded_badlands ancient_city buried_treasure \
            desert_pyramid igloo jungle_pyramid mansion mineshaft mineshaft_mesa monument ocean_ruin_cold \
            ocean_ruin_warm pillager_outpost ruined_portal ruined_portal_desert ruined_portal_jungle \
            ruined_portal_mountain ruined_portal_ocean ruined_portal_swamp shipwreck shipwreck_beached stronghold \
            swamp_hut trail_ruins trial_chambers village_desert village_plains village_savanna village_snowy \
            village_taiga",
    },
    Added { version: "26.4.1", biomes: "ice_caves", structures: "" },
];

/// Whether `id` is in one of `lists`.
pub fn lists<'a>(lists: impl IntoIterator<Item = &'a str>, id: &str) -> bool {
    let Some(name) = id.strip_prefix("minecraft:") else { return false };
    lists.into_iter().any(|l| l.split_whitespace().any(|n| n == name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create::catalog;
    use std::collections::BTreeSet;

    fn all(of: impl Fn(&Added) -> &'static str) -> BTreeSet<String> {
        VERSIONS.iter().flat_map(|v| of(v).split_whitespace()).map(|n| format!("minecraft:{n}")).collect()
    }

    /// Fails after a Minecraft update that brought biomes or structures.
    #[test]
    fn the_games_biomes_and_structures_have_been_gone_through() {
        let Some(resources) = catalog::tests::game_data() else { return };
        let game = catalog::read(&resources, Vec::new());
        let structures: BTreeSet<String> = game.structures.into_iter().collect();
        let biomes: BTreeSet<String> = game.biomes.into_iter().collect();
        let (known_b, known_s) = (all(|v| v.biomes), all(|v| v.structures));
        let new: Vec<_> = biomes.difference(&known_b).chain(structures.difference(&known_s)).collect();
        let gone: Vec<_> = known_b.difference(&biomes).chain(known_s.difference(&structures)).collect();
        assert!(
            new.is_empty() && gone.is_empty(),
            "Minecraft has changed. New: {new:?}. Gone: {gone:?}. Go through docs/MINECRAFT-UPDATES.md, then \
             add them to src/create/known.rs."
        );
    }

    /// Seen It All counts what its file lists.
    #[test]
    fn seen_it_all_lists_every_structure() {
        let text = include_str!("../../data/ringworld/advancement/seen_it_all.json");
        let json: mod_api::serde_json::Value = mod_api::serde_json::from_str(text).unwrap();
        let listed: BTreeSet<String> = json["criteria"].as_object().unwrap().keys().cloned().collect();
        assert_eq!(listed, all(|v| v.structures));
    }
}

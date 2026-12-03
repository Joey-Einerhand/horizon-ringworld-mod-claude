// Create New World opens on the Ringworld world type: once per visit to the screen, when it is a
// fresh world (no seed typed, the stock Default type chosen) and the mod's preset is offered. A
// world re-created from a save keeps its own type, and a type the player picks stays picked.
fn ring_default_preset(game: &mut Game<'_>) {
    use horizon_client::title::Mode;
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    // The options screen's lists: the game's biomes and structures, once.
    if !mod_ringworld::create::catalog::known() {
        mod_ringworld::create::catalog::set(
            game.res.biomes().registry_order().into_iter().map(|name| name.to_string()).collect(),
            std::path::Path::new(&game.options.resources),
        );
    }
    // The seed preview's generator: the game's blocks, map colours and biome tints, once.
    if !mod_ringworld::create::seed_preview::has_builder() {
        let map_ids: Vec<u8> = game.res.facts().states.iter().map(|f| f.map_color).collect();
        let biomes = game.res.biomes();
        let tints = biomes
            .registry_order()
            .into_iter()
            .map(|name| {
                let info = biomes.get(biomes.id(name) as u16);
                (name.to_string(), (info.grass, info.foliage, info.water))
            })
            .collect();
        crate::game::native_title_request::rw_seed_preview::register(
            game.pack.assets.registry,
            map_ids,
            tints,
            std::path::PathBuf::from(&game.options.resources),
        );
    }
    let Some(title) = game.title.as_mut() else {
        return;
    };
    match &mut title.mode {
        Mode::Create { seed, options, .. } => {
            // The preview reads the seed box, and types in the seed it picked for an empty one.
            if let Some(chosen) = mod_ringworld::create::seed_preview::take_seed_to_write() {
                *seed = chosen;
            }
            mod_ringworld::create::seed_preview::set_seed_text(seed);
            if DONE.swap(true, Ordering::Relaxed) {
                return;
            }
            let id = mod_ringworld::preset::ID;
            if seed.is_empty()
                && options.custom_preset.is_none()
                && options.preset_dimensions.is_none()
                && options.world_type == horizon_client::save::WorldPreset::Normal
                && options.preset_order.iter().any(|p| p == id)
            {
                options.custom_preset = Some(id.to_owned());
            }
        }
        // Back on the title or the world list: the next Create New World is a new visit.
        Mode::Main | Mode::Select { .. } => {
            DONE.store(false, Ordering::Relaxed);
            mod_ringworld::create::seed_preview::set_seed_text("");
            mod_ringworld::create::seed_preview::stop();
        }
        _ => {}
    }
}

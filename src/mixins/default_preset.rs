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
    let Some(title) = game.title.as_mut() else {
        return;
    };
    match &mut title.mode {
        Mode::Create { seed, options, .. } => {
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
        Mode::Main | Mode::Select { .. } => DONE.store(false, Ordering::Relaxed),
        _ => {}
    }
}

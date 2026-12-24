fn ring_final_density(world_root: &std::path::Path, resources: &std::path::Path, value: (horizon_world::worldgen::overrides::WorldgenOverrides, Vec<String>)) -> (horizon_world::worldgen::overrides::WorldgenOverrides, Vec<String>) {
    let (mut overrides, warnings) = value;
    // Which world type the world was made with, and the Ringworld options chosen for it (kept in the
    // Overworld's stem by the options screen), before the mod decides whether it is a ring.
    let settings = horizon_client::save::world_gen_settings(world_root);
    let preset = settings
        .as_ref()
        .and_then(|s| horizon_client::save::text(s.get("horizon:world_preset")));
    let options = settings.as_ref().and_then(|s| {
        horizon_client::save::text(
            s.get("dimensions")?
                .get("minecraft:overworld")?
                .get(mod_ringworld::preset::OPTIONS_KEY),
        )
    });
    mod_ringworld::preset::set_choice(world_root, preset, options);
    let id = mod_ringworld::generator::FINAL_DENSITY;
    let pack = overrides
        .entries("densities")
        .find(|(entry, _)| *entry == id)
        .map(|(_, json)| json.to_owned());
    if let Some(json) =
        mod_ringworld::generator::ring_final_density(world_root, resources, pack.as_deref())
    {
        overrides.set("densities", id, json);
    }
    // The biome belt: the climate entries driven round the ring, and the never-biomes left out.
    let seed = match settings.as_ref().and_then(|s| s.get("seed")) {
        Some(horizon_core::nbt::Tag::Long(v)) => *v,
        _ => 0,
    };
    let mut packs = Vec::new();
    for id in mod_ringworld::generator::BELT_PACKS {
        packs.push(
            overrides
                .entries("densities")
                .find(|(entry, _)| *entry == id)
                .map(|(_, json)| json.to_owned()),
        );
    }
    let mut pack_sets = Vec::new();
    for (id, json) in overrides.entries("structure_sets") {
        pack_sets.push((id.to_owned(), json.to_owned()));
    }
    let packed = overrides.clone();
    let mut asker = |entries: &[(String, String, String)], seed: i64| -> std::result::Result<Box<dyn FnMut(&[[i32; 2]]) -> Vec<std::collections::BTreeSet<String>>>, String> {
        Ok(Box::new(crate::game::world_loading::rw_start_check::asker(resources, &packed, entries, seed)?))
    };
    for (bundle, id, json) in mod_ringworld::generator::ring_belt(world_root, resources, seed, &packs, &pack_sets, &mut asker) {
        overrides.set(&bundle, &id, json);
    }
    (overrides, warnings)
}

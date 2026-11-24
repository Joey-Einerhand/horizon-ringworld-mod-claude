fn ring_final_density(world_root: &std::path::Path, resources: &std::path::Path, value: (horizon_world::worldgen::overrides::WorldgenOverrides, Vec<String>)) -> (horizon_world::worldgen::overrides::WorldgenOverrides, Vec<String>) {
    let (mut overrides, warnings) = value;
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
    (overrides, warnings)
}

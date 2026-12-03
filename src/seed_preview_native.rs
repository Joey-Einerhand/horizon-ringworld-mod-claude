// The seed preview's generator: a support module the launcher compiles into the game crate beside
// the title's request drain (horizon-mod.toml, `[[native.module]] seed-preview`). It registers a
// builder with `mod_ringworld::create::seed_preview` that puts an Overworld generator together over
// the worldgen overrides the preview hands it (the ring's climate, depth and shape for the chosen
// seed and options), without structures, and samples its surface into Atlas cells. No world, save
// or chunk is made.

use horizon_world::registry::BlockRegistry;
use horizon_world::worldgen::generator::OverworldGenerator;
use horizon_world::worldgen::overrides::WorldgenOverrides;
use mod_ringworld::create::seed_preview;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

const NO_TINT: (u32, u32, u32) = (0x7FB238, 0x48B518, 0x3F76E4);

/// `map_ids`: each block state's `MapColor` id; `tints`: each biome's grass, foliage and water
/// colours by name; `resources`: the game's resources (the worldgen bundle under them).
pub fn register(
    registry: &'static BlockRegistry,
    map_ids: Vec<u8>,
    tints: HashMap<String, (u32, u32, u32)>,
    resources: PathBuf,
) {
    let map_ids = Arc::new(map_ids);
    let dir = resources.join("worldgen");
    let builder: seed_preview::Builder = Arc::new(move |entries, seed| {
        let mut overrides = WorldgenOverrides::default();
        for (bundle, id, json) in entries {
            overrides.set(bundle, id, json.clone());
        }
        let data = horizon_client::vanillagen::shared_data_with(&dir, &overrides, registry)
            .map_err(|e| format!("worldgen data: {e}"))?;
        let generator = OverworldGenerator::for_world(
            data,
            seed,
            "minecraft:normal",
            "minecraft:overworld",
            false,
        )
        .map_err(|e| format!("generator: {e}"))?;
        let biome_tints: Arc<Vec<(u32, u32, u32)>> = Arc::new(
            generator
                .data()
                .biome_names()
                .iter()
                .map(|name| tints.get(name.as_ref()).copied().unwrap_or(NO_TINT))
                .collect(),
        );
        let generator = Arc::new(generator);
        let map_ids = map_ids.clone();
        let factory: seed_preview::SamplerFactory = Arc::new(move || {
            let mut worker = generator.worker();
            let (map_ids, biome_tints) = (map_ids.clone(), biome_tints.clone());
            Box::new(move |x, z| {
                let s = worker.surface_sample(x, z)?;
                let id = map_ids.get(s.state.0 as usize).copied().unwrap_or(0);
                let base = horizon_client::blocks::MAP_COLORS.get(id as usize).copied().unwrap_or(0);
                let tint = biome_tints.get(s.biome.0 as usize).copied().unwrap_or(NO_TINT);
                Some(mod_ringworld::atlas::map::cell_of(s.height, id, base, tint, s.water.map(|w| w.0)))
            })
        });
        Ok(factory)
    });
    seed_preview::set_builder(builder, resources);
}

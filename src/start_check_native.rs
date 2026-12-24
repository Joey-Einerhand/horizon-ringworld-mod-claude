// Whether a structure would really start in a chunk of the ring being opened: a support module the
// launcher compiles into the game crate beside `worldgen_overrides_of` (horizon-mod.toml,
// `[[native.module]] start-check`). It puts the Overworld's generator together from the overrides the
// world will get, with a structure set per structure that may start in every chunk, and asks it what
// starts where: the game's own checks (biome at the start's height, corners above the sea, room) and
// the ring's (pieces off the walls). No chunk is made, and nothing of the world is written.

use horizon_core::position::ChunkPos;
use horizon_world::registry::BlockRegistry;
use horizon_world::worldgen::generator::{GeneratorData, OverworldGenerator};
use horizon_world::worldgen::overrides::WorldgenOverrides;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

fn registry(resources: &Path) -> Result<&'static BlockRegistry, String> {
    static REGISTRY: OnceLock<BlockRegistry> = OnceLock::new();
    if let Some(known) = REGISTRY.get() {
        return Ok(known);
    }
    let path = resources.join("facts.json");
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (registry, _) = BlockRegistry::from_facts_json_bytes(&bytes).map_err(|e| format!("facts.json: {e}"))?;
    Ok(REGISTRY.get_or_init(|| registry))
}

/// Answers for the ring that `packs` (the world's data packs) and `entries` (the mod's own) make with `seed`.
pub fn asker(
    resources: &Path,
    packs: &WorldgenOverrides,
    entries: &[(String, String, String)],
    seed: i64,
) -> Result<impl FnMut(&[[i32; 2]]) -> Vec<BTreeSet<String>> + use<>, String> {
    let mut overrides = packs.clone();
    for (bundle, id, json) in entries {
        overrides.set(bundle, id, json.clone());
    }
    let data = GeneratorData::load_with(&resources.join("worldgen"), registry(resources)?, &overrides)
        .map_err(|e| format!("worldgen data: {e}"))?;
    let generator = OverworldGenerator::for_world(data, seed, "minecraft:normal", "minecraft:overworld", true)
        .map_err(|e| format!("generator: {e}"))?;
    // Half the computer at most: the game is loading beside this.
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8));
    let mut workers: Vec<_> = (0..threads).map(|_| generator.worker()).collect();
    let mut known: HashMap<[i32; 2], BTreeSet<String>> = HashMap::new();
    Ok(move |chunks: &[[i32; 2]]| {
        let _ = &generator;
        let new: Vec<[i32; 2]> = chunks.iter().copied().filter(|c| !known.contains_key(c)).collect();
        let next = AtomicUsize::new(0);
        let found = Mutex::new(&mut known);
        std::thread::scope(|scope| {
            for worker in workers.iter_mut().take(new.len()) {
                let (new, next, found) = (&new, &next, &found);
                scope.spawn(move || {
                    while let Some([x, z]) = new.get(next.fetch_add(1, Ordering::Relaxed)).copied() {
                        let starts = worker.structure_starts(ChunkPos { x, z });
                        let names = starts.iter().map(|s| s.name.clone()).collect();
                        found.lock().unwrap().insert([x, z], names);
                    }
                });
            }
        });
        chunks.iter().map(|c| known[c].clone()).collect()
    })
}

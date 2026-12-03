fn ring_chunk_shaper(dimension: &str, seed: i64) -> Option<std::sync::Arc<dyn horizon_core::chunk_shape::ChunkShaper>> {
    let _ = seed;
    if dimension != "minecraft:overworld" {
        return None;
    }
    // The ring as it is when each chunk is shaped, not when the generator was built: a new world's
    // generator is built before its ring settings (and their seed, which patterns the walls) are
    // made, and a shape taken then disagreed with the chunk pass's.
    #[derive(Debug)]
    struct RingShaper;
    impl horizon_core::chunk_shape::ChunkShaper for RingShaper {
        fn shape(&self, chunk_x: i32, chunk_z: i32, fill: &mut dyn FnMut(horizon_core::chunk_shape::ShapedRun<'_>)) {
            let Some(rims) = mod_ringworld::generator::ring_rims() else {
                return;
            };
            for run in rims.plan_chunk(chunk_x, chunk_z) {
                fill(horizon_core::chunk_shape::ShapedRun {
                    x: run.x,
                    z: run.z,
                    y: run.y,
                    height: run.height,
                    block: run.block,
                });
            }
        }
        // Random structures stay off the walls (planned ones sit on the centre line).
        fn keeps_piece(&self, min: [i32; 3], max: [i32; 3]) -> bool {
            mod_ringworld::generator::ring_interior()
                .is_none_or(|inside| mod_ringworld::generator::clear_of_rims(inside, min[2], max[2]))
        }
    }
    Some(std::sync::Arc::new(RingShaper))
}

fn ring_chunk_shaper(dimension: &str, seed: i64) -> Option<std::sync::Arc<dyn horizon_core::chunk_shape::ChunkShaper>> {
    let _ = seed;
    if dimension != "minecraft:overworld" {
        return None;
    }
    #[derive(Debug)]
    struct RingShaper(mod_ringworld::ring::rim::RimSpec);
    impl horizon_core::chunk_shape::ChunkShaper for RingShaper {
        fn shape(&self, chunk_x: i32, chunk_z: i32, fill: &mut dyn FnMut(horizon_core::chunk_shape::ShapedRun<'_>)) {
            for run in self.0.plan_chunk(chunk_x, chunk_z) {
                fill(horizon_core::chunk_shape::ShapedRun {
                    x: run.x,
                    z: run.z,
                    y: run.y,
                    height: run.height,
                    block: run.block,
                });
            }
        }
    }
    let rims = mod_ringworld::generator::ring_rims()?;
    Some(std::sync::Arc::new(RingShaper(rims)))
}

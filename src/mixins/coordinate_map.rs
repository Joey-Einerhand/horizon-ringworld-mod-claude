fn ring_coordinate_map(dimension: &str, seed: i64) -> Option<std::sync::Arc<dyn horizon_core::density::CoordinateMap>> {
    let _ = seed;
    if dimension != "minecraft:overworld" {
        return None;
    }
    #[derive(Debug)]
    struct RingMap(mod_ringworld::ring::noise_map::NoiseMap);
    impl horizon_core::density::CoordinateMap for RingMap {
        fn map(&self, x: i32, z: i32) -> [i32; 2] {
            self.0.map(x, z)
        }
        fn seed_chunk(&self, x: i32, z: i32) -> [i32; 2] {
            self.0.seed_chunk(x, z)
        }
    }
    let noise = mod_ringworld::generator::ring_noise()?;
    Some(std::sync::Arc::new(RingMap(noise)))
}

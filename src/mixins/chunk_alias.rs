fn ring_chunk_alias(dimension: &str, seed: i64) -> Option<std::sync::Arc<dyn horizon_core::chunk_alias::ChunkAlias>> {
    let _ = seed;
    if dimension != "minecraft:overworld" {
        return None;
    }
    let chunks = mod_ringworld::generator::ring_circumference()? / 16;
    Some(std::sync::Arc::new(horizon_core::chunk_alias::RepeatX(chunks)))
}

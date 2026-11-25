fn ring_period_x(dimension: &str, seed: i64) -> Option<i32> {
    let _ = seed;
    if dimension != "minecraft:overworld" {
        return None;
    }
    mod_ringworld::generator::ring_circumference()
}

fn ring_spawn_area(feet: [f64; 3], value: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    if value.is_empty() || mod_ringworld::generator::ring_circumference().is_none() {
        return value;
    }
    let (x, z) = ((feet[0].floor() as i32) >> 4, (feet[2].floor() as i32) >> 4);
    (-3..=3).flat_map(|dz| (-3..=3).map(move |dx| (x + dx, z + dz))).collect()
}

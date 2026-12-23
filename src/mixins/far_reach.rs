fn ring_far_reach(game: &Game<'_>, value: (u32, bool)) -> (u32, bool) {
    if game.dim != Dim::Overworld {
        return value;
    }
    let reach = mod_ringworld::generator::far_reach().unwrap_or(u32::MAX);
    (value.0.min(reach), value.1)
}

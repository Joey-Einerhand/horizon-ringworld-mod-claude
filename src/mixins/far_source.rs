fn ring_far_source(game: &Game<'_>, dim: Dim) -> Option<Arc<dyn horizon_client::streaming::LodSource>> {
    let source = if dim == game.dim {
        Some(game.streaming.lod_source())
    } else {
        game.levels.parked.get(&dim).map(|parked| parked.streaming.lod_source())
    };
    if dim != Dim::Overworld {
        return source;
    }
    // Each block state's map colour (RGB), for the Atlas map the wrapped source also samples.
    let colours: Vec<u32> = game
        .res
        .facts()
        .states
        .iter()
        .map(|f| horizon_client::blocks::MAP_COLORS.get(f.map_color as usize).copied().unwrap_or(0))
        .collect();
    source.map(|source| {
        crate::game::levels::rw_far_terrain::wrap(source, game.pack.assets.registry, colours)
    })
}

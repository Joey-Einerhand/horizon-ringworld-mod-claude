fn ring_far_source(game: &Game<'_>, dim: Dim) -> Option<Arc<dyn horizon_client::streaming::LodSource>> {
    let source = if dim == game.dim {
        Some(game.streaming.lod_source())
    } else {
        game.levels.parked.get(&dim).map(|parked| parked.streaming.lod_source())
    };
    if dim != Dim::Overworld {
        return source;
    }
    source.map(|source| crate::game::levels::rw_far_terrain::wrap(source, game.pack.assets.registry))
}

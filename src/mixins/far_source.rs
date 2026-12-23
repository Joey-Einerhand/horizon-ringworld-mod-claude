fn ring_far_source(game: &Game<'_>, dim: Dim) -> Option<Arc<dyn horizon_client::streaming::LodSource>> {
    let source = if dim == game.dim {
        Some(game.streaming.lod_source())
    } else {
        game.levels.parked.get(&dim).map(|parked| parked.streaming.lod_source())
    };
    if dim != Dim::Overworld {
        return source;
    }
    // The one it has, when the level is still the same: a server asks for its players every tick, and
    // keeps its sampled tiles by the source.
    let save = game.save_in(dim)?;
    if let Some(kept) = crate::game::levels::rw_far_terrain::kept(&save) {
        return Some(kept);
    }
    // Each block state's map colour id, and each biome's grass, foliage and water colours, for the
    // Atlas map the wrapped source also samples.
    let map_ids: Vec<u8> = game.res.facts().states.iter().map(|f| f.map_color).collect();
    let biomes = game.res.biomes();
    let mut tints = Vec::new();
    for name in biomes.registry_order() {
        let id = biomes.id(name) as usize;
        let info = biomes.get(id as u16);
        if tints.len() <= id {
            tints.resize(id + 1, (0x7FB238, 0x48B518, 0x3F76E4));
        }
        tints[id] = (info.grass, info.foliage, info.water);
    }
    source.map(|source| {
        crate::game::levels::rw_far_terrain::wrap(source, &save, game.pack.assets.registry, map_ids, tints)
    })
}

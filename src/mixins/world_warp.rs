fn ring_world_warp(game: &Game<'_>, camera: glam::DVec3) -> Option<[f32; 4]> {
    if game.dim != Dim::Overworld {
        return None;
    }
    let (radius, eye) = mod_ringworld::generator::ring_warp(camera.y)?;
    Some(mod_ringworld::warp::params(radius, eye))
}

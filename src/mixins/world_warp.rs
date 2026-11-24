fn ring_world_warp(game: &Game<'_>, camera: glam::DVec3) -> Option<horizon_client::gfx::WorldWarp> {
    if game.dim != Dim::Overworld {
        return None;
    }
    let (radius, eye_radius) = mod_ringworld::generator::ring_warp(camera.y)?;
    Some(horizon_client::gfx::WorldWarp { radius, eye_radius })
}

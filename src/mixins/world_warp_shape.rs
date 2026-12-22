fn ring_world_warp_shape() -> Option<&'static dyn horizon_client::gfx::world_warp::WarpShape> {
    // The ring's bend (mod_ringworld::warp), in the renderer's terms: every world shader is built
    // with its WGSL, and the CPU culls and reprojects with the same maths.
    struct RingWarp;
    impl horizon_client::gfx::world_warp::WarpShape for RingWarp {
        fn shader(&self) -> &'static str {
            mod_ringworld::warp::SHADER
        }
        fn point(&self, params: [f32; 4], p: glam::Vec3) -> glam::Vec3 {
            glam::Vec3::from(mod_ringworld::warp::point(params, p.to_array()))
        }
        fn unpoint(&self, params: [f32; 4], q: glam::Vec3) -> glam::Vec3 {
            glam::Vec3::from(mod_ringworld::warp::unpoint(params, q.to_array()))
        }
        fn envelope(&self, params: [f32; 4], min: glam::Vec3, max: glam::Vec3) -> (glam::Vec3, glam::Vec3) {
            let (lo, hi) = mod_ringworld::warp::envelope(params, min.to_array(), max.to_array());
            (glam::Vec3::from(lo), glam::Vec3::from(hi))
        }
    }
    Some(&RingWarp)
}

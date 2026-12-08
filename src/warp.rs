//! The ring drawn bent: the world warp the mod gives the renderer (`gfx::world_warp::WarpShape`,
//! installed by `src/mixins/world_warp_shape.rs`).
//!
//! A cylinder whose axis runs along Z above the camera: a block `x` blocks along X from the camera
//! turns `x / radius` radians about the axis, as on the inside of the ring. `eye` is the camera's
//! distance below the axis. Positions are camera-relative, before the projection. The parameters
//! the renderer passes are `[radius, eye, 0, 0]` ([`params`]).

/// The bend on the GPU: `world_warp` is [`point`], `world_unwarp` is [`unpoint`].
pub const SHADER: &str = "\
// The ring's bend (Horizon-Ringworld src/warp.rs): params.x the radius, params.y the eye's
// distance below the axis.
fn world_warp(p: vec3<f32>, params: vec4<f32>) -> vec3<f32> {
    let a = p.x / params.x;
    // The height e - (e - y)·cos a, written without the cancellation that loses y once the
    // radius dwarfs it.
    let h = sin(a * 0.5);
    return vec3((params.y - p.y) * sin(a), 2.0 * params.y * h * h + p.y * cos(a), p.z);
}
fn world_unwarp(q: vec3<f32>, params: vec4<f32>) -> vec3<f32> {
    let c = params.y - q.y;
    return vec3(atan2(q.x, c) * params.x, params.y - length(vec2(q.x, c)), q.z);
}
";

/// The renderer's parameters for a ring of `radius` seen from `eye` blocks below its axis.
pub fn params(radius: f32, eye: f32) -> [f32; 4] {
    [radius, eye, 0.0, 0.0]
}

/// Where the camera-relative point `p` is drawn.
pub fn point(params: [f32; 4], p: [f32; 3]) -> [f32; 3] {
    let [radius, eye, ..] = params;
    let angle = p[0] / radius;
    // eye - (eye - y)·cos, without the cancellation that loses y at large radii.
    let half = (angle * 0.5).sin();
    [
        (eye - p[1]) * angle.sin(),
        2.0 * eye * half * half + p[1] * angle.cos(),
        p[2],
    ]
}

/// Where the camera-relative point drawn at `q` lies in the flat world: [`point`]'s inverse, for
/// a bend of a point below the axis (`eye - y > 0`), as every point drawn is.
pub fn unpoint(params: [f32; 4], q: [f32; 3]) -> [f32; 3] {
    let [radius, eye, ..] = params;
    let c = eye - q[1];
    [q[0].atan2(c) * radius, eye - q[0].hypot(c), q[2]]
}

/// The smallest box holding every point of the camera-relative box `min..max` once bent.
///
/// A bent point is `s·sin a`, `e − s·cos a` with `s = e − y` and `a = x / radius`: linear in
/// `s`, so its extremes over the box lie at `s`'s two ends, and over `a` at its ends or at the
/// quarter turns between them, where sine or cosine peaks.
pub fn envelope(params: [f32; 4], min: [f32; 3], max: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let [radius, eye, ..] = params;
    let (a0, a1) = (min[0] / radius, max[0] / radius);
    let (s0, s1) = (eye - max[1], eye - min[1]);
    let mut angles = [a0, a1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let mut count = 2;
    let quarter = std::f32::consts::FRAC_PI_2;
    let first = (a0 / quarter).ceil() as i64;
    let last = (a1 / quarter).floor() as i64;
    // Past a full turn every value is reached: four quarter turns cover them all.
    for k in first..=last.min(first + 7) {
        angles[count] = k as f32 * quarter;
        count += 1;
    }
    let mut lo = [f32::INFINITY, f32::INFINITY, min[2]];
    let mut hi = [f32::NEG_INFINITY, f32::NEG_INFINITY, max[2]];
    for &a in &angles[..count] {
        let (sin, cos) = a.sin_cos();
        for s in [s0, s1] {
            let (x, y) = (s * sin, eye - s * cos);
            lo[0] = lo[0].min(x);
            lo[1] = lo[1].min(y);
            hi[0] = hi[0].max(x);
            hi[1] = hi[1].max(y);
        }
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A 16384-block ring seen from 64 blocks above its reference surface.
    const RING: [f32; 4] = [2607.594, 2607.594, 0.0, 0.0];

    fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    #[test]
    fn unpoint_undoes_point() {
        for p in [
            [0.0, 0.0, 0.0],
            [300.0, -20.0, 7.0],
            [-2000.0, 40.0, -3.0],
            [5000.0, -64.0, 100.0],
        ] {
            let back = unpoint(RING, point(RING, p));
            assert!(distance(back, p) < 0.05, "{p:?} came back as {back:?}");
        }
    }

    #[test]
    fn the_camera_and_points_straight_below_it_stay_put() {
        assert_eq!(point(RING, [0.0; 3]), [0.0; 3]);
        assert!(distance(point(RING, [0.0, -20.0, 5.0]), [0.0, -20.0, 5.0]) < 1e-3);
    }

    #[test]
    fn far_ground_rises_as_on_the_inside_of_a_ring() {
        // Half a lap away the ground is overhead: the ring's diameter above the camera's feet.
        let half = std::f32::consts::PI * RING[0];
        let opposite = point(RING, [half, 0.0, 0.0]);
        assert!((opposite[1] - 2.0 * RING[1]).abs() < 0.5, "{opposite:?}");
        assert!(opposite[0].abs() < 0.5, "{opposite:?}");
        // A quarter lap away it is level with the axis, one eye radius up and across.
        let quarter = point(RING, [half / 2.0, 0.0, 0.0]);
        assert!((quarter[1] - RING[1]).abs() < 0.5, "{quarter:?}");
        assert!((quarter[0] - RING[1]).abs() < 0.5, "{quarter:?}");
    }

    #[test]
    fn the_envelope_holds_every_bent_point_of_the_box() {
        let boxes = [
            ([100.0, -64.0, -8.0], [116.0, -48.0, 8.0]),
            ([-3000.0, -10.0, 0.0], [5000.0, 30.0, 16.0]),
            ([-20000.0, -64.0, 0.0], [20000.0, 300.0, 16.0]),
        ];
        for (min, max) in boxes {
            let (lo, hi) = envelope(RING, min, max);
            for i in 0..=40 {
                for j in 0..=8 {
                    let p = [
                        min[0] + (max[0] - min[0]) * i as f32 / 40.0,
                        min[1] + (max[1] - min[1]) * j as f32 / 8.0,
                        min[2],
                    ];
                    let q = point(RING, p);
                    let slack = 1e-2 * (1.0 + q.iter().fold(0.0f32, |m, v| m.max(v.abs())));
                    assert!(
                        (0..3).all(|k| q[k] >= lo[k] - slack && q[k] <= hi[k] + slack),
                        "{p:?} -> {q:?} not in {lo:?}..{hi:?}"
                    );
                }
            }
        }
    }

    /// A radius far past the world's height still tells heights a block apart: the height is not
    /// `e − (e − y)·cos a`, which rounds `y` away once `e` dwarfs it.
    #[test]
    fn a_huge_radius_keeps_heights_a_block_apart() {
        let huge = params(134_217_728.0, 134_217_728.0);
        assert_eq!(point(huge, [0.0, 1.0, 0.0])[1], 1.0);
        assert_eq!(point(huge, [0.0, 0.0, 0.0])[1], 0.0);
        let near = point(huge, [16.0, 1.0, 0.0]);
        assert!((near[1] - 1.0).abs() < 1e-3, "{near:?}");
    }

    /// The shader defines the two functions the renderer splices in, and does what `point` and
    /// `unpoint` do (term for term: the same expressions, so a change to one shows here).
    #[test]
    fn the_shader_is_the_same_bend() {
        assert!(SHADER.contains("fn world_warp(p: vec3<f32>, params: vec4<f32>) -> vec3<f32>"));
        assert!(SHADER.contains("fn world_unwarp(q: vec3<f32>, params: vec4<f32>) -> vec3<f32>"));
        assert!(SHADER.contains("2.0 * params.y * h * h + p.y * cos(a)"));
        assert!(SHADER.contains("atan2(q.x, c) * params.x"));
        assert!(!SHADER.contains("@group") && !SHADER.contains("@vertex"));
    }
}

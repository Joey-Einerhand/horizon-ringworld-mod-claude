//! The Atlas screen's picture of the ring: where a point of the world lies in the scene, the
//! camera (a `SceneView`, orthographic) and its projection to the screen, so clicks, labels and
//! the player's dot line up with the 3D ring the game draws. Pure maths, testable without the game.
//!
//! Scene axes: the ring stands upright like a wheel. Its axis is the scene's Z (the band's Z across
//! it), and the ring is a circle in the scene's XY plane. A world column at X lies at angle
//! `2π·X/C + spin`; height Y points towards the axis, so the world's floor (`FLOOR_Y`) is the ring's
//! radius and higher ground lies nearer the axis, as on the real ring.

use std::f32::consts::TAU;

/// The world's lowest Y: its floor lies on the ring's radius.
pub const FLOOR_Y: f32 = -64.0;
/// The band is drawn this many times wider than it is, so it reads at a glance beside the ring's
/// great radius.
pub const Z_SCALE: f32 = 2.5;
/// The hull's depth under the floor, in blocks, as drawn.
pub const HULL_DEPTH: f32 = 48.0;
/// The tilt the screen opens at, degrees: seen from a little above, the band's inside at the
/// bottom of the wheel faces the viewer.
pub const START_PITCH: f32 = 30.0;
/// The turn the screen opens at, degrees: the wheel seen a little from the side.
pub const START_YAW: f32 = 25.0;

/// The ring's measures, in blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub circumference: f32,
    /// The band's first and last Z.
    pub min_z: f32,
    pub max_z: f32,
    /// A wall's thickness, from each edge in.
    pub thickness: f32,
    /// The walls' top Y (exclusive).
    pub wall_top: f32,
}

impl Ring {
    pub fn radius(&self) -> f32 {
        self.circumference / TAU
    }
    pub fn center_z(&self) -> f32 {
        (self.min_z + self.max_z) / 2.0
    }
    /// The angle of world X, before the spin.
    pub fn angle(&self, x: f32) -> f32 {
        x / self.circumference * TAU
    }
    /// World X at angle `a` (before the spin), in `0..C`.
    pub fn x_at(&self, a: f32) -> f32 {
        (a / TAU * self.circumference).rem_euclid(self.circumference)
    }
    /// The scene point of world (`x`, `y`, `z`) with the ring turned by `spin` radians.
    pub fn point(&self, x: f32, y: f32, z: f32, spin: f32) -> [f32; 3] {
        let a = self.angle(x) + spin;
        let r = self.radius() - (y - FLOOR_Y);
        self.polar(a, r, z)
    }
    /// The scene point at angle `a` (spin included), radius `r` from the axis, band Z `z`.
    pub fn polar(&self, a: f32, r: f32, z: f32) -> [f32; 3] {
        [r * a.cos(), r * a.sin(), (z - self.center_z()) * Z_SCALE]
    }
}

/// The screen's camera: an orthographic `SceneView` and the box it draws into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Scene point at the box's middle.
    pub center: [f32; 3],
    /// Degrees, as `SceneView` takes them.
    pub yaw: f32,
    pub pitch: f32,
    /// GUI pixels per block.
    pub scale: f32,
    /// The box (x0, y0, x1, y1) in GUI pixels.
    pub rect: [f32; 4],
}

impl Camera {
    /// The game's `scene_matrix`: `middle + (-scale) * Rx(-pitch) * Ry(yaw) * (p - center)`.
    /// Returns the GUI x, y and a depth that grows towards the viewer.
    pub fn project(&self, p: [f32; 3]) -> [f32; 3] {
        let q = [
            p[0] - self.center[0],
            p[1] - self.center[1],
            p[2] - self.center[2],
        ];
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        // glam's from_rotation_y
        let r1 = [q[0] * cy + q[2] * sy, q[1], -q[0] * sy + q[2] * cy];
        let (sx, cx) = (-self.pitch.to_radians()).sin_cos();
        // glam's from_rotation_x
        let r2 = [r1[0], r1[1] * cx - r1[2] * sx, r1[1] * sx + r1[2] * cx];
        let middle = [
            (self.rect[0] + self.rect[2]) / 2.0,
            (self.rect[1] + self.rect[3]) / 2.0,
        ];
        [
            middle[0] - self.scale * r2[0],
            middle[1] - self.scale * r2[1],
            -self.scale * r2[2],
        ]
    }

    /// The direction from the scene towards the viewer, in scene axes.
    pub fn to_viewer(&self) -> [f32; 3] {
        // The viewer sits at +depth: rotated z' = -inf.
        self.unrotate([0.0, 0.0, -1.0])
    }

    /// A vector of the turned (screen-aligned) axes back in scene axes: undo Rx(-pitch), then
    /// Ry(yaw).
    pub fn unrotate(&self, v: [f32; 3]) -> [f32; 3] {
        let (sx, cx) = (self.pitch.to_radians()).sin_cos();
        let r1 = [v[0], v[1] * cx - v[2] * sx, v[1] * sx + v[2] * cx];
        let (sy, cy) = (-self.yaw.to_radians()).sin_cos();
        [r1[0] * cy + r1[2] * sy, r1[1], -r1[0] * sy + r1[2] * cy]
    }

    /// Whether the inner surface at angle `a` (spin included) faces the viewer: the far side of
    /// the ring, seen over the near side's hull.
    pub fn inner_faces_viewer(&self, a: f32) -> bool {
        let v = self.to_viewer();
        // The inner surface's normal points at the axis: -(cos a, sin a, 0).
        -(a.cos() * v[0] + a.sin() * v[1]) > 0.0
    }

    /// The angle (spin included) of the ring's far side as the viewer sees it: the band there
    /// faces the viewer squarely.
    pub fn far_angle(&self) -> f32 {
        let v = self.to_viewer();
        (-v[1]).atan2(-v[0])
    }
}

/// Zoomed in, the focus point sits this far off the box's middle (a fraction of its width and
/// height), so the band sweeps across the screen and more of the ring shows.
pub const SIDE_OFFSET: [f32; 2] = [0.0, 0.24];
/// The turn the zoomed-in view takes (Find self, Reset view zoomed in): nearly face on, so the
/// bottom of the wheel sweeps across the screen and rises at both ends.
pub const ZOOM_YAW: f32 = 8.0;
/// How much of the circumference zoom 1 fits across the box.
pub const CLOSE_FRACTION: f32 = 1.0 / 3.0;
/// The deepest zoom: past 1 the view magnifies this much more by `MAX_ZOOM` (a doubling every
/// quarter), where the Atlas shows the band in finer detail.
pub const MAX_ZOOM: f32 = 2.0;
const DEEP: f32 = 16.0;
/// Zoom past which the first and second finer detail levels show.
pub const DETAIL_ZOOMS: [f32; 2] = [1.0, 1.5];

/// The view: `zoom` 0 shows the whole ring, 1 about a third of it, `MAX_ZOOM` 16 times closer. Zoomed in, the camera centres
/// on the band at angle `focus` (spin included), which doesn't move as the view turns, so turning
/// pivots steadily about it. `pan` moves the view by that many blocks along the screen's axes (so
/// zooming keeps what was panned to in view), `nudge` the picture by that many GUI pixels.
pub fn camera(
    ring: &Ring,
    rect: [f32; 4],
    yaw: f32,
    pitch: f32,
    zoom: f32,
    focus: f32,
    pan: [f32; 2],
    nudge: [f32; 2],
) -> Camera {
    let w = (rect[2] - rect[0]).max(1.0);
    let h = (rect[3] - rect[1]).max(1.0);
    let r = ring.radius();
    // Whole ring: its outline, as this view turns it, fits the box with a margin.
    let unit = Camera {
        center: [0.0; 3],
        yaw,
        pitch,
        scale: 1.0,
        rect: [0.0; 4],
    };
    let (mut span_x, mut span_y) = (1.0f32, 1.0f32);
    for k in 0..64 {
        let a = k as f32 / 64.0 * TAU;
        for z in [ring.min_z, ring.max_z] {
            let p = unit.project(ring.polar(a, r + HULL_DEPTH, z));
            span_x = span_x.max(p[0].abs() * 2.0);
            span_y = span_y.max(p[1].abs() * 2.0);
        }
    }
    let whole = (w / span_x).min(h / span_y) * 0.9;
    // Closest: a third of the circumference across the box.
    let close = w / (ring.circumference * CLOSE_FRACTION);
    let deep = zoom.clamp(1.0, MAX_ZOOM) - 1.0;
    let t = zoom.clamp(0.0, 1.0);
    let scale = whole * (close / whole).powf(t) * DEEP.powf(deep);
    let mut cam = Camera {
        center: [0.0; 3],
        yaw,
        pitch,
        scale,
        rect,
    };
    let at = ring.polar(focus, r, ring.center_z());
    let ease = t * t * (3.0 - 2.0 * t);
    let mut center = [at[0] * ease, at[1] * ease, at[2] * ease];
    // The picture moved by `pan` and, zoomed in, off to the side.
    let shift = [
        pan[0] + (nudge[0] + SIDE_OFFSET[0] * w * ease) / scale,
        pan[1] + (nudge[1] + SIDE_OFFSET[1] * h * ease) / scale,
    ];
    let d = cam.unrotate([-shift[0], -shift[1], 0.0]);
    for i in 0..3 {
        center[i] -= d[i];
    }
    cam.center = center;
    cam
}

/// The angle of the far side as the opening view sees it: where the focus starts.
pub fn start_focus() -> f32 {
    focus_for(START_YAW, START_PITCH)
}

/// The far side's angle seen from `yaw` and `pitch`.
pub fn focus_for(yaw: f32, pitch: f32) -> f32 {
    Camera {
        center: [0.0; 3],
        yaw,
        pitch,
        scale: 1.0,
        rect: [0.0; 4],
    }
    .far_angle()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring() -> Ring {
        Ring {
            circumference: 16384.0,
            min_z: -128.0,
            max_z: 127.0,
            thickness: 22.0,
            wall_top: 149.0,
        }
    }

    #[test]
    fn the_unturned_camera_matches_the_games_scene_matrix() {
        // The game's tests: unturned, the scene is seen from the north, east to the left.
        let cam = Camera {
            center: [0.5, 0.5, 0.5],
            yaw: 0.0,
            pitch: 0.0,
            scale: 20.0,
            rect: [0.0, 0.0, 100.0, 60.0],
        };
        let c = cam.project([0.5, 0.5, 0.5]);
        assert!((c[0] - 50.0).abs() < 1e-4 && (c[1] - 30.0).abs() < 1e-4);
        let up = cam.project([0.5, 1.5, 0.5]);
        assert!((up[1] - 10.0).abs() < 1e-4, "up is up the screen: {up:?}");
        let east = cam.project([1.5, 0.5, 0.5]);
        assert!(east[0] < 50.0, "east is to the left, seen from the north: {east:?}");
        let south = cam.project([0.5, 0.5, 1.5]);
        assert!(south[2] < c[2], "south is further: {south:?}");
    }

    #[test]
    fn the_far_side_faces_the_viewer_and_projects_over_the_near_side() {
        let r = ring();
        let cam = camera(&r, [0.0, 0.0, 480.0, 270.0], START_YAW, START_PITCH, 0.0, start_focus(), [0.0; 2], [0.0; 2]);
        let a = cam.far_angle();
        assert!(cam.inner_faces_viewer(a));
        assert!(!cam.inner_faces_viewer(a + std::f32::consts::PI));
        let far = cam.project(r.polar(a, r.radius(), r.center_z()));
        let near = cam.project(r.polar(a + std::f32::consts::PI, r.radius(), r.center_z()));
        assert!(far[2] < near[2], "the far side is deeper");
        assert!(far[1] > near[1], "and, seen from above, it is the wheel's bottom");
    }

    #[test]
    fn heights_lie_nearer_the_axis() {
        let r = ring();
        let low = r.point(100.0, 0.0, 0.0, 0.0);
        let high = r.point(100.0, 100.0, 0.0, 0.0);
        let len = |p: [f32; 3]| (p[0] * p[0] + p[1] * p[1]).sqrt();
        assert!((len(low) - len(high) - 100.0).abs() < 0.01);
    }

    #[test]
    fn the_closest_zoom_shows_about_a_third_of_the_ring_across() {
        let r = ring();
        let cam = camera(&r, [0.0, 0.0, 480.0, 270.0], START_YAW, START_PITCH, 1.0, start_focus(), [0.0; 2], [0.0; 2]);
        assert!((cam.scale * r.circumference / 3.0 - 480.0).abs() < 1.0);
        let whole = camera(&r, [0.0, 0.0, 480.0, 270.0], START_YAW, START_PITCH, 0.0, start_focus(), [0.0; 2], [0.0; 2]);
        assert!(whole.scale * 2.0 * r.radius() < 480.0);
    }

    #[test]
    fn panning_moves_the_picture_by_the_pixels_panned() {
        let r = ring();
        let rect = [0.0, 0.0, 480.0, 270.0];
        let f = start_focus();
        let a = camera(&r, rect, START_YAW, START_PITCH, 0.5, f, [0.0; 2], [0.0; 2]);
        let b = camera(&r, rect, START_YAW, START_PITCH, 0.5, f, [0.0; 2], [30.0, -12.0]);
        let p = r.polar(f, r.radius(), r.center_z());
        let (pa, pb) = (a.project(p), b.project(p));
        assert!((pb[0] - pa[0] - 30.0).abs() < 0.05 && (pb[1] - pa[1] + 12.0).abs() < 0.05, "{pa:?} {pb:?}");
    }

    #[test]
    fn zoomed_in_turning_keeps_the_focus_still() {
        let r = ring();
        let rect = [0.0, 0.0, 480.0, 270.0];
        let f = start_focus();
        let p = r.polar(f, r.radius(), r.center_z());
        let a = camera(&r, rect, START_YAW, START_PITCH, 1.0, f, [0.0; 2], [0.0; 2]).project(p);
        let b = camera(&r, rect, START_YAW + 20.0, START_PITCH - 10.0, 1.0, f, [0.0; 2], [0.0; 2]).project(p);
        assert!((a[0] - b[0]).abs() < 0.05 && (a[1] - b[1]).abs() < 0.05, "{a:?} {b:?}");
    }
}

//! The biomes' names along the band. The server tells the client which stretch of the ring each
//! biome of the belt has (`net::Biomes`); the screen names each at its middle, where the name has
//! room. Which fit is pure maths, testable without the game.

use super::icons::overlaps;
use super::view::{Camera, FLOOR_Y, HULL_DEPTH, Ring, Z_SCALE};
use std::sync::{Arc, Mutex};

/// A biome's stretch of the ring, in blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub name: String,
    pub start: i32,
    pub len: i32,
}

/// A name that has room on the band, before what else is on the screen is looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub rect: [f32; 4],
}

/// A label's height, and its backdrop's margin beside the text.
const LABEL_H: f32 = 11.0;
pub const MARGIN: f32 = 3.0;
/// Kept free round each label.
const CLEAR: f32 = 2.0;
/// The band must face the viewer at least this squarely (a cosine) to be named there.
const FACING: f32 = 0.25;
/// A name may be this many times longer than its biome's stretch on the screen: past that too much
/// of it would lie on the neighbours.
const SPILL: f32 = 1.25;
/// Names stand on the band at about sea level.
const LABEL_Y: f32 = 64.0;

/// The stretches the server sent, and a count of how often they changed.
static KNOWN: Mutex<(u64, Option<Arc<Vec<Stretch>>>)> = Mutex::new((0, None));

/// The server sent the ring's biomes. Longest first, the order they are given room in: a fixed
/// order, so names don't swap as the view moves.
pub fn set(mut stretches: Vec<Stretch>) {
    stretches.retain(|s| s.len > 0);
    stretches.sort_by_key(|s| (-s.len, s.start));
    let mut known = KNOWN.lock().unwrap();
    known.0 += 1;
    known.1 = Some(Arc::new(stretches));
}

pub fn version() -> u64 {
    KNOWN.lock().unwrap().0
}

pub fn stretches() -> Arc<Vec<Stretch>> {
    KNOWN.lock().unwrap().1.clone().unwrap_or_default()
}

/// Whether the band's inside at angle `a` (spin included) can be read: it faces the viewer, not
/// edge on, and the ring's near side doesn't stand before it.
fn readable(ring: &Ring, cam: &Camera, a: f32) -> bool {
    let v = cam.to_viewer();
    let facing = -(a.cos() * v[0] + a.sin() * v[1]);
    if facing < FACING {
        return false;
    }
    // The line from the band to the viewer crosses the ring's inside and meets its near side
    // between the walls' tops and the hull. Where across the band (scene Z) is it there?
    let r = ring.radius();
    let across = v[0] * v[0] + v[1] * v[1];
    let z_at = |radius: f32| {
        let root = (r * r * facing * facing + across * (radius * radius - r * r)).max(0.0).sqrt();
        v[2] * (r * facing + root) / across
    };
    let (z0, z1) = (z_at(r - (ring.wall_top - FLOOR_Y)), z_at(r + HULL_DEPTH));
    let half = (ring.max_z - ring.min_z + 1.0) / 2.0 * Z_SCALE;
    z0.min(z1) > half || z0.max(z1) < -half
}

/// The names that have room on the band in this view, wholly inside `area`: each at its stretch's
/// middle, `width` its text's. They may still overlap each other (`place`).
pub fn candidates(
    ring: &Ring,
    cam: &Camera,
    spin: f32,
    area: [f32; 4],
    stretches: &[Stretch],
    width: impl Fn(&str) -> f32,
) -> Vec<Label> {
    let mut out = Vec::new();
    for s in stretches {
        let x = s.start as f32 + s.len as f32 / 2.0;
        if !readable(ring, cam, ring.angle(x) + spin) {
            continue;
        }
        let at = |x: f32| cam.project(ring.point(x, LABEL_Y, ring.center_z(), spin));
        let p = at(x);
        let w = width(&s.name).ceil() + 2.0 * MARGIN;
        let rect = [(p[0] - w / 2.0).floor(), (p[1] - LABEL_H / 2.0).floor(), w, LABEL_H];
        if rect[0] < area[0]
            || rect[1] < area[1]
            || rect[0] + w > area[0] + area[2]
            || rect[1] + LABEL_H > area[1] + area[3]
        {
            continue;
        }
        // The stretch's length on the screen, against the label's in the band's direction there.
        let (a, b) = (at(x - 8.0), at(x + 8.0));
        let d = [(b[0] - a[0]) / 16.0, (b[1] - a[1]) / 16.0];
        let per_block = d[0].hypot(d[1]);
        let needed = (d[0].abs() * w + d[1].abs() * LABEL_H) / per_block.max(1e-9);
        if per_block * s.len as f32 * SPILL < needed {
            continue;
        }
        out.push(Label { text: s.name.clone(), rect });
    }
    out
}

/// Which of `labels` show, first come first served: clear of `taken` and of each other.
pub fn place<'a>(labels: &'a [Label], taken: &[[f32; 4]]) -> Vec<&'a Label> {
    let mut out: Vec<&Label> = Vec::new();
    for l in labels {
        let [x, y, w, h] = l.rect;
        let room = [x - CLEAR, y - CLEAR, w + 2.0 * CLEAR, h + 2.0 * CLEAR];
        if !taken.iter().chain(out.iter().map(|o| &o.rect)).any(|t| overlaps(room, *t)) {
            out.push(l);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::view::{START_PITCH, START_YAW, ZOOM_YAW, camera, focus_for};
    use super::*;

    const AREA: [f32; 4] = [0.0, 0.0, 480.0, 238.0];

    fn ring() -> Ring {
        Ring {
            circumference: 16384.0,
            min_z: -128.0,
            max_z: 127.0,
            thickness: 22.0,
            wall_top: 149.0,
        }
    }

    /// Biomes round the ring, as many as the default options give.
    fn belt() -> Vec<Stretch> {
        (0..31)
            .map(|i| Stretch { name: format!("Biome {i:02}"), start: i * 528, len: 528 })
            .collect()
    }

    fn shown(zoom: f32, spin: f32, taken: &[[f32; 4]]) -> Vec<Label> {
        let yaw = if zoom < 1.0 { START_YAW } else { ZOOM_YAW };
        let focus = focus_for(yaw, START_PITCH);
        let cam = camera(&ring(), AREA, yaw, START_PITCH, zoom, focus, [0.0; 2], [0.0; 2]);
        let all = candidates(&ring(), &cam, spin, AREA, &belt(), |t| t.len() as f32 * 6.0);
        place(&all, taken).into_iter().cloned().collect()
    }

    #[test]
    fn few_names_show_for_the_whole_ring_and_more_zoomed_in() {
        let (whole, close) = (shown(0.0, 0.0, &[]).len(), shown(1.0, 0.0, &[]).len());
        assert!(whole <= 3 && close >= 2 * whole.max(2), "{whole} then {close}");
    }

    #[test]
    fn names_overlap_neither_each_other_nor_what_is_taken_and_stay_on_the_map() {
        let taken = [[200.0, 150.0, 90.0, 40.0], [20.0, 0.0, 60.0, 238.0]];
        for zoom in [0.0, 0.4, 0.8, 1.0, 1.2, 1.5, 2.0] {
            for turn in 0..20 {
                let labels = shown(zoom, turn as f32 * 0.05, &taken);
                for (i, l) in labels.iter().enumerate() {
                    let r = l.rect;
                    assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= 480.0 && r[1] + r[3] <= 238.0);
                    assert!(taken.iter().all(|t| !overlaps(r, *t)), "{l:?}");
                    assert!(labels[..i].iter().all(|o| !overlaps(r, o.rect)), "{l:?}");
                }
            }
        }
    }

    #[test]
    fn the_far_side_and_edge_on_go_unnamed() {
        let r = ring();
        let view = |yaw, pitch| camera(&r, AREA, yaw, pitch, 0.0, 0.0, [0.0; 2], [0.0; 2]);
        let cam = view(START_YAW, START_PITCH);
        let far = cam.far_angle();
        assert!(readable(&r, &cam, far));
        assert!(!readable(&r, &cam, far + std::f32::consts::PI), "behind the hull");
        assert!(!readable(&r, &cam, far + std::f32::consts::FRAC_PI_2), "edge on");
        // Seen along the axis the whole band is edge on; seen level from the side, the near side
        // stands before the far one.
        let axis = view(0.0, 0.0);
        assert!((0..64).all(|k| !readable(&r, &axis, k as f32 * 0.1)));
        let side = view(90.0, 0.0);
        assert!(side.inner_faces_viewer(side.far_angle()));
        assert!(!readable(&r, &side, side.far_angle()));
    }

    #[test]
    fn a_stretch_past_the_seam_is_named_at_its_middle() {
        let r = ring();
        let focus = focus_for(ZOOM_YAW, START_PITCH);
        let cam = camera(&r, AREA, ZOOM_YAW, START_PITCH, 1.0, focus, [0.0; 2], [0.0; 2]);
        // The ring turned so X 100 is in focus: the middle of a stretch from 15,484 to 1,100.
        let spin = focus - r.angle(100.0);
        let s = [Stretch { name: "Plains".into(), start: 15484, len: 2000 }];
        let found = candidates(&r, &cam, spin, AREA, &s, |_| 36.0);
        let p = cam.project(r.point(100.0, LABEL_Y, r.center_z(), spin));
        assert_eq!(found.len(), 1);
        assert!((found[0].rect[0] + found[0].rect[2] / 2.0 - p[0]).abs() <= 1.0);
    }
}

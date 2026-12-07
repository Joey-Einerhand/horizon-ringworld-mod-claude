//! A ring's measures: how far round it is, how wide its band, how tall and thick its walls, and
//! the seed that patterns them. The band runs along X (which wraps every circumference) and spans
//! Z centred on 0; its two outermost `THICKNESS` rows on each side are wall.

use super::RingError;
use std::f64::consts::TAU;

/// The world's bottom and height (the Overworld's build range).
pub const WORLD_MIN_Y: i32 = -64;
pub const WORLD_HEIGHT: i32 = 384;
/// A wall's thickness, from the band's edge in.
pub const THICKNESS: i32 = 22;
/// The height the ring's radius is measured at: about where the land lies.
pub const REFERENCE_Y: f64 = 64.0;

/// Sizes a world may be made with: `(lowest, highest, step)`.
pub const CIRCUMFERENCE_RANGE: (i32, i32, i32) = (2048, 65536, 256);
pub const WIDTH_RANGE: (i32, i32, i32) = (128, 1024, 16);
/// Blocks from the world's bottom: a top at Y 64 … 311 (the clouds stay above it, under Y 320).
pub const WALL_HEIGHT_RANGE: (i32, i32, i32) = (128, 376, 1);

pub const DEFAULT_CIRCUMFERENCE: i32 = 16384;
pub const DEFAULT_WIDTH: i32 = 256;
pub const DEFAULT_WALL_HEIGHT: i32 = 213;

/// The inner edge of the band (Z − width/2 from the ring's centre) keeps at least this many
/// blocks from the ring's axis, so the terrain noise's circle (`noise_map`) has room.
const AXIS_ROOM: f64 = 128.0;
/// The land between the walls: at least this wide.
const MIN_INTERIOR: i32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ring {
    pub circumference: i32,
    pub width: i32,
    pub wall_height: i32,
    /// Patterns the walls.
    pub seed: i64,
}

impl Ring {
    /// A ring of these sizes, if it can be made.
    pub fn new(circumference: i32, width: i32, wall_height: i32, seed: i64) -> Result<Self, RingError> {
        check(circumference, width, wall_height)?;
        Ok(Self { circumference, width, wall_height, seed })
    }

    pub fn radius(&self) -> f64 {
        f64::from(self.circumference) / TAU
    }

    /// The band's first and last Z.
    pub fn min_z(&self) -> i32 {
        -self.width / 2
    }
    pub fn max_z(&self) -> i32 {
        self.min_z() + self.width - 1
    }

    /// The land between the walls, first and last Z.
    pub fn interior(&self) -> [i32; 2] {
        [self.min_z() + THICKNESS, self.max_z() - THICKNESS]
    }

    /// How far `z` lies in from the band's nearer edge: 0 on the edge row, negative outside.
    pub fn depth(&self, z: i32) -> i32 {
        (z - self.min_z()).min(self.max_z() - z)
    }

    pub fn in_band(&self, z: i32) -> bool {
        (self.min_z()..=self.max_z()).contains(&z)
    }

    /// Whether `z` is wall.
    pub fn in_wall(&self, z: i32) -> bool {
        self.in_band(z) && self.depth(z) < THICKNESS
    }

    /// The first Y above the wall.
    pub fn wall_top(&self) -> i32 {
        (WORLD_MIN_Y + self.wall_height).min(WORLD_MIN_Y + WORLD_HEIGHT)
    }

    /// `x` folded into `0..circumference`.
    pub fn wrap_x(&self, x: i32) -> i32 {
        x.rem_euclid(self.circumference)
    }

    /// How far a camera at height `y` is below the ring's axis (higher means nearer it).
    pub fn axis_distance(&self, y: f64) -> f64 {
        self.radius() - (y - REFERENCE_Y)
    }

    /// Minutes for a lap on foot.
    pub fn lap_minutes(&self) -> f64 {
        f64::from(self.circumference) / WALK_SPEED / 60.0
    }

    pub fn chunks_around(&self) -> i32 {
        self.circumference / 16
    }

    /// Whether chunk row `chunk_z` lies wholly outside the band.
    pub fn outside_chunk_row(&self, chunk_z: i32) -> bool {
        let z0 = chunk_z * 16;
        z0 + 15 < self.min_z() || z0 > self.max_z()
    }

    /// Whether chunk row `chunk_z` lies wholly between the walls, `margin` blocks clear of them.
    pub fn inner_chunk_row(&self, chunk_z: i32, margin: i32) -> bool {
        let [lo, hi] = self.interior();
        let z0 = chunk_z * 16;
        z0 >= lo + margin && z0 + 15 <= hi - margin
    }
}

/// A walking player's speed, blocks a second.
pub const WALK_SPEED: f64 = 4.317;

fn in_range(v: i32, (lo, hi, _): (i32, i32, i32)) -> bool {
    (lo..=hi).contains(&v)
}

/// Why a ring of these sizes can't be made, if it can't.
pub fn check(circumference: i32, width: i32, wall_height: i32) -> Result<(), RingError> {
    let (c_lo, c_hi, _) = CIRCUMFERENCE_RANGE;
    if !in_range(circumference, CIRCUMFERENCE_RANGE) || circumference % 16 != 0 {
        return Err(RingError::new(format!(
            "the circumference must be a multiple of 16 from {c_lo} to {c_hi}"
        )));
    }
    let (w_lo, w_hi, _) = WIDTH_RANGE;
    if !in_range(width, WIDTH_RANGE) || width % 16 != 0 {
        return Err(RingError::new(format!("the width must be a multiple of 16 from {w_lo} to {w_hi}")));
    }
    let (h_lo, h_hi, _) = WALL_HEIGHT_RANGE;
    if !in_range(wall_height, WALL_HEIGHT_RANGE) {
        return Err(RingError::new(format!("the wall height must be from {h_lo} to {h_hi}")));
    }
    if width - 2 * THICKNESS < MIN_INTERIOR {
        return Err(RingError::new("the band is too narrow for its walls"));
    }
    if f64::from(width) / 2.0 > f64::from(circumference) / TAU - AXIS_ROOM {
        return Err(RingError::new("the band is too wide for so small a ring"));
    }
    Ok(())
}

/// The widest band `circumference` allows.
pub fn max_width_for(circumference: i32) -> i32 {
    let (lo, hi, step) = WIDTH_RANGE;
    let mut w = hi;
    while w > lo && check(circumference, w, DEFAULT_WALL_HEIGHT).is_err() {
        w -= step;
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring() -> Ring {
        Ring::new(16384, 256, 213, 7).unwrap()
    }

    #[test]
    fn the_band_is_centred_on_zero() {
        let r = ring();
        assert_eq!((r.min_z(), r.max_z()), (-128, 127));
        assert_eq!(r.interior(), [-106, 105]);
        assert_eq!(r.depth(-128), 0);
        assert_eq!(r.depth(127), 0);
        assert!(r.in_wall(-107) && !r.in_wall(-106));
        assert!(!r.in_band(128));
    }

    #[test]
    fn the_defaults_make_a_ring_with_its_top_at_148() {
        let r = ring();
        assert_eq!(r.wall_top() - 1, 148);
        assert!((r.radius() - 2607.6).abs() < 0.1);
        assert_eq!(r.wrap_x(-1), 16383);
    }

    #[test]
    fn bad_sizes_are_refused() {
        assert!(Ring::new(16384 + 8, 256, 213, 0).is_err());
        assert!(Ring::new(16384, 250, 213, 0).is_err());
        assert!(Ring::new(16384, 256, 50, 0).is_err());
        assert!(Ring::new(2048, 1024, 213, 0).is_err());
        assert!(Ring::new(2048, max_width_for(2048), 213, 0).is_ok());
        assert_eq!(max_width_for(65536), 1024);
    }

    #[test]
    fn chunk_rows() {
        let r = ring();
        assert!(r.outside_chunk_row(8) && r.outside_chunk_row(-9));
        assert!(!r.outside_chunk_row(7) && !r.outside_chunk_row(-8));
        assert!(r.inner_chunk_row(0, 8) && !r.inner_chunk_row(-7, 8));
    }
}

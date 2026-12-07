//! Where the ring's terrain noise reads each column: the band laid round a circle of the noise
//! plane. Column X goes round the circle (a full turn every circumference) and Z steps outward
//! from it, so the terrain, climate and biomes repeat exactly once a lap and meet at the seam with
//! nothing to see.

use super::Ring;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseMap {
    circumference: i32,
    radius: f64,
}

impl NoiseMap {
    pub fn new(ring: &Ring) -> Self {
        Self { circumference: ring.circumference, radius: ring.radius() }
    }

    /// The noise-plane column block column (`x`, `z`) reads.
    pub fn map(&self, x: i32, z: i32) -> [i32; 2] {
        let turn = f64::from(x.rem_euclid(self.circumference)) / f64::from(self.circumference) * TAU;
        let r = self.radius + f64::from(z);
        [
            (r * turn.cos()).round() as i32,
            (r * turn.sin()).round() as i32,
        ]
    }

    /// The chunk a carver started in chunk (`x`, `z`) takes its seed from: the same chunk a lap
    /// round, so caves cut across the seam match on both sides.
    pub fn seed_chunk(&self, x: i32, z: i32) -> [i32; 2] {
        [x.rem_euclid(self.circumference / 16), z]
    }
}

/// SplitMix64's finaliser: spreads a seed's bits.
pub fn mix(mut v: u64) -> u64 {
    v = v.wrapping_add(0x9e37_79b9_7f4a_7c15);
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ (v >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> NoiseMap {
        NoiseMap::new(&Ring::new(16384, 256, 213, 42).unwrap())
    }

    #[test]
    fn a_lap_round_reads_the_same_noise() {
        let m = map();
        for x in [0, 1, 777, 16383] {
            for z in [-128, 0, 127] {
                assert_eq!(m.map(x, z), m.map(x + 16384, z));
                assert_eq!(m.map(x, z), m.map(x - 16384, z));
            }
        }
    }

    #[test]
    fn neighbours_stay_neighbours() {
        let m = map();
        for (x, z) in [(0, 0), (16383, -100), (5000, 127)] {
            for (dx, dz) in [(1, 0), (0, 1)] {
                let (a, b) = (m.map(x, z), m.map(x + dx, z + dz));
                let d = ((a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2)) as f64;
                assert!(d.sqrt() < 2.5, "{x},{z} → {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn carver_seeds_wrap_with_the_ring() {
        let m = map();
        assert_eq!(m.seed_chunk(-1, 3), [1023, 3]);
        assert_eq!(m.seed_chunk(1024, 3), [0, 3]);
    }
}

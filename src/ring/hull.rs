//! The ring's outer face under the land: the plating of the Atlas's hull (`atlas_hull.png`), in
//! blocks. Heavy riveted ribs cross the band about every 48 blocks round the ring, and between them
//! lie rows of steel plates about 22 long and 10 wide, each row staggered half a plate from the
//! next, with dark seams, a riveted seam every fourth row, and now and then a grille or a hatch in a
//! plate. No daylight reaches the void, so a lamp sits in the middle of every joint between two
//! plates, on the ribs in every other row, and in a line along each wall.
//!
//! It is three layers at the world's bottom, between the walls. The plating is at Y -63, over air at
//! Y -64 that only the ribs stick out into: the game keeps no light under Y -64, so plates at the
//! very bottom stayed black beside their own lamps. Bedrock is right above the plating, and keeps
//! players from digging out of the band.

use super::{
    Ring,
    layout::{THICKNESS, WORLD_MIN_Y},
    noise_map::mix,
    wall::AIR,
};

/// Layers of hull at the world's bottom.
pub const LAYERS: i32 = 3;

const BARRIER: &str = "minecraft:bedrock";
/// Plate materials with their weight out of 100: one a plate, all close in shade.
const PLATES: [(&str, u64); 3] = [
    ("minecraft:polished_deepslate", 40),
    ("minecraft:smooth_basalt", 35),
    ("minecraft:gray_concrete", 25),
];
const SEAM: &str = "minecraft:blackstone";
/// Its end, which is what shows from below, is a round boss.
const RIVET: &str = "minecraft:polished_basalt";
const RIB: &str = "minecraft:polished_tuff";
const RIB_RIVET: &str = "minecraft:polished_andesite";
const SLOT: &str = "minecraft:black_concrete";
/// The walls' lamp.
const LAMP: &str = "minecraft:sea_lantern";

/// About how far apart the ribs are. They share the circumference evenly, so a whole number fits
/// any ring and the spacing varies by a block at most.
const FRAME: i32 = 48;
/// A rib's width: a seam on either side of two riveted blocks.
const RIB_WIDTH: i32 = 4;
/// About how wide a row of plates is with its seam. The rows share the land's width evenly, so a
/// seam runs along both walls.
const ROW: i32 = 11;
/// Every this many rows, counted from the nearer wall, the seam is riveted.
const RIVETED: i32 = 4;
/// Plates out of 100 with a grille, and with a hatch.
const GRILLES: u64 = 10;
const HATCHES: u64 = 6;
/// Sizes round the ring and across the band.
const GRILLE: (i32, i32) = (7, 3);
const HATCH: (i32, i32) = (5, 5);

/// One ring's hull.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hull {
    ring: Ring,
    frames: i32,
    rows: i32,
}

impl Hull {
    pub fn new(ring: Ring) -> Self {
        let share = |length: i32, piece: i32| ((length + piece / 2) / piece).max(1);
        Self {
            ring,
            frames: share(ring.circumference, FRAME),
            rows: share(ring.width - 2 * THICKNESS, ROW),
        }
    }

    /// The hull's block at (`x`, `y`, `z`), or `None` above it, below it or off the land between the
    /// walls (the walls stand on the void themselves).
    pub fn block(&self, x: i32, y: i32, z: i32) -> Option<&'static str> {
        let [lo, hi] = self.ring.interior();
        if !(lo..=hi).contains(&z) {
            return None;
        }
        match y - WORLD_MIN_Y {
            0 if self.on_rib(x) => Some(self.plating(x, z - lo)),
            0 => Some(AIR),
            1 => Some(self.plating(x, z - lo)),
            2 => Some(BARRIER),
            _ => None,
        }
    }

    /// Frame `f`'s first X, a rib's.
    fn frame_start(&self, f: i32) -> i32 {
        (i64::from(f) * i64::from(self.ring.circumference) / i64::from(self.frames)) as i32
    }

    /// The seam that starts row `r`, in blocks across the land; row `rows` is the far wall's seam.
    fn row_start(&self, r: i32) -> i32 {
        r * (self.ring.width - 2 * THICKNESS - 1) / self.rows
    }

    /// The last frame that starts at or before `x`, which is wrapped.
    fn frame_of(&self, x: i32) -> i32 {
        ((i64::from(x + 1) * i64::from(self.frames) - 1) / i64::from(self.ring.circumference)) as i32
    }

    /// Whether a rib's riveted blocks cross the band at `x`: they stand out from the plating.
    fn on_rib(&self, x: i32) -> bool {
        let x = self.ring.wrap_x(x);
        [1, 2].contains(&(x - self.frame_start(self.frame_of(x))))
    }

    /// The plating at `x`, `across` blocks from the land's edge.
    fn plating(&self, x: i32, across: i32) -> &'static str {
        let x = self.ring.wrap_x(x);
        // The frame and the last row that start at or before the block.
        let frame = self.frame_of(x);
        let row = ((across + 1) * self.rows - 1) / (self.row_start(self.rows));
        let pos = x - self.frame_start(frame);
        let in_row = across - self.row_start(row) - 1;
        let mid_row = in_row == (self.row_start(row + 1) - self.row_start(row) - 1) / 2;
        if pos < RIB_WIDTH {
            // Rivets in turn on its two blocks, and lamps to both sides where the row has a joint
            // only halfway to the next rib.
            return match pos {
                0 | 3 => SEAM,
                _ if mid_row && row % 2 == 0 => LAMP,
                _ if across % 4 == (pos - 1) * 2 => RIB_RIVET,
                _ => RIB,
            };
        }
        let pos = pos - RIB_WIDTH;
        if in_row < 0 {
            // Running lights along both walls, where no row beyond helps to light the plates.
            if [0, self.rows].contains(&row) && pos % 12 == 6 {
                return LAMP;
            }
            let riveted = row.min(self.rows - row) % RIVETED == 0;
            return if riveted && pos % 4 == 1 { RIVET } else { SEAM };
        }
        // Two plates to a row, or one between two halves.
        let length = self.frame_start(frame + 1) - self.frame_start(frame) - RIB_WIDTH;
        let joints = if row % 2 == 0 { [length / 2, length] } else { [length / 4, length * 3 / 4] };
        if joints.contains(&pos) {
            return if mid_row { LAMP } else { SEAM };
        }
        let plate = joints.iter().filter(|&&joint| joint < pos).count();
        let start = if plate == 0 { 0 } else { joints[plate - 1] + 1 };
        let end = joints.get(plate).copied().unwrap_or(length);
        let looks = self.hash(frame, row, plate as i32);
        let size = (end - start, self.row_start(row + 1) - self.row_start(row) - 1);
        Self::fitting(looks, size, (pos - start, in_row)).unwrap_or_else(|| {
            let mut roll = looks % 100;
            for (block, weight) in PLATES {
                if roll < weight {
                    return block;
                }
                roll -= weight;
            }
            PLATES[0].0
        })
    }

    /// The grille's or hatch's block at `at` in a plate of `size`, if its `looks` give it one that
    /// covers the spot.
    fn fitting(looks: u64, size: (i32, i32), at: (i32, i32)) -> Option<&'static str> {
        let roll = (looks >> 8) % 100;
        let (w, h) = match roll {
            _ if roll < GRILLES => GRILLE,
            _ if roll < GRILLES + HATCHES => HATCH,
            _ => return None,
        };
        // Clear of the plate's edges: two blocks at its ends, one at its sides.
        let (room_x, room_z) = (size.0 - w - 3, size.1 - h - 1);
        if room_x < 1 || room_z < 1 {
            return None;
        }
        let x = at.0 - 2 - ((looks >> 16) % room_x as u64) as i32;
        let z = at.1 - 1 - ((looks >> 32) % room_z as u64) as i32;
        if !(0..w).contains(&x) || !(0..h).contains(&z) {
            return None;
        }
        Some(if (w, h) == GRILLE {
            // Slats along it.
            if z % 2 == 0 { SLOT } else { SEAM }
        } else if x == 0 || x == w - 1 || z == 0 || z == h - 1 {
            SEAM
        } else if (x, z) == (3, 2) {
            // The handle.
            RIB_RIVET
        } else {
            PLATES[0].0
        })
    }

    fn hash(&self, frame: i32, row: i32, plate: i32) -> u64 {
        let mut h = mix(self.ring.seed as u64 ^ 0x706c_6174);
        for v in [frame, row, plate] {
            h = mix(h ^ u64::from(v as u32));
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::{
        layout::{CIRCUMFERENCE_RANGE, max_width_for},
        wall::Walls,
    };
    use std::collections::{BTreeMap, BTreeSet, VecDeque};

    fn hull(circumference: i32, width: i32) -> Hull {
        Hull::new(Ring::new(circumference, width, 213, 42).unwrap())
    }

    /// Circumferences 48 divides and doesn't, the odd multiples of 16 the config allows among them.
    const ROUND: [i32; 7] = [2048, 2064, 5008, 16384, 24576, 40976, 65536];

    #[test]
    fn the_seam_closes_at_every_circumference() {
        for c in ROUND {
            let h = hull(c, 128);
            for x in -100..100 {
                for z in -42..=41 {
                    for y in [-64, -63] {
                        assert_eq!(h.block(x, y, z), h.block(x + c, y, z), "{c}: {x} {y} {z}");
                    }
                }
            }
            // A whole rib starts at the seam and the last frame ends on it.
            assert_eq!((h.frame_start(0), h.frame_start(h.frames)), (0, c));
        }
    }

    #[test]
    fn ribs_are_evenly_spaced_on_any_ring() {
        let (lo, hi, _) = CIRCUMFERENCE_RANGE;
        for c in (lo..=hi).step_by(16) {
            let h = hull(c, 128);
            let widths: BTreeSet<_> = (0..h.frames).map(|f| h.frame_start(f + 1) - h.frame_start(f)).collect();
            let (least, most) = (*widths.first().unwrap(), *widths.last().unwrap());
            assert!(least >= 47 && most <= 49 && most - least <= 1, "{c}: {widths:?}");
        }
    }

    #[test]
    fn every_block_is_in_the_frame_and_row_it_starts_after() {
        for (c, w) in [(2048, 128), (2064, max_width_for(2064)), (65536, 1024)] {
            let h = hull(c, w);
            let land = w - 2 * THICKNESS;
            assert_eq!(h.row_start(h.rows), land - 1);
            for r in 0..h.rows {
                let plate = h.row_start(r + 1) - h.row_start(r) - 1;
                assert!((9..=11).contains(&plate), "{w}: {plate}");
            }
            // Ribs and seams where they should be: any wrong frame or row would shift them.
            for f in 0..h.frames {
                let x = h.frame_start(f);
                assert_eq!((h.plating(x, 5), h.plating(x + 3, 5)), (SEAM, SEAM));
                assert!([RIB, RIB_RIVET].contains(&h.plating(x + 1, 2)));
                for r in 0..=h.rows {
                    assert_eq!(h.plating(x + RIB_WIDTH, h.row_start(r)), SEAM);
                }
            }
        }
    }

    #[test]
    fn the_lamps_light_every_plate() {
        for (c, w) in [(2048, 128), (16384, 256)] {
            let h = hull(c, w);
            let [lo, hi] = h.ring.interior();
            // Four frames of the air under the plates, lit as the game does it: 15 at a lamp, one
            // less each block, and never through a rib.
            let mut light = BTreeMap::new();
            let mut edge = VecDeque::new();
            for x in -60..150 {
                for z in lo..=hi {
                    let (under, plate) = (h.block(x, -64, z).unwrap(), h.block(x, -63, z).unwrap());
                    if under == LAMP {
                        edge.push_front((x, z, 15));
                    } else if under == AIR && plate == LAMP {
                        edge.push_back((x, z, 14));
                        light.insert((x, z), 14);
                    }
                }
            }
            // Brightest first, so each spot is lit once.
            while let Some((x, z, level)) = edge.pop_front() {
                for at in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
                    let inside = (-60..150).contains(&at.0) && (lo..=hi).contains(&at.1);
                    if inside && h.block(at.0, -64, at.1) == Some(AIR) && light.get(&at).is_none_or(|&l| l < level - 1) {
                        light.insert(at, level - 1);
                        edge.push_back((at.0, at.1, level - 1));
                    }
                }
            }
            for x in 0..h.frame_start(2) {
                for z in lo..=hi {
                    if h.block(x, -64, z) == Some(AIR) {
                        assert!(light.get(&(x, z)).is_some_and(|&l| l >= 1), "{w}: {x} {z} is dark");
                    }
                }
            }
        }
    }

    #[test]
    fn the_land_has_its_hull_and_nothing_else_does() {
        for (c, w) in [(2048, 128), (16384, 256)] {
            let h = hull(c, w);
            let [lo, hi] = h.ring.interior();
            for x in 0..200 {
                for z in h.ring.min_z() - 4..=h.ring.max_z() + 4 {
                    let land = (lo..=hi).contains(&z);
                    for y in -66..-55 {
                        let block = h.block(x, y, z);
                        assert_eq!(block.is_some(), land && (-64..-64 + LAYERS).contains(&y), "{x} {y} {z}");
                        // The unbreakable layer has no holes, and never shows.
                        assert_eq!(block == Some(BARRIER), land && y == -62);
                    }
                }
            }
        }
    }

    #[test]
    fn chunks_are_laid_with_their_hull() {
        let ring = Ring::new(2064, 128, 213, 42).unwrap();
        let (walls, h) = (Walls::new(ring), Hull::new(ring));
        for cx in [-1, 0, 5, 128, 129] {
            for cz in -5..5 {
                let mut bottom = BTreeMap::new();
                for run in walls.plan_chunk(cx, cz) {
                    assert_eq!((run.x.div_euclid(16), run.z.div_euclid(16)), (cx, cz));
                    assert!(run.y >= -64 && run.y + run.height as i32 <= 320);
                    for y in run.y..(run.y + run.height as i32).min(-64 + LAYERS) {
                        assert!(bottom.insert((run.x, y, run.z), run.block).is_none(), "laid twice");
                    }
                }
                assert_eq!(bottom.len(), 256 * LAYERS as usize);
                for ((x, y, z), block) in bottom {
                    match h.block(x, y, z) {
                        Some(hull) => assert_eq!(block, hull),
                        None => assert_ne!(block, BARRIER),
                    }
                }
            }
        }
    }

    #[test]
    fn it_looks_plated() {
        let h = hull(16384, 256);
        let mut counts = BTreeMap::new();
        for x in 0..4800 {
            for z in -106..=105 {
                *counts.entry(h.block(x, -63, z).unwrap()).or_insert(0u32) += 1;
            }
        }
        let share = |b: &str| f64::from(counts[b]) / f64::from(4800 * 212);
        let plates: f64 = PLATES.iter().map(|p| share(p.0)).sum();
        assert!((0.7..0.85).contains(&plates), "{plates}");
        assert!(PLATES.iter().all(|p| share(p.0) > 0.1));
        // Grilles are there, but few.
        assert!((0.001..0.02).contains(&share(SLOT)), "{}", share(SLOT));
        assert_eq!(PLATES.iter().map(|p| p.1).sum::<u64>(), 100);
        // The plates, the seam, the rib, both rivets, the slot and the lamp: every block shows up.
        assert_eq!(counts.len(), PLATES.len() + 6);
    }
}

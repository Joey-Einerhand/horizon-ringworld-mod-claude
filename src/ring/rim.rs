// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingGenerationBoundary.java (clearExterior, installRim,
// installUnderside), rewritten as a plan of block runs for Horizon's bulk block edits.

//! What a newly generated chunk needs so the world is a band: everything outside the band cleared,
//! the rim walls at both edges, and the bedrock floor between them dressed in the rim's material.

use super::{
    RingGeometry,
    wall_pattern::{block_present, rim_block, rim_depth_at_z, wall_top_exclusive},
    wall_style::RingWallStyle,
};

pub const AIR: &str = "minecraft:air";
/// The interior floor: this many layers at the world's bottom, where vanilla puts its bedrock and
/// deepslate, become the rim's material.
pub const FLOOR_LAYERS: i32 = crate::generator::FLOOR_LAYERS;
/// Interior columns this close to a rim are cleared above the wall top: crowns of trees that grew on
/// the wall reach over them. Terrain there stays well under the top (`generator::FADE_WIDTH`).
pub const OVERHANG: i32 = 8;

/// `height` blocks of `block` up column (`x`, `z`) from `y`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub x: i32,
    pub z: i32,
    pub y: i32,
    pub height: u32,
    pub block: &'static str,
}

/// What shapes one ring world's chunks.
#[derive(Clone, Copy, Debug)]
pub struct RimSpec {
    pub geometry: RingGeometry,
    pub style: RingWallStyle,
    pub seed: i64,
    pub wall_height: i32,
    pub world_min_y: i32,
    pub world_height: i32,
}

impl RimSpec {
    /// The runs that turn freshly generated chunk (`chunk_x`, `chunk_z`) into ring: none for an
    /// interior chunk away from the rims except its bedrock floor.
    pub fn plan_chunk(&self, chunk_x: i32, chunk_z: i32) -> Vec<Run> {
        let g = &self.geometry;
        let (min_x, min_z) = (chunk_x * 16, chunk_z * 16);
        let mut runs = Vec::new();
        let full = self.world_height as u32;
        // A whole row outside the band: void.
        if min_z + 15 < g.min_width_z() || min_z > g.max_width_z() {
            for x in min_x..min_x + 16 {
                for z in min_z..min_z + 16 {
                    runs.push(Run {
                        x,
                        z,
                        y: self.world_min_y,
                        height: full,
                        block: AIR,
                    });
                }
            }
            return runs;
        }
        let top = wall_top_exclusive(self.world_min_y, self.world_height, self.wall_height);
        let c = g.circumference_blocks();
        for x in min_x..min_x + 16 {
            for z in min_z..min_z + 16 {
                if z < g.min_width_z() || z > g.max_width_z() {
                    // The part of an edge chunk past the band (a band whose edge isn't on a chunk line).
                    runs.push(Run {
                        x,
                        z,
                        y: self.world_min_y,
                        height: full,
                        block: AIR,
                    });
                    continue;
                }
                match rim_depth_at_z(g, &self.style, z) {
                    Some(depth) => self.rim_column(&mut runs, x, z, depth, top, c),
                    None => {
                        // Fold the wall's vertical pattern across the floor from the nearer rim. The pass
                        // runs once, on a chunk nobody has touched yet.
                        let pattern_y =
                            self.world_min_y + (z - g.min_width_z()).min(g.max_width_z() - z);
                        for layer in 0..FLOOR_LAYERS {
                            let block =
                                rim_block(&self.style, x, pattern_y + layer, 0, c, self.seed);
                            let y = self.world_min_y + layer;
                            runs.push(Run {
                                x,
                                z,
                                y,
                                height: 1,
                                block,
                            });
                        }
                        let inward = (z - g.min_width_z()).min(g.max_width_z() - z)
                            - self.style.thickness_blocks();
                        let world_top = self.world_min_y + self.world_height;
                        if inward < OVERHANG && top < world_top {
                            runs.push(Run {
                                x,
                                z,
                                y: top,
                                height: (world_top - top) as u32,
                                block: AIR,
                            });
                        }
                    }
                }
            }
        }
        runs
    }

    /// Rim column (`x`, `z`) as the chunk pass builds it (air runs included), or `None` off the rims.
    pub fn wall_column(&self, x: i32, z: i32) -> Option<Vec<Run>> {
        let g = &self.geometry;
        if z < g.min_width_z() || z > g.max_width_z() {
            return None;
        }
        let depth = rim_depth_at_z(g, &self.style, z)?;
        let top = wall_top_exclusive(self.world_min_y, self.world_height, self.wall_height);
        let mut runs = Vec::new();
        self.rim_column(&mut runs, x, z, depth, top, g.circumference_blocks());
        Some(runs)
    }

    /// The interior columns of chunk (`chunk_x`, `chunk_z`) within `OVERHANG` of a rim, each with the
    /// span from sea level to the wall top: where a spring the generator put in the wall's face left
    /// flowing water once the pass replaced its source with wall.
    pub fn spring_cells(
        &self,
        chunk_x: i32,
        chunk_z: i32,
        sea_level: i32,
    ) -> Vec<(i32, i32, i32, u32)> {
        let g = &self.geometry;
        let top = wall_top_exclusive(self.world_min_y, self.world_height, self.wall_height);
        if top <= sea_level {
            return Vec::new();
        }
        let mut cells = Vec::new();
        for z in chunk_z * 16..chunk_z * 16 + 16 {
            if z < g.min_width_z()
                || z > g.max_width_z()
                || rim_depth_at_z(g, &self.style, z).is_some()
            {
                continue;
            }
            let inward =
                (z - g.min_width_z()).min(g.max_width_z() - z) - self.style.thickness_blocks();
            if inward >= OVERHANG {
                continue;
            }
            for x in chunk_x * 16..chunk_x * 16 + 16 {
                cells.push((x, z, sea_level, (top - sea_level) as u32));
            }
        }
        cells
    }

    /// Whether chunk row `chunk_z` lies wholly inside, away from both rims (nothing there shows
    /// from afar, so its pass can wait).
    pub fn is_inner_chunk(&self, chunk_z: i32) -> bool {
        let g = &self.geometry;
        let reach = self.style.thickness_blocks() + OVERHANG;
        let (min_z, max_z) = (chunk_z * 16, chunk_z * 16 + 15);
        min_z >= g.min_width_z() + reach && max_z <= g.max_width_z() - reach
    }

    /// Whether chunk row `chunk_z` lies wholly outside the band.
    pub fn is_exterior_chunk(&self, chunk_z: i32) -> bool {
        let min_z = chunk_z * 16;
        min_z + 15 < self.geometry.min_width_z() || min_z > self.geometry.max_width_z()
    }

    /// One rim column: material up to the collapsed top, air in what fell and above the wall, so no
    /// tree, vine or mountain sits on it.
    fn rim_column(&self, runs: &mut Vec<Run>, x: i32, z: i32, depth: i32, top: i32, c: i32) {
        let mut y = self.world_min_y;
        while y < top {
            let block = if block_present(&self.style, x, y, depth, top, c, self.seed) {
                rim_block(&self.style, x, y, depth, c, self.seed)
            } else {
                AIR
            };
            match runs.last_mut() {
                Some(last)
                    if last.x == x
                        && last.z == z
                        && last.block == block
                        && last.y + last.height as i32 == y =>
                {
                    last.height += 1;
                }
                _ => runs.push(Run {
                    x,
                    z,
                    y,
                    height: 1,
                    block,
                }),
            }
            y += 1;
        }
        let world_top = self.world_min_y + self.world_height;
        if top < world_top {
            runs.push(Run {
                x,
                z,
                y: top,
                height: (world_top - top) as u32,
                block: AIR,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::wall_style::Preset;

    fn spec(width: i32) -> RimSpec {
        RimSpec {
            geometry: RingGeometry::new(width, 16_384).unwrap(),
            style: Preset::OvergrownRuin.style(),
            seed: 42,
            wall_height: 160,
            world_min_y: -64,
            world_height: 384,
        }
    }

    fn block_at(runs: &[Run], x: i32, y: i32, z: i32) -> Option<&'static str> {
        runs.iter()
            .find(|r| r.x == x && r.z == z && y >= r.y && y < r.y + r.height as i32)
            .map(|r| r.block)
    }

    #[test]
    fn rows_outside_the_band_become_void() {
        let s = spec(256);
        let runs = s.plan_chunk(3, 8);
        assert_eq!(runs.len(), 256);
        assert!(
            runs.iter()
                .all(|r| r.block == AIR && r.height == 384 && r.y == -64)
        );
        assert_eq!(s.plan_chunk(3, -9).len(), 256);
    }

    #[test]
    fn the_rim_fills_its_columns_up_to_the_wall_top() {
        let s = spec(256);
        let runs = s.plan_chunk(10, -8);
        // z = -128..-124 are rim; every cell from -64 to 95 is set, and nothing above.
        for x in 160..176 {
            for z in -128..=-124 {
                let covered: u32 = runs
                    .iter()
                    .filter(|r| r.x == x && r.z == z)
                    .map(|r| r.height)
                    .sum();
                assert_eq!(covered, 384, "column {x} {z}");
                assert_eq!(block_at(&runs, x, 96, z), Some(AIR));
                assert_ne!(block_at(&runs, x, -64, z), Some(AIR));
            }
        }
        // Interior columns only get their floor.
        let floor: Vec<_> = runs
            .iter()
            .filter(|r| r.z == -113 && r.block != AIR)
            .collect();
        assert_eq!(floor.len(), 16 * FLOOR_LAYERS as usize);
        assert!(
            floor
                .iter()
                .all(|r| r.height == 1 && (-64..-59).contains(&r.y))
        );
    }

    #[test]
    fn a_band_edge_inside_a_chunk_clears_the_outside_part() {
        // Width 144: the band is z -72..71, so chunk row -5 (z -80..-65) is partly outside.
        let s = spec(144);
        let runs = s.plan_chunk(0, -5);
        assert_eq!(block_at(&runs, 0, 0, -73), Some(AIR));
        assert_ne!(block_at(&runs, 0, 0, -72), Some(AIR));
    }

    #[test]
    fn the_plan_is_the_same_on_both_sides_of_the_seam() {
        let s = spec(256);
        let a = s.plan_chunk(0, -8);
        let b = s.plan_chunk(1_024, -8);
        assert_eq!(a.len(), b.len());
        for (ra, rb) in a.iter().zip(&b) {
            assert_eq!(
                (ra.x + 16_384, ra.y, ra.z, ra.height, ra.block),
                (rb.x, rb.y, rb.z, rb.height, rb.block)
            );
        }
    }
}

#[test]
fn crowns_over_the_inside_next_to_a_rim_are_cleared() {
    let s = RimSpec {
        geometry: RingGeometry::new(256, 16_384).unwrap(),
        style: RingWallStyle::DEFAULT,
        seed: 1,
        wall_height: 213,
        world_min_y: -64,
        world_height: 384,
    };
    let top = wall_top_exclusive(-64, 384, 213);
    let runs = s.plan_chunk(0, -7);
    // z -106 is the first interior column (thickness 22), -99 the last one cleared.
    let cleared = |z: i32| {
        runs.iter()
            .any(|r| r.z == z && r.y == top && r.block == AIR)
    };
    assert!(cleared(-106) && cleared(-99));
    assert!(!cleared(-98));
}

#[test]
fn spring_cells_hug_the_inner_faces() {
    let s = RimSpec {
        geometry: RingGeometry::new(256, 16_384).unwrap(),
        style: RingWallStyle::DEFAULT,
        seed: 1,
        wall_height: 213,
        world_min_y: -64,
        world_height: 384,
    };
    let cells = s.spring_cells(0, -7, 63);
    // Thickness 22: z -106..-99 are the first eight inside columns.
    assert_eq!(cells.len(), 16 * 8);
    assert!(
        cells
            .iter()
            .all(|&(_, z, y, h)| (-106..=-99).contains(&z) && y == 63 && h == 86)
    );
    assert!(s.spring_cells(0, 0, 63).is_empty());
    assert!(s.is_inner_chunk(0) && !s.is_inner_chunk(-7) && !s.is_inner_chunk(-8));
    assert!(s.wall_column(0, -128).is_some() && s.wall_column(0, 0).is_none());
}

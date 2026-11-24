// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingWallPattern.java, RingEngineeredWallPattern.java and the
// rim parts of RingGenerationBoundary.java.

//! Deterministic, seam-periodic sampling of the rim walls: which block sits where, and how far the
//! top has collapsed. Java's `long` arithmetic wraps, `>>>` is a logical shift and `Math.floorMod`
//! / `floorDiv` floor; the port keeps all three so a world generates the same rims as in RingWorld.

use super::{
    RingGeometry,
    wall_style::{Palette, Pattern, RingWallStyle},
};

const MATERIAL_SALT: i64 = 0x5249_4D5F_4D41_544C;
const MATERIAL_FINE_SALT: i64 = 0x4649_4E45_5F4D_4154;
const MATERIAL_COARSE_SALT: i64 = 0x434F_4152_5345_4D41;
const ACCENT_SALT: i64 = 0x5249_4D5F_4143_4354;
const DECAY_SALT: i64 = 0x5249_4D5F_4445_4341;
const DECAY_DEPTH_SALT: i64 = 0x4445_4341_595F_4450;

const K_X: i64 = 0x9E37_79B9_7F4A_7C15_u64 as i64;
const K_Y: i64 = 0xC2B2_AE3D_27D4_EB4F_u64 as i64;
const K_D: i64 = 0x1656_67B1_9E37_79F9;
const K_DECAY_D: i64 = 0xD1B5_4A32_D192_ED03_u64 as i64;

/// The inward depth of band column `z` into its rim, or `None` in the playable interior.
pub fn rim_depth_at_z(geometry: &RingGeometry, style: &RingWallStyle, z: i32) -> Option<i32> {
    let low = z - geometry.min_width_z();
    if (0..style.thickness_blocks()).contains(&low) {
        return Some(low);
    }
    let high = geometry.max_width_z() - z;
    (0..style.thickness_blocks())
        .contains(&high)
        .then_some(high)
}

/// The Y just above the rim, kept inside the world: terrain above it stays as it generated.
pub fn wall_top_exclusive(world_min_y: i32, world_height: i32, wall_height: i32) -> i32 {
    (i64::from(world_min_y) + i64::from(wall_height))
        .min(i64::from(world_min_y) + i64::from(world_height)) as i32
}

/// A stable value in `0..=99` the palette turns into a block.
pub fn material_roll(
    style: &RingWallStyle,
    x: i32,
    y: i32,
    depth: i32,
    circumference: i32,
    seed: i64,
) -> i32 {
    if style.pattern() == Pattern::Engineered {
        return original_panel_roll(style, x, y, depth, circumference, seed);
    }
    let pid = style.palette().id();
    let cx = x.rem_euclid(circumference);
    let fine = material_noise(seed, MATERIAL_FINE_SALT, cx, y, depth, pid);
    let coarse = material_noise(
        seed,
        MATERIAL_COARSE_SALT,
        cx.div_euclid(7),
        y.div_euclid(5),
        depth.div_euclid(2),
        pid,
    );
    match style.pattern() {
        Pattern::Clustered => blend(coarse, fine, 72),
        Pattern::Masonry => {
            let course = y.div_euclid(2);
            let brick_width = 3 + material_noise(seed, MATERIAL_SALT, course, depth, 0, pid) % 4;
            let offset =
                material_noise(seed, MATERIAL_COARSE_SALT, course, depth, 1, pid) % brick_width;
            let brick = (cx + offset).div_euclid(brick_width);
            blend(
                material_noise(seed, MATERIAL_SALT, brick, course, depth, pid),
                fine,
                76,
            )
        }
        Pattern::Strata => {
            let section = cx.div_euclid(19);
            let wave = material_noise(seed, MATERIAL_COARSE_SALT, section, depth, 2, pid) % 9 - 4;
            let band_height =
                3 + material_noise(seed, MATERIAL_SALT, section, y.div_euclid(13), depth, pid) % 7;
            let band = (y + wave).div_euclid(band_height);
            blend(
                material_noise(seed, MATERIAL_SALT, cx.div_euclid(11), band, depth, pid),
                fine,
                68,
            )
        }
        Pattern::Panels => panel_roll(style, cx, y, depth, seed, fine),
        Pattern::Gradient => {
            // Java's int division truncates; y ≥ the world's bottom (-64) keeps it non-negative.
            let vertical = clamp((y + 64) * 100 / 224);
            let grain = blend(coarse, fine, 46);
            clamp((vertical * 28 + grain * 72) / 100)
        }
        Pattern::Hybrid => {
            let clustered = blend(coarse, fine, 66);
            let panel = panel_roll(style, cx, y, depth, seed, fine);
            let selector = material_noise(
                seed,
                MATERIAL_SALT,
                cx.div_euclid(23),
                y.div_euclid(17),
                depth,
                pid,
            );
            if selector < 28 {
                panel
            } else {
                blend(clustered, panel, 82)
            }
        }
        Pattern::Engineered => unreachable!("handled above"),
    }
}

/// Whether one block in `per_thousand` thousand, sampled on its own, is a rare accent.
pub fn rare_accent(
    style: &RingWallStyle,
    x: i32,
    y: i32,
    depth: i32,
    circumference: i32,
    seed: i64,
    per_thousand: i32,
) -> bool {
    if per_thousand <= 0 {
        return false;
    }
    let cx = x.rem_euclid(circumference);
    let value = seed
        ^ ACCENT_SALT
        ^ i64::from(cx).wrapping_mul(K_X)
        ^ i64::from(y).wrapping_mul(K_Y)
        ^ i64::from(depth).wrapping_mul(K_D)
        ^ (i64::from(style.palette().id()) << 41);
    unsigned_mod(mix(value), 1_000) < per_thousand
}

/// How many blocks have fallen off the top of the wall at column `x`, `depth` blocks in.
pub fn top_collapse_depth(
    style: &RingWallStyle,
    x: i32,
    depth: i32,
    circumference: i32,
    seed: i64,
) -> i32 {
    if style.pattern() == Pattern::Engineered {
        return engineered_collapse_depth(style, x, depth, circumference, seed);
    }
    if style.decay_percent() == 0 {
        return 0;
    }
    let cx = x.rem_euclid(circumference);
    let coarse = smooth_noise_2d(
        seed ^ 0x434F_4152_5345_5F44,
        cx,
        depth,
        32,
        8,
        circumference,
    );
    let medium = smooth_noise_2d(seed ^ 0x4D45_4449_554D_5F44, cx, depth, 8, 3, circumference);
    let fracture = smooth_noise_2d(seed, cx, depth, 4, 2, circumference);
    let thickness = style.thickness_blocks();
    let exposed = if thickness == 1 {
        1.0
    } else {
        (f64::from(depth) * 2.0 / f64::from(thickness - 1) - 1.0).abs()
    };
    let noise = (coarse * 0.48 + medium * 0.34 + fracture * 0.18 + exposed * 0.07).min(1.0);
    let threshold = 1.0 - f64::from(style.decay_percent()) / 100.0 * 0.88;
    if noise <= threshold {
        return 0;
    }
    let maximum = (2 + style.decay_percent() * 30 / 100).max(1);
    let severity = (noise - threshold) / (1.0 - threshold).max(0.01);
    let depth_noise = smooth_noise_2d(seed ^ DECAY_DEPTH_SALT, cx, depth, 16, 4, circumference);
    let collapse =
        1 + (severity.powf(0.72) * (0.42 + depth_noise * 0.58) * f64::from(maximum)).floor() as i32;
    collapse.min(maximum)
}

/// Whether the wall has a block at (`x`, `y`) `depth` blocks in, below `wall_top_exclusive`.
pub fn block_present(
    style: &RingWallStyle,
    x: i32,
    y: i32,
    depth: i32,
    wall_top_exclusive: i32,
    circumference: i32,
    seed: i64,
) -> bool {
    y < wall_top_exclusive - top_collapse_depth(style, x, depth, circumference, seed)
}

/// The block id the rim has at (`x`, `y`) `depth` blocks in, where `block_present` says it has one.
pub fn rim_block(
    style: &RingWallStyle,
    x: i32,
    y: i32,
    depth: i32,
    circumference: i32,
    seed: i64,
) -> &'static str {
    // One block in a thousand, sampled apart from the 0–99 roll so it can be that sparse.
    if style.palette() == Palette::Industrial
        && rare_accent(style, x, y, depth, circumference, seed, 1)
    {
        return "minecraft:sea_lantern";
    }
    block_for_roll(
        style.palette(),
        material_roll(style, x, y, depth, circumference, seed),
    )
}

/// The palette's block for a `0..=99` roll.
pub fn block_for_roll(palette: Palette, roll: i32) -> &'static str {
    let pick = |table: &[(i32, &'static str)]| {
        table
            .iter()
            .find(|(limit, _)| roll < *limit)
            .map_or(table[table.len() - 1].1, |e| e.1)
    };
    match palette {
        Palette::Weathered => pick(&[
            (55, "minecraft:cobblestone"),
            (80, "minecraft:mossy_cobblestone"),
            (95, "minecraft:stone"),
            (100, "minecraft:andesite"),
        ]),
        Palette::Ancient => pick(&[
            (50, "minecraft:stone_bricks"),
            (72, "minecraft:cracked_stone_bricks"),
            (94, "minecraft:mossy_stone_bricks"),
            (100, "minecraft:cobblestone"),
        ]),
        Palette::Natural => pick(&[
            (45, "minecraft:stone"),
            (70, "minecraft:tuff"),
            (90, "minecraft:andesite"),
            (98, "minecraft:cobblestone"),
            (100, "minecraft:moss_block"),
        ]),
        Palette::Alloy => pick(&[
            (40, "minecraft:smooth_stone"),
            (70, "minecraft:polished_diorite"),
            (95, "minecraft:calcite"),
            (100, "minecraft:prismarine_bricks"),
        ]),
        Palette::Industrial => pick(&[
            (40, "minecraft:deepslate_bricks"),
            (68, "minecraft:deepslate_tiles"),
            (86, "minecraft:polished_basalt"),
            (97, "minecraft:tuff_bricks"),
            (100, "minecraft:cracked_deepslate_tiles"),
        ]),
        Palette::Overgrown => pick(&[
            (38, "minecraft:stone_bricks"),
            (60, "minecraft:mossy_stone_bricks"),
            (78, "minecraft:cracked_stone_bricks"),
            (92, "minecraft:cobblestone"),
            (100, "minecraft:moss_block"),
        ]),
        Palette::Monolith => pick(&[
            (55, "minecraft:smooth_stone"),
            (82, "minecraft:calcite"),
            (100, "minecraft:polished_andesite"),
        ]),
        Palette::Nether => pick(&[
            (42, "minecraft:nether_bricks"),
            (60, "minecraft:red_nether_bricks"),
            (78, "minecraft:blackstone"),
            (96, "minecraft:polished_blackstone_bricks"),
            (100, "minecraft:magma_block"),
        ]),
        Palette::Obsidian => pick(&[
            (55, "minecraft:obsidian"),
            (72, "minecraft:crying_obsidian"),
            (90, "minecraft:polished_blackstone_bricks"),
            (97, "minecraft:polished_blackstone"),
            (100, "minecraft:cracked_polished_blackstone_bricks"),
        ]),
        Palette::Wood => pick(&[
            (30, "minecraft:oak_log"),
            (54, "minecraft:spruce_log"),
            (72, "minecraft:dark_oak_log"),
            (90, "minecraft:oak_planks"),
            (100, "minecraft:stripped_spruce_log"),
        ]),
    }
}

/// Every block a palette can place, for resolving block states once.
pub fn palette_blocks(palette: Palette) -> Vec<&'static str> {
    let mut blocks: Vec<&'static str> =
        (0..100).map(|roll| block_for_roll(palette, roll)).collect();
    if palette == Palette::Industrial {
        blocks.push("minecraft:sea_lantern");
    }
    blocks.dedup();
    blocks.sort_unstable();
    blocks.dedup();
    blocks
}

/// The engineered rim's structural bay at `x`: (index, position in the bay, bay width).
pub fn engineered_bay(x: i32, circumference: i32) -> (i32, f64, f64) {
    let count = ((circumference + 12) / 24).max(1);
    let coordinate =
        f64::from(x.rem_euclid(circumference)) * f64::from(count) / f64::from(circumference);
    let width = f64::from(circumference) / f64::from(count);
    (
        coordinate as i32,
        (coordinate - coordinate.floor()) * width,
        width,
    )
}

fn engineered_collapse_depth(
    style: &RingWallStyle,
    x: i32,
    depth: i32,
    circumference: i32,
    seed: i64,
) -> i32 {
    if style.decay_percent() == 0 {
        return 0;
    }
    let (_, position, width) = engineered_bay(x, circumference);
    let broad = smooth_noise_2d(seed ^ 0x4252_4F4B_454E_4241, x, depth, 24, 7, circumference);
    let fracture = smooth_noise_2d(seed ^ 0x4652_4143_5455_5245, x, depth, 5, 3, circumference);
    let wear = f64::from(style.decay_percent()) / 100.0;
    let weakness = broad * 0.7 + fracture * 0.3;
    let severity = ((weakness - (0.70 - wear * 0.48)) / 0.48).max(0.0);
    let from_support = position.min(width - position);
    let structural = (0.18 + from_support / 6.0).min(1.0);
    let maximum = 2 + style.decay_percent() * 32 / 100;
    maximum.min((severity * f64::from(maximum) * structural).floor() as i32)
}

fn original_panel_roll(
    style: &RingWallStyle,
    x: i32,
    y: i32,
    depth: i32,
    circumference: i32,
    seed: i64,
) -> i32 {
    let cx = x.rem_euclid(circumference);
    let fine = material_noise(seed, MATERIAL_FINE_SALT, cx, y, depth, style.palette().id());
    panel_roll(style, cx, y, depth, seed, fine)
}

fn panel_roll(style: &RingWallStyle, cx: i32, y: i32, depth: i32, seed: i64, fine: i32) -> i32 {
    let pid = style.palette().id();
    let region = cx.div_euclid(67);
    let panel_width = 11 + material_noise(seed, MATERIAL_COARSE_SALT, region, depth, 3, pid) % 13;
    let x_offset = material_noise(seed, MATERIAL_SALT, region, depth, 4, pid) % panel_width;
    let panel_x = (cx + x_offset).rem_euclid(panel_width);
    let panel = (cx + x_offset).div_euclid(panel_width);
    let course_height = 8 + material_noise(seed, MATERIAL_COARSE_SALT, panel, depth, 5, pid) % 11;
    let y_offset = material_noise(seed, MATERIAL_SALT, panel, depth, 6, pid) % course_height;
    let rib = panel_x == 0
        || (panel_x == panel_width - 1
            && material_noise(seed, MATERIAL_FINE_SALT, panel, y.div_euclid(5), depth, pid) < 74)
        || (y + y_offset).rem_euclid(course_height) == 0;
    if rib {
        let wear = material_noise(seed, MATERIAL_FINE_SALT, cx, y, depth + 17, pid);
        return clamp(76 + wear / 4);
    }
    let body = material_noise(
        seed,
        MATERIAL_SALT,
        panel,
        (y + y_offset).div_euclid(course_height),
        depth,
        pid,
    );
    blend(body, fine, 70)
}

/// Interpolated noise whose X axis closes exactly at the seam.
fn smooth_noise_2d(
    seed: i64,
    x: i32,
    depth: i32,
    x_scale: i32,
    depth_scale: i32,
    circumference: i32,
) -> f64 {
    let cx = x.rem_euclid(circumference);
    let x_cells = circumference / x_scale + i32::from(circumference % x_scale != 0);
    let cell = f64::from(cx) * f64::from(x_cells) / f64::from(circumference);
    let x0 = cell.floor() as i32;
    let x1 = (x0 + 1) % x_cells;
    let d0 = depth.div_euclid(depth_scale);
    let d1 = d0 + 1;
    let tx = smooth_step(cell - f64::from(x0));
    let td = smooth_step(f64::from(depth.rem_euclid(depth_scale)) / f64::from(depth_scale));
    let low = lerp(unit_noise_2d(seed, x0, d0), unit_noise_2d(seed, x1, d0), tx);
    let high = lerp(unit_noise_2d(seed, x0, d1), unit_noise_2d(seed, x1, d1), tx);
    lerp(low, high, td)
}

fn unit_noise_2d(seed: i64, x: i32, depth: i32) -> f64 {
    let value = mix(seed
        ^ DECAY_SALT
        ^ i64::from(x).wrapping_mul(K_X)
        ^ i64::from(depth).wrapping_mul(K_DECAY_D));
    ((value as u64) >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

fn material_noise(seed: i64, salt: i64, x: i32, y: i32, depth: i32, palette: i32) -> i32 {
    let value = seed
        ^ salt
        ^ i64::from(x).wrapping_mul(K_X)
        ^ i64::from(y).wrapping_mul(K_Y)
        ^ i64::from(depth).wrapping_mul(K_D)
        ^ (i64::from(palette) << 41);
    unsigned_mod(mix(value), 100)
}

fn blend(coarse: i32, fine: i32, coarse_weight: i32) -> i32 {
    clamp((coarse * coarse_weight + fine * (100 - coarse_weight)) / 100)
}

fn clamp(value: i32) -> i32 {
    value.clamp(0, 99)
}

fn smooth_step(v: f64) -> f64 {
    v * v * (3.0 - 2.0 * v)
}

fn lerp(from: f64, to: f64, amount: f64) -> f64 {
    from + (to - from) * amount
}

fn unsigned_mod(value: i64, modulus: i32) -> i32 {
    ((value as u64) % modulus as u64) as i32
}

/// SplitMix64's finaliser, with Java's logical shifts.
fn mix(value: i64) -> i64 {
    let mut v = value as u64;
    v ^= v >> 30;
    v = v.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    v ^= v >> 27;
    v = v.wrapping_mul(0x94D0_49BB_1331_11EB);
    (v ^ (v >> 31)) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::wall_style::Preset;

    const C: i32 = 16_384;

    #[test]
    fn rims_sit_at_both_band_edges() {
        let g = RingGeometry::new(256, C).unwrap();
        let s = RingWallStyle::DEFAULT;
        assert_eq!(rim_depth_at_z(&g, &s, -128), Some(0));
        assert_eq!(rim_depth_at_z(&g, &s, -107), Some(21));
        assert_eq!(rim_depth_at_z(&g, &s, -106), None);
        assert_eq!(rim_depth_at_z(&g, &s, 127), Some(0));
        assert_eq!(rim_depth_at_z(&g, &s, 0), None);
        assert_eq!(wall_top_exclusive(-64, 384, 160), 96);
        assert_eq!(wall_top_exclusive(-64, 384, 500), 320);
    }

    #[test]
    fn everything_is_periodic_across_the_seam() {
        for preset in Preset::ALL {
            let s = preset.style();
            for (x, y, d) in [(0, -64, 0), (5, 10, 2), (C - 1, 90, 4), (777, 40, 1)] {
                assert_eq!(
                    material_roll(&s, x, y, d, C, 9),
                    material_roll(&s, x + C, y, d, C, 9),
                    "{preset:?}"
                );
                assert_eq!(
                    top_collapse_depth(&s, x, d, C, 9),
                    top_collapse_depth(&s, x - C, d, C, 9),
                    "{preset:?}"
                );
            }
        }
    }

    #[test]
    fn rolls_stay_in_range_and_palettes_cover_their_tables() {
        for preset in Preset::ALL {
            let s = preset.style();
            for x in (0..C).step_by(97) {
                for y in (-64..96).step_by(13) {
                    let roll = material_roll(&s, x, y, 2, C, -77);
                    assert!((0..100).contains(&roll));
                }
            }
        }
        assert_eq!(
            block_for_roll(Palette::Weathered, 0),
            "minecraft:cobblestone"
        );
        assert_eq!(block_for_roll(Palette::Weathered, 99), "minecraft:andesite");
        assert_eq!(palette_blocks(Palette::Industrial).len(), 6);
    }

    #[test]
    fn decay_only_eats_the_top_and_zero_decay_keeps_it_whole() {
        let whole = RingWallStyle::custom(5, Palette::Monolith, Pattern::Engineered, 0).unwrap();
        assert!(
            (0..C)
                .step_by(31)
                .all(|x| top_collapse_depth(&whole, x, 2, C, 3) == 0)
        );
        let ruined = Preset::OvergrownRuin.style();
        let max = 2 + 70 * 30 / 100;
        let mut collapsed = 0;
        for x in 0..C {
            let depth = top_collapse_depth(&ruined, x, 0, C, 3);
            assert!((0..=max).contains(&depth));
            collapsed += i32::from(depth > 0);
            // Below the collapse everything stands.
            assert!(block_present(&ruined, x, 96 - depth - 1, 0, 96, C, 3));
        }
        assert!(collapsed > 0 && collapsed < C, "{collapsed}");
    }

    #[test]
    fn sea_lanterns_are_about_one_in_a_thousand() {
        let s = RingWallStyle::DEFAULT;
        let lanterns = (0..200_000)
            .filter(|i| rare_accent(&s, i % C, i / C, 0, C, 11, 1))
            .count();
        assert!((120..=280).contains(&lanterns), "{lanterns}");
    }
}

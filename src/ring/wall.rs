//! The ring's walls: hull plating. Each wall is cut into structural bays round the ring, about 32
//! blocks wide but each a little different, with a polished basalt pillar at each bay's start. A tuff
//! rib splits every bay into two panels, and each panel is laid in courses of its own height, 10 to
//! 14 blocks, with tuff ribs between them: plates about four wide to three tall, and no two panels
//! line up. Each course is deepslate: bricks, tiles or polished, plain or mottled with a second kind,
//! with stray blocks of basalt, tuff and cracked deepslate strewn through it and now and then a sea
//! lantern on a face. The pillars and ribs, lightly worn, run up to the very top; between them a
//! cap band of mixed deepslate and basalt, whole but for a block or two chipped off its edges here
//! and there.
//!
//! The pass that turns freshly generated chunks into ring (`plan_chunk`) also lives here: it clears
//! everything outside the band, builds the walls and lays the floor between them: the hull's plating
//! and bedrock (`hull`) at the bottom, the walls' material on top.

use super::{
    Ring,
    hull::Hull,
    layout::{THICKNESS, WORLD_HEIGHT, WORLD_MIN_Y},
    noise_map::mix,
};

pub const AIR: &str = "minecraft:air";
/// The interior floor: this many layers at the world's bottom, where vanilla puts its bedrock and
/// deepslate, become the hull and, over its `hull::LAYERS`, the walls' material.
pub const FLOOR_LAYERS: i32 = 5;
/// Interior columns this close to a wall are cleared above the wall top: crowns of trees that grew on
/// the wall reach over them.
pub const OVERHANG: i32 = 8;

const PILLAR: &str = "minecraft:polished_basalt";
const RIB: &str = "minecraft:tuff_bricks";
/// Pillar and rib blocks out of 100 that are one of their stand-ins instead.
const TRIM_NOISE: u64 = 12;
const PILLAR_STANDINS: [&str; 3] =
    ["minecraft:smooth_basalt", "minecraft:polished_deepslate", "minecraft:deepslate_tiles"];
const RIB_STANDINS: [&str; 3] =
    ["minecraft:polished_tuff", "minecraft:tuff", "minecraft:cracked_deepslate_tiles"];
/// The cap's blocks with their weight out of 100.
const CAP: [(&str, u64); 5] = [
    ("minecraft:polished_deepslate", 40),
    ("minecraft:deepslate_tiles", 22),
    ("minecraft:deepslate_bricks", 16),
    ("minecraft:polished_basalt", 12),
    ("minecraft:cracked_deepslate_tiles", 10),
];
const LAMP: &str = "minecraft:sea_lantern";
/// Panel materials with their weight out of 100, and each one's cracked form.
const PANELS: [(&str, u64, &str); 3] = [
    ("minecraft:deepslate_bricks", 48, "minecraft:cracked_deepslate_bricks"),
    ("minecraft:deepslate_tiles", 37, "minecraft:cracked_deepslate_tiles"),
    ("minecraft:polished_deepslate", 15, "minecraft:cracked_deepslate_tiles"),
];

/// About how wide a bay is: the bays share the circumference evenly, so the seam closes, and each
/// boundary then moves up to `BAY_JITTER` either way.
const BAY: i32 = 32;
const BAY_JITTER: u64 = 4;
/// A course's height: `COURSE_MIN` plus up to `COURSE_SPREAD - 1`.
const COURSE_MIN: i32 = 10;
const COURSE_SPREAD: u64 = 5;
/// Courses out of 100 laid in one material; the rest are mottled with a second.
const PLAIN: u64 = 25;
/// Panel blocks out of 100 that are a stray block instead, picked from `STRAYS` by weight.
const STRAY: u64 = 16;
const STRAYS: [(&str, u64); 5] = [
    ("minecraft:polished_basalt", 30),
    ("minecraft:tuff_bricks", 22),
    ("minecraft:deepslate_tiles", 18),
    ("minecraft:deepslate_bricks", 18),
    ("minecraft:cracked_deepslate_tiles", 12),
];
/// Cracked blocks per hundred panel blocks.
const CRACKED: u64 = 5;
/// One face block in this many is a sea lantern.
const LAMP_ODDS: u64 = 900;
/// Layers of cap at the wall's top.
const CAP_LAYERS: i32 = 2;
/// The top is chipped only this many blocks in from either face, where the weathering noise passes
/// `CHIP_ABOVE`, and by at most `CHIP_DEEPEST` blocks.
const CHIP_EDGE: i32 = 2;
const CHIP_ABOVE: f64 = 0.7;
const CHIP_DEEPEST: i32 = 2;
/// The weathering noise's lattice: a point every this many blocks round the ring and in from a face.
const SAG_STEP_X: i32 = 8;
const SAG_STEP_DEPTH: i32 = 4;

/// `height` blocks of `block` up column (`x`, `z`) from `y`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub x: i32,
    pub z: i32,
    pub y: i32,
    pub height: u32,
    pub block: &'static str,
}

/// One ring's walls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walls {
    pub ring: Ring,
    bays: i32,
}

impl Walls {
    pub fn new(ring: Ring) -> Self {
        let bays = ((f64::from(ring.circumference) / f64::from(BAY)).round() as i32).max(1);
        Self { ring, bays }
    }

    /// Every block the walls and floor are built from.
    pub fn palette() -> Vec<&'static str> {
        let mut all = vec![PILLAR, RIB, LAMP];
        all.extend(PILLAR_STANDINS);
        all.extend(RIB_STANDINS);
        all.extend(CAP.map(|c| c.0));
        all.extend(STRAYS.map(|c| c.0));
        for (block, _, cracked) in PANELS {
            all.extend([block, cracked]);
        }
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Bay `b`'s first X; bay `b + bays` is bay `b` a lap round.
    fn bay_start(&self, b: i32) -> i32 {
        let even = (i64::from(b) * i64::from(self.ring.circumference)).div_euclid(i64::from(self.bays)) as i32;
        let jitter = (self.hash(0x6261_7973, b.rem_euclid(self.bays), 0, 0) % (2 * BAY_JITTER + 1)) as i32;
        even + jitter - BAY_JITTER as i32
    }

    /// The bay `x` lies in (`0..bays`), how far into it, and its width.
    fn bay_of(&self, x: i32) -> (i32, i32, i32) {
        let x = self.ring.wrap_x(x);
        let mut b = (i64::from(x) * i64::from(self.bays) / i64::from(self.ring.circumference)) as i32;
        while self.bay_start(b + 1) <= x {
            b += 1;
        }
        while self.bay_start(b) > x {
            b -= 1;
        }
        let start = self.bay_start(b);
        (b.rem_euclid(self.bays), x - start, self.bay_start(b + 1) - start)
    }

    fn hash(&self, salt: u64, a: i32, b: i32, c: i32) -> u64 {
        let mut h = mix(self.ring.seed as u64 ^ salt);
        for v in [a, b, c] {
            h = mix(h ^ u64::from(v as u32));
        }
        h
    }

    /// How many blocks have fallen off the top of wall column (`x`, `depth`).
    fn sag(&self, x: i32, depth: i32) -> i32 {
        let in_from_face = depth.min(THICKNESS - 1 - depth);
        if in_from_face >= CHIP_EDGE || self.bay_of(x).1 == 0 {
            return 0;
        }
        let x = self.ring.wrap_x(x);
        let weather = self.weathering(x, depth);
        if weather < CHIP_ABOVE {
            return 0;
        }
        // Deeper on the very edge and where the noise is strongest, ragged block to block.
        let strength = (weather - CHIP_ABOVE) / (1.0 - CHIP_ABOVE);
        let ragged = (self.hash(0x6a69_7474, x, depth, 0) % 2) as f64;
        let chip = (strength * 2.0 + ragged - f64::from(in_from_face)).round() as i32;
        chip.clamp(0, CHIP_DEEPEST)
    }

    /// Smooth noise in 0..1 over the wall, closing at the seam.
    fn weathering(&self, x: i32, depth: i32) -> f64 {
        let cells = self.ring.circumference / SAG_STEP_X;
        let (ix, fx) = (x / SAG_STEP_X, f64::from(x % SAG_STEP_X) / f64::from(SAG_STEP_X));
        let (id, fd) = (depth / SAG_STEP_DEPTH, f64::from(depth % SAG_STEP_DEPTH) / f64::from(SAG_STEP_DEPTH));
        let at = |i: i32, d: i32| (self.hash(0x7765_6174, i.rem_euclid(cells), d, 0) % 1024) as f64 / 1023.0;
        let ease = |t: f64| t * t * (3.0 - 2.0 * t);
        let (sx, sd) = (ease(fx), ease(fd));
        let near = at(ix, id) + (at(ix + 1, id) - at(ix, id)) * sx;
        let far = at(ix, id + 1) + (at(ix + 1, id + 1) - at(ix, id + 1)) * sx;
        near + (far - near) * sd
    }

    /// A panel material by its weight, from `roll` in 0..100.
    fn panel_material(roll: u64) -> (&'static str, u64, &'static str) {
        let mut roll = roll % 100;
        for p in PANELS {
            if roll < p.1 {
                return p;
            }
            roll -= p.1;
        }
        PANELS[0]
    }

    /// `base`, or now and then one of its `standins`: a little wear on the pillars and ribs.
    fn trim(&self, base: &'static str, standins: &[&'static str], x: i32, y: i32, depth: i32) -> &'static str {
        let h = self.hash(0x7472_696d, self.ring.wrap_x(x), y, depth);
        if h % 100 < TRIM_NOISE { standins[((h >> 32) % standins.len() as u64) as usize] } else { base }
    }

    /// The material at (`x`, `y`) of a wall slice `depth` blocks in from the band's edge, as if
    /// nothing had fallen.
    pub fn material(&self, x: i32, y: i32, depth: i32) -> &'static str {
        // Pillars and the ribs between panels run all the way up, through the cap.
        let (bay, pos, width) = self.bay_of(x);
        if pos == 0 {
            return self.trim(PILLAR, &PILLAR_STANDINS, x, y, depth);
        }
        // Two panels a bay, split off-centre.
        let split = width / 2 + (self.hash(0x7370_6c69, bay, 0, 0) % 7) as i32 - 3;
        if pos == split {
            return self.trim(RIB, &RIB_STANDINS, x, y, depth);
        }
        if y >= self.ring.wall_top() - CAP_LAYERS {
            let mut roll = self.hash(0x6361_7073, self.ring.wrap_x(x), y, depth) % 100;
            for (block, weight) in CAP {
                if roll < weight {
                    return block;
                }
                roll -= weight;
            }
        }
        let panel = bay * 2 + i32::from(pos > split);
        // The panel's own courses.
        let up = y - WORLD_MIN_Y;
        let h = self.hash(0x636f_7572, panel, 0, 0);
        let height = COURSE_MIN + (h % COURSE_SPREAD) as i32;
        let shifted = up + ((h >> 16) % height as u64) as i32;
        if shifted % height == 0 {
            return self.trim(RIB, &RIB_STANDINS, x, y, depth);
        }
        let course = shifted / height;
        let x = self.ring.wrap_x(x);
        let cell = self.hash(0x6365_6c6c, x, y, depth);
        if (depth == 0 || depth == THICKNESS - 1) && cell % LAMP_ODDS == 0 {
            return LAMP;
        }
        let looks = self.hash(0x7061_6e65, panel, course, 0);
        let mut pick = Self::panel_material(looks);
        if looks % 1000 / 10 >= PLAIN {
            // Mottled: 20 to 45 in a hundred blocks of a second kind.
            let second = Self::panel_material(looks >> 20);
            if (cell >> 12) % 100 < 20 + (looks >> 40) % 26 {
                pick = second;
            }
        }
        if (cell >> 32) % 100 < STRAY {
            let mut roll = (cell >> 40) % 100;
            for (block, weight) in STRAYS {
                if roll < weight {
                    return block;
                }
                roll -= weight;
            }
        }
        if (cell >> 24) % 100 < CRACKED { pick.2 } else { pick.0 }
    }

    /// Wall column (`x`, `depth`)'s first Y above what still stands.
    pub fn standing_top(&self, x: i32, depth: i32) -> i32 {
        self.ring.wall_top() - self.sag(x, depth)
    }

    /// The block at (`x`, `y`) of wall slice `depth`, or `None` where it has fallen or is above.
    pub fn block(&self, x: i32, y: i32, depth: i32) -> Option<&'static str> {
        (y >= WORLD_MIN_Y && y < self.standing_top(x, depth)).then(|| self.material(x, y, depth))
    }

    /// The runs that turn freshly generated chunk (`chunk_x`, `chunk_z`) into ring: air outside the
    /// band, wall in the walls, and between them the floor (plus air above the wall top beside the
    /// walls, where trees on them could reach over).
    pub fn plan_chunk(&self, chunk_x: i32, chunk_z: i32) -> Vec<Run> {
        let r = &self.ring;
        let (x0, z0) = (chunk_x * 16, chunk_z * 16);
        let world_top = WORLD_MIN_Y + WORLD_HEIGHT;
        let top = r.wall_top();
        let hull = Hull::new(*r);
        let mut runs = Vec::new();
        for x in x0..x0 + 16 {
            for z in z0..z0 + 16 {
                if !r.in_band(z) {
                    runs.push(Run { x, z, y: WORLD_MIN_Y, height: WORLD_HEIGHT as u32, block: AIR });
                } else if r.in_wall(z) {
                    self.wall_runs(&mut runs, x, z);
                } else {
                    let d = r.depth(z);
                    for layer in 0..FLOOR_LAYERS {
                        let y = WORLD_MIN_Y + layer;
                        let block = hull.block(x, y, z).unwrap_or_else(|| self.material(x, y + d, 1));
                        runs.push(Run { x, z, y, height: 1, block });
                    }
                    if d - THICKNESS < OVERHANG && top < world_top {
                        runs.push(Run { x, z, y: top, height: (world_top - top) as u32, block: AIR });
                    }
                }
            }
        }
        runs
    }

    /// Wall column (`x`, `z`) as `plan_chunk` builds it, or `None` off the walls.
    pub fn wall_column(&self, x: i32, z: i32) -> Option<Vec<Run>> {
        self.ring.in_wall(z).then(|| {
            let mut runs = Vec::new();
            self.wall_runs(&mut runs, x, z);
            runs
        })
    }

    /// Wall column (`x`, `z`): its blocks bottom to top, then air to the world's top.
    fn wall_runs(&self, runs: &mut Vec<Run>, x: i32, z: i32) {
        let depth = self.ring.depth(z);
        let standing = self.standing_top(x, depth);
        for y in WORLD_MIN_Y..standing {
            let block = self.material(x, y, depth);
            match runs.last_mut() {
                Some(last) if last.x == x && last.z == z && last.block == block => last.height += 1,
                _ => runs.push(Run { x, z, y, height: 1, block }),
            }
        }
        let world_top = WORLD_MIN_Y + WORLD_HEIGHT;
        if standing < world_top {
            runs.push(Run { x, z, y: standing, height: (world_top - standing) as u32, block: AIR });
        }
    }

    /// The interior columns of chunk (`chunk_x`, `chunk_z`) within `OVERHANG` of a wall, each with the
    /// span from sea level to the wall top: where a spring in the wall's face can have left flowing
    /// water once the pass walled its source in.
    pub fn spring_cells(&self, chunk_x: i32, chunk_z: i32, sea_level: i32) -> Vec<(i32, i32, i32, u32)> {
        let r = &self.ring;
        let top = r.wall_top();
        if top <= sea_level {
            return Vec::new();
        }
        let mut cells = Vec::new();
        for z in chunk_z * 16..chunk_z * 16 + 16 {
            if !r.in_band(z) || r.in_wall(z) || r.depth(z) - THICKNESS >= OVERHANG {
                continue;
            }
            for x in chunk_x * 16..chunk_x * 16 + 16 {
                cells.push((x, z, sea_level, (top - sea_level) as u32));
            }
        }
        cells
    }

    /// Whether chunk row `chunk_z` lies wholly between the walls and out of their overhang (nothing
    /// there shows from afar, so its pass can wait).
    pub fn is_inner_chunk(&self, chunk_z: i32) -> bool {
        self.ring.inner_chunk_row(chunk_z, OVERHANG)
    }

    /// Whether chunk row `chunk_z` lies wholly outside the band.
    pub fn is_exterior_chunk(&self, chunk_z: i32) -> bool {
        self.ring.outside_chunk_row(chunk_z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walls() -> Walls {
        Walls::new(Ring::new(16384, 256, 213, 42).unwrap())
    }

    fn block_at(runs: &[Run], x: i32, y: i32, z: i32) -> Option<&'static str> {
        runs.iter()
            .find(|r| r.x == x && r.z == z && y >= r.y && y < r.y + r.height as i32)
            .map(|r| r.block)
    }

    #[test]
    fn rows_outside_the_band_become_void() {
        let w = walls();
        let runs = w.plan_chunk(3, 8);
        assert_eq!(runs.len(), 256);
        assert!(runs.iter().all(|r| r.block == AIR && r.height == 384 && r.y == -64));
        assert!(w.is_exterior_chunk(-9) && !w.is_exterior_chunk(-8));
    }

    #[test]
    fn wall_columns_are_filled_to_their_standing_top_and_air_above() {
        let w = walls();
        let runs = w.plan_chunk(10, -8);
        for x in 160..176 {
            for z in -128..-112 {
                let covered: u32 = runs.iter().filter(|r| r.x == x && r.z == z).map(|r| r.height).sum();
                assert_eq!(covered, 384, "column {x} {z}");
                let standing = w.standing_top(x, w.ring.depth(z));
                assert!(standing <= 149 && standing >= 149 - CHIP_DEEPEST, "{standing}");
                assert_eq!(block_at(&runs, x, standing, z), Some(AIR));
                assert_ne!(block_at(&runs, x, standing - 1, z), Some(AIR));
                assert_ne!(block_at(&runs, x, -64, z), Some(AIR));
            }
        }
        let runs = w.plan_chunk(10, -7);
        // All five floor layers, the hull's open one at the bottom among them.
        let floor: Vec<_> = runs.iter().filter(|r| r.z == -100 && r.y < -59).collect();
        assert_eq!(floor.len(), 16 * FLOOR_LAYERS as usize);
        assert!(floor.iter().all(|r| r.height == 1 && (r.block != AIR || r.y == -64)));
    }

    #[test]
    fn bays_vary_and_the_top_is_only_chipped_at_its_edges() {
        let w = walls();
        let (mut pillars, mut chipped, mut widths) = (0, 0, std::collections::BTreeSet::new());
        for x in 0..16384 {
            let (_, pos, width) = w.bay_of(x);
            widths.insert(width);
            assert_eq!(w.sag(x, 5), 0);
            assert_eq!(w.sag(x, THICKNESS / 2), 0);
            let edge = w.sag(x, 0);
            assert!(edge <= CHIP_DEEPEST);
            if pos == 0 {
                assert_eq!(edge, 0);
                let m = w.material(x, 0, 5);
                assert!(m == PILLAR || PILLAR_STANDINS.contains(&m), "{m}");
                pillars += 1;
            } else if edge > 0 {
                chipped += 1;
            }
        }
        assert_eq!(pillars, 512);
        assert!((500..6000).contains(&chipped), "{chipped}");
        assert!(widths.len() > 6 && *widths.first().unwrap() >= 24 && *widths.last().unwrap() <= 40);
    }

    #[test]
    fn panels_are_about_four_by_three() {
        let w = walls();
        for bay in 0..50 {
            for half in 0..2 {
                let panel = bay * 2 + half;
                let height = COURSE_MIN + (w.hash(0x636f_7572, panel, 0, 0) % COURSE_SPREAD) as i32;
                // About four wide (half a bay) to three tall.
                assert!((10..=14).contains(&height));
            }
        }
    }

    #[test]
    fn the_seam_closes() {
        let w = walls();
        let a = w.plan_chunk(0, -8);
        let b = w.plan_chunk(1024, -8);
        assert_eq!(a.len(), b.len());
        for (ra, rb) in a.iter().zip(&b) {
            assert_eq!((ra.x + 16384, ra.y, ra.z, ra.height, ra.block), (rb.x, rb.y, rb.z, rb.height, rb.block));
        }
        assert_eq!(w.bay_of(16384), w.bay_of(0));
        assert_eq!(w.bay_of(-1), w.bay_of(16383));
    }

    #[test]
    fn the_mix_looks_like_deepslate_hull() {
        let w = walls();
        let mut counts = std::collections::BTreeMap::new();
        for x in 0..4096 {
            for y in (-64..140).step_by(3) {
                *counts.entry(w.material(x, y, 0)).or_insert(0u32) += 1;
            }
        }
        let total: u32 = counts.values().sum();
        let share = |b: &str| f64::from(*counts.get(b).unwrap_or(&0)) / f64::from(total);
        assert!(share("minecraft:deepslate_bricks") > 0.3);
        assert!(share("minecraft:deepslate_tiles") > 0.2);
        assert!(share(PILLAR) > 0.015 && share(RIB) > 0.07);
        assert!(share(LAMP) > 0.0 && share(LAMP) < 0.005);
        assert!(counts.keys().all(|b| Walls::palette().contains(b)));
        let top: std::collections::BTreeSet<_> = (0..64).map(|x| w.material(x, 148, 3)).collect();
        assert!(top.len() >= 4, "{top:?}");
        // The pillars reach the top.
        let pillar = (0..64).find(|&x| w.bay_of(x).1 == 0).unwrap();
        let worn = (-64..149).filter(|&y| w.material(pillar, y, 0) != PILLAR).count();
        assert!((5..60).contains(&worn), "{worn}");
        assert!((-64..149).all(|y| {
            let m = w.material(pillar, y, 0);
            m == PILLAR || PILLAR_STANDINS.contains(&m)
        }));
    }

    #[test]
    fn crowns_and_springs_beside_the_walls() {
        let w = walls();
        let top = w.ring.wall_top();
        let runs = w.plan_chunk(0, -7);
        let cleared = |z: i32| runs.iter().any(|r| r.z == z && r.y == top && r.block == AIR);
        assert!(cleared(-106) && cleared(-99) && !cleared(-98));
        let cells = w.spring_cells(0, -7, 63);
        assert_eq!(cells.len(), 16 * 8);
        assert!(cells.iter().all(|&(_, z, y, h)| (-106..=-99).contains(&z) && y == 63 && h == 86));
        assert!(w.spring_cells(0, 0, 63).is_empty());
        assert!(w.is_inner_chunk(0) && !w.is_inner_chunk(-7) && !w.is_inner_chunk(-8));
        assert!(w.wall_column(0, -128).is_some() && w.wall_column(0, 0).is_none());
    }
}

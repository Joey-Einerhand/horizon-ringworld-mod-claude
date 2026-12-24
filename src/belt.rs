//! The biome belt (TODO §4.3): the Overworld's climate driven round the ring so every ✓ biome gets a
//! stretch of its own and no ✗ biome appears.
//!
//! Vanilla picks a biome from six climate values (temperature, humidity, continentalness, erosion,
//! depth, weirdness) by the nearest entry of the Overworld's parameter table
//! (`<resources>/biome-parameters/overworld.json`). The ring's climate becomes
//!
//! ```text
//! value = belt(x) + weight(x) · vanilla(x, z)
//! ```
//!
//! for each of temperature, humidity (vegetation), continentalness, erosion and weirdness (ridges):
//! the ring is cut into one segment per ✓ biome, each with a **core** where `belt` is a point inside
//! that biome's entry and `weight` is 0, so the core is that biome across the whole band. Between
//! cores the belt eases from one point to the next and vanilla's noise comes back in, so borders
//! wander and 🎲 biomes turn up by chance. Terrain reads the same continentalness, erosion and
//! weirdness, so mountains rise under peak biomes and the sea under ocean biomes. Depth stays
//! vanilla's: a ✓ cave biome rides on its land's segment, whose point is also inside the cave's entry.
//!
//! ✗ biomes are taken out of the table the world's biome source uses, so a neighbour stands in
//! wherever the climate would have made one.

use crate::create::options::{CAVE_LAND, RingOptions, Tri};
use mod_api::{DensityFunction, DensityFunctionType, serde_json};
use std::sync::Arc;

/// The climate axes the belt drives, in this order.
pub const AXES: [&str; 5] = ["temperature", "humidity", "continentalness", "erosion", "weirdness"];
/// The density entries that carry them in 26.3.
pub const DENSITIES: [&str; 5] = [
    "minecraft:overworld/temperature",
    "minecraft:overworld/vegetation",
    "minecraft:overworld/continents",
    "minecraft:overworld/erosion",
    "minecraft:overworld/ridges",
];
/// The density node type names (`ringworld:belt`, `ringworld:belt_weight`).
pub const VALUE: &str = "belt";
pub const WEIGHT: &str = "belt_weight";
/// How much of vanilla's noise is mixed in at the border between two segments: there the land is
/// mostly vanilla's own mix, so biomes run into each other with patches of others in between.
pub const NOISE: f32 = 0.75;
/// Less on continentalness: vanilla's is below the coast about half the time, so at 0.75 most borders
/// between two land biomes sank under the sea. At this share land points (≈ 0.1 … 0.3) stay near the
/// coast or above, and the sea comes where a segment's point puts it.
const CONTINENT_NOISE: f32 = 0.35;

/// The most vanilla noise `axis` gets at a border.
fn border_noise(axis: usize) -> f32 {
    if axis == 2 { CONTINENT_NOISE } else { NOISE }
}
/// The most vanilla noise a core keeps (on an axis where its biome's entry has room for it), so the
/// core's terrain still rolls instead of lying flat.
const SPREAD_MAX: f32 = 0.35;
/// The least vanilla noise the terrain's own erosion and weirdness keep in a core
/// ([`Belt::terrain`]): the biome reads the belt's narrow climate, the land's shape a looser copy, so
/// a core's ground still has hills and valleys.
pub const TERRAIN_SPREAD: f32 = 0.45;
/// The erosion the terrain's copy aims a core at ([`Belt::terrain`]): as near this as the biome's
/// entries allow. A core's point sits wherever it is safest from cave biomes, which for most land is
/// erosion near -0.8; vanilla's terrain raises such ground into a plateau with a cliff round it.
const TERRAIN_EROSION: f32 = 0.0;
/// How far borders wander, in blocks: x is pushed back and forth by a noise over x and z before the
/// belt is read, so a border winds and sends lobes into its neighbours instead of running straight
/// across the band.
const WARP: f32 = 110.0;
/// The noise sum is stretched by this before use.
const WARP_STRETCH: f32 = 2.2;
/// Over how many blocks past a core's edge the wander grows to [`WARP`]; cores stay put.
const WARP_RAMP: f32 = 48.0;
/// The wander's noise: cells along the ring (blocks, dividing every circumference) and across it,
/// and weights. Long along the ring so the push changes slowly there and a border keeps one line
/// that winds across the band (the finest octave folds it now and then: a patch of the neighbour).
const WARP_OCTAVES: [(i32, i32, f32); 3] = [(256, 96, 0.5), (128, 48, 0.3), (64, 24, 0.2)];
/// The axes the terrain reads its own copy of (erosion, weirdness).
pub const TERRAIN_AXES: [usize; 2] = [3, 4];
/// The depth of a valley the surface biome must still win in (unless a cave rides on it).
const VALLEY: f32 = 0.3;
/// The share of a segment that is its core: its biome is certain there (planned structures stand
/// in it), and from its edge out vanilla's noise grows toward [`NOISE`] at the border.
const CORE: f32 = 0.3;
/// The narrowest core half, in blocks.
const CORE_HALF_MIN: i32 = 40;
/// Outside the band the climate is pinned here on every axis but continentalness, which only
/// [`OUTSIDE`]'s entry reaches: no structure stands in the void, so none starts outside the band.
pub const OUTSIDE_VALUE: f32 = 2.0;
pub const OUTSIDE: &str = "minecraft:the_void";
const OUTSIDE_AXES: [bool; 5] = [true, true, false, true, true];

/// The belt and biome table of the world last opened (for `/ringworld biomes`, spawn and structures).
static CURRENT: std::sync::RwLock<Option<(Belt, Vec<Entry>)>> = std::sync::RwLock::new(None);

pub fn set_current(belt: Option<(Belt, Vec<Entry>)>) {
    *CURRENT.write().unwrap() = belt;
}

pub fn current() -> Option<(Belt, Vec<Entry>)> {
    CURRENT.read().unwrap().clone()
}

/// One entry of the parameter table.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub biome: String,
    /// `[min, max]` per axis of [`AXES`].
    pub ranges: [[f32; 2]; 5],
    pub depth: [f32; 2],
    pub offset: f32,
}

impl Entry {
    fn centre(&self) -> [f32; 5] {
        self.ranges.map(|[a, b]| (a + b) / 2.0)
    }

    pub fn surface(&self) -> bool {
        self.depth[0] <= 0.0 && self.depth[1] >= 0.0
    }

    /// How roomy the entry is (product of its widths inside -1..1).
    fn room(&self) -> f32 {
        self.ranges.iter().map(|[a, b]| (b - a).max(0.0) + 1e-3).product()
    }

    /// The squared distance vanilla ranks entries by.
    pub fn distance(&self, point: &[f32; 5], depth: f32) -> f32 {
        let d = |[a, b]: [f32; 2], v: f32| {
            if v < a {
                a - v
            } else if v > b {
                v - b
            } else {
                0.0
            }
        };
        let mut sum = d(self.depth, depth).powi(2) + self.offset.powi(2);
        for (r, v) in self.ranges.iter().zip(point) {
            sum += d(*r, *v).powi(2);
        }
        sum
    }

    fn to_json(&self) -> serde_json::Value {
        let mut p = serde_json::Map::new();
        for (axis, r) in AXES.iter().zip(&self.ranges) {
            p.insert(axis.to_string(), serde_json::json!(r));
        }
        p.insert("depth".into(), serde_json::json!(self.depth));
        p.insert("offset".into(), serde_json::json!(self.offset));
        serde_json::json!({ "biome": self.biome, "parameters": p })
    }
}

/// The parameter table, from the report's JSON (`{"biomes": [{"biome", "parameters"}]}`).
pub fn parse_table(text: &str) -> Result<Vec<Entry>, String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let list = json["biomes"].as_array().ok_or("no biomes list")?;
    let range = |v: &serde_json::Value| -> Option<[f32; 2]> {
        match v {
            serde_json::Value::Number(n) => {
                let x = n.as_f64()? as f32;
                Some([x, x])
            }
            serde_json::Value::Array(a) if a.len() == 2 => {
                Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32])
            }
            _ => None,
        }
    };
    list.iter()
        .map(|e| {
            let p = &e["parameters"];
            let mut ranges = [[0.0; 2]; 5];
            for (k, axis) in AXES.iter().enumerate() {
                ranges[k] = range(&p[*axis]).ok_or_else(|| format!("bad {axis}"))?;
            }
            Ok(Entry {
                biome: e["biome"].as_str().ok_or("no biome")?.to_owned(),
                ranges,
                depth: range(&p["depth"]).ok_or("bad depth")?,
                offset: p["offset"].as_f64().unwrap_or(0.0) as f32,
            })
        })
        .collect()
}

/// The biome vanilla picks for a climate point.
pub fn nearest<'a>(table: &'a [Entry], point: &[f32; 5], depth: f32) -> Option<&'a str> {
    table
        .iter()
        .min_by(|a, b| a.distance(point, depth).total_cmp(&b.distance(point, depth)))
        .map(|e| e.biome.as_str())
}

/// The table without the ✗ biomes (None when nothing is left out).
pub fn filtered(table: &[Entry], opts: &RingOptions) -> Option<Vec<Entry>> {
    let kept: Vec<Entry> =
        table.iter().filter(|e| opts.effective_biome(&e.biome) != Tri::Never).cloned().collect();
    (kept.len() != table.len() && !kept.is_empty()).then_some(kept)
}

/// A multi-noise biome source listing `table`, plus the void outside the band.
pub fn biome_source_json(table: &[Entry]) -> serde_json::Value {
    let mut list: Vec<serde_json::Value> = table.iter().map(Entry::to_json).collect();
    list.extend(outside_entries().iter().map(Entry::to_json));
    serde_json::json!({ "type": "minecraft:multi_noise", "biomes": list })
}

/// The void's entries: only the pinned outside point reaches them. They cover only depths vanilla's
/// own entries cover (the surface, and 1.0–1.1 below), so high in the sky or deep down inside the band
/// a real entry is always as near in depth and far nearer in climate.
pub fn outside_entries() -> [Entry; 2] {
    let v = OUTSIDE_VALUE;
    let entry = |depth: [f32; 2]| Entry {
        biome: OUTSIDE.to_owned(),
        ranges: std::array::from_fn(|k| if OUTSIDE_AXES[k] { [v, v] } else { [-v, v] }),
        depth,
        offset: 0.0,
    };
    [entry([0.0, 0.0]), entry([1.0, 1.1])]
}

/// One ✓ biome's stretch of the ring.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub biome: String,
    /// A ✓ cave biome under this segment's core, if any.
    pub cave: Option<String>,
    pub start: i32,
    pub len: i32,
    /// The climate point of the core.
    pub point: [f32; 5],
    /// How much of vanilla's noise the core keeps on each axis without leaving its biome's entry
    /// (the cave's too) or coming near another cave's.
    pub spread: [f32; 5],
}

impl Segment {
    pub fn centre(&self) -> i32 {
        self.start + self.len / 2
    }

    /// Half the core's length, in blocks.
    pub fn core_half(&self) -> i32 {
        ((self.len as f32 * CORE / 2.0) as i32).max(CORE_HALF_MIN).min(self.len / 2)
    }

    /// The climate points the core can reach: its point pushed as far as its spread lets vanilla's
    /// noise (clamped to -1..1) push it, one axis at a time.
    fn reach(&self) -> Vec<[f32; 5]> {
        let mut out = vec![self.point];
        for k in 0..5 {
            for v in [-1.0, 1.0] {
                let mut p = self.point;
                p[k] = (1.0 - self.spread[k]) * p[k] + self.spread[k] * v;
                out.push(p);
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Belt {
    pub circumference: i32,
    pub segments: Vec<Segment>,
    /// ✓ cave biomes no segment's land can carry.
    pub unplaced: Vec<String>,
    /// The band's edges (Z, inclusive); outside them the climate is [`OUTSIDE_VALUE`].
    pub band: Option<[i32; 2]>,
}

/// Biomes that are thin by nature get a shorter segment.
fn share(biome: &str) -> f32 {
    match biome.rsplit(':').next().unwrap_or(biome) {
        "river" | "frozen_river" | "beach" | "snowy_beach" | "stony_shore" => 0.5,
        _ => 1.0,
    }
}

/// Dry land to stand on: not sea, river, beach or shore.
pub fn is_land(biome: &str) -> bool {
    let path = biome.rsplit(':').next().unwrap_or(biome);
    !(path.contains("ocean") || path.contains("river") || path.contains("beach") || path == "stony_shore")
}

/// A splitmix step, for seed-dependent choices that don't depend on the platform.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Value noise in -1..1 on a grid of `cx` × `cz` blocks that repeats every `period` blocks along x.
fn lap_noise(x: i32, z: i32, [cx, cz]: [i32; 2], period: i32, seed: u64) -> f32 {
    let cells = (period / cx).max(1);
    let x = x.rem_euclid(period);
    let (ix, iz) = (x.div_euclid(cx), z.div_euclid(cz));
    let (tx, tz) = ((x - ix * cx) as f32 / cx as f32, (z - iz * cz) as f32 / cz as f32);
    let corner = |cx: i32, cz: i32| {
        let h = mix(seed ^ (cx.rem_euclid(cells) as u64).wrapping_mul(0x9E37_79B9) ^ (cz as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
        (h >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    };
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sz) = (smooth(tx), smooth(tz));
    let a = corner(ix, iz) + (corner(ix + 1, iz) - corner(ix, iz)) * sx;
    let b = corner(ix, iz + 1) + (corner(ix + 1, iz + 1) - corner(ix, iz + 1)) * sx;
    a + (b - a) * sz
}

/// The temperature band vanilla's builder sorts biomes into (0 frozen … 4 hot).
fn band(t: f32) -> usize {
    [-0.45, -0.15, 0.2, 0.55].iter().filter(|edge| t >= **edge).count()
}

impl Belt {
    /// Plans the belt: one segment per ✓ surface biome present in the table.
    pub fn plan(table: &[Entry], opts: &RingOptions, circumference: i32, seed: i64) -> Belt {
        let caves: Vec<(&str, &str)> = CAVE_LAND
            .iter()
            .filter(|(cave, _)| opts.biome(cave) == Tri::Always)
            .map(|(c, l)| (*c, *l))
            .collect();
        let surface: std::collections::BTreeSet<&str> =
            table.iter().filter(|e| e.surface()).map(|e| e.biome.as_str()).collect();
        let cave_entries: Vec<&Entry> =
            table.iter().filter(|e| !surface.contains(e.biome.as_str())).collect();
        let mut biomes: Vec<&str> = table
            .iter()
            .filter(|e| e.surface() && opts.effective_biome(&e.biome) == Tri::Always)
            .map(|e| e.biome.as_str())
            .collect();
        biomes.sort();
        biomes.dedup();
        let mut planned: Vec<Segment> = biomes
            .iter()
            .map(|biome| {
                let cave = caves.iter().find(|(_, land)| land == biome).map(|(c, _)| *c);
                Segment {
                    biome: biome.to_string(),
                    cave: cave.map(str::to_owned),
                    start: 0,
                    len: 0,
                    point: choose_point(table, &cave_entries, biome, cave),
                    spread: [0.0; 5],
                }
            })
            .collect();
        // Other ✓ cave biomes ride on the land whose entry overlaps theirs most.
        let mut others: Vec<&str> = table
            .iter()
            .filter(|e| opts.biome(&e.biome) == Tri::Always)
            .map(|e| e.biome.as_str())
            // A cave biome: no entry of it reaches the surface.
            .filter(|b| !surface.contains(b))
            .filter(|b| !planned.iter().any(|s| s.cave.as_deref() == Some(*b)))
            .collect();
        others.sort();
        others.dedup();
        let mut unplaced = Vec::new();
        for cave in others {
            let best = planned
                .iter()
                .enumerate()
                .filter(|(_, s)| s.cave.is_none())
                .filter_map(|(i, s)| best_point(table, &cave_entries, &s.biome, Some(cave)).map(|(p, room)| (i, p, room)))
                .max_by(|a, b| a.2.total_cmp(&b.2));
            match best {
                Some((i, point, _)) => {
                    planned[i].cave = Some(cave.to_owned());
                    planned[i].point = point;
                }
                None => unplaced.push(cave.to_owned()),
            }
        }
        for s in &mut planned {
            s.spread = spread(table, &cave_entries, s);
        }
        // Snake through the temperature bands (sea to inland, then back), then lay the snake out
        // up-and-back so neighbours stay close in climate all the way round, seam included.
        planned.sort_by(|a, b| {
            let (ba, bb) = (band(a.point[0]), band(b.point[0]));
            let dir = if ba % 2 == 0 { 1.0 } else { -1.0 };
            ba.cmp(&bb).then((dir * a.point[2]).total_cmp(&(dir * b.point[2])))
        });
        let mut ring: Vec<Segment> = planned.iter().step_by(2).cloned().collect();
        let back: Vec<Segment> = planned.iter().skip(1).step_by(2).cloned().collect();
        ring.extend(back.into_iter().rev());
        // Seed: where round the ring the belt starts.
        if !ring.is_empty() {
            let turn = (mix(seed as u64) % ring.len() as u64) as usize;
            ring.rotate_left(turn);
        }
        let total: f32 = ring.iter().map(|s| share(&s.biome)).sum();
        let mut x = 0.0f32;
        let start_offset = (mix(seed as u64 ^ 0x5EED) % circumference.max(1) as u64) as i32;
        let mut starts = Vec::with_capacity(ring.len());
        for s in &ring {
            starts.push(x.round() as i32);
            x += share(&s.biome) / total * circumference as f32;
        }
        for (i, s) in ring.iter_mut().enumerate() {
            let next = starts.get(i + 1).copied().unwrap_or(circumference);
            s.start = (starts[i] + start_offset).rem_euclid(circumference.max(1));
            s.len = next - starts[i];
        }
        Belt { circumference, segments: ring, unplaced, band: None }
    }

    /// The climate value and noise weight at (`x`, `z`): [`Belt::at`] inside the band, the void's
    /// point outside it.
    pub fn at_xz(&self, axis: usize, x: i32, z: i32) -> (f32, f32) {
        match self.band {
            Some([lo, hi]) if (z < lo || z > hi) && OUTSIDE_AXES[axis] => (OUTSIDE_VALUE, 0.0),
            _ => self.at(axis, self.warp(x, z)),
        }
    }

    /// Where the belt is read for column (`x`, `z`): `x` pushed along the ring by up to [`WARP`]
    /// blocks, nothing in a core. The noise repeats every lap.
    pub fn warp(&self, x: i32, z: i32) -> i32 {
        let Some((i, off)) = self.locate(x) else { return x };
        let seg = &self.segments[i];
        let n = self.segments.len();
        let half_len = seg.len as f32 / 2.0;
        let from_centre = off as f32 + 0.5 - half_len;
        let other = if from_centre < 0.0 { &self.segments[(i + n - 1) % n] } else { &self.segments[(i + 1) % n] };
        // Blocks to the nearer core, this segment's or the neighbour's (the same from both sides of
        // a border, so the wander never jumps there).
        let to_core = (from_centre.abs() - seg.core_half() as f32)
            .min(half_len - from_centre.abs() + other.len as f32 / 2.0 - other.core_half() as f32);
        let past = (to_core / WARP_RAMP).clamp(0.0, 1.0);
        let amount = WARP * past * past * (3.0 - 2.0 * past);
        if amount <= 0.0 {
            return x;
        }
        let first = &self.segments[0];
        let seed = mix(first.start as u64 ^ ((self.segments.len() as u64) << 32) ^ 0x3A9);
        let n: f32 = WARP_OCTAVES
            .iter()
            .enumerate()
            .map(|(o, &(cx, cz, w))| w * lap_noise(x, z, [cx, cz], self.circumference, seed ^ o as u64))
            .sum();
        // Summed value noise mostly stays within ±0.4: stretched to fill -1..1.
        x + (amount * (n * WARP_STRETCH).clamp(-1.0, 1.0)).round() as i32
    }

    /// The segment holding `x` and how far into it `x` lies.
    fn locate(&self, x: i32) -> Option<(usize, i32)> {
        if self.segments.is_empty() || self.circumference <= 0 {
            return None;
        }
        let c = self.circumference;
        let first = self.segments[0].start;
        let pos = (x - first).rem_euclid(c);
        let i = self
            .segments
            .partition_point(|s| (s.start - first).rem_euclid(c) <= pos)
            .saturating_sub(1);
        Some((i, pos - (self.segments[i].start - first).rem_euclid(c)))
    }

    /// The belt's value on `axis` and the weight of vanilla's noise, at block `x`.
    pub fn at(&self, axis: usize, x: i32) -> (f32, f32) {
        let Some((i, off)) = self.locate(x) else { return (0.0, 1.0) };
        let n = self.segments.len();
        let seg = &self.segments[i];
        let half_len = seg.len as f32 / 2.0;
        let core = seg.core_half() as f32;
        // From the centre: u blocks; s 0 at the core's edge, 1 at the border.
        let from_centre = off as f32 + 0.5 - half_len;
        let s = ((from_centre.abs() - core) / (half_len - core).max(1.0)).clamp(0.0, 1.0);
        let smooth = |u: f32| u * u * (3.0 - 2.0 * u);
        let other = if from_centre < 0.0 { &self.segments[(i + n - 1) % n] } else { &self.segments[(i + 1) % n] };
        // Halfway to the neighbour's point at the border, where the neighbour sees the same.
        let target = seg.point[axis] + (other.point[axis] - seg.point[axis]) * 0.5 * smooth(s);
        // Vanilla's share: the core's spread, rising to NOISE at the border (the neighbour's spread
        // fades out the same way, so both sides meet).
        let spread = seg.spread[axis] + (other.spread[axis] - seg.spread[axis]) * 0.5 * smooth(s);
        let w = spread + (border_noise(axis) - spread).max(0.0) * smooth(s);
        // The climate is (1 - w)·target + w·vanilla.
        ((1.0 - w) * target, w)
    }

    /// The segment whose core holds block `x`, if one does.
    pub fn core_at(&self, x: i32) -> Option<&Segment> {
        self.segments.iter().find(|s| {
            let half = s.core_half();
            (x - s.centre()).rem_euclid(self.circumference) <= half
                || (s.centre() - x).rem_euclid(self.circumference) <= half
        })
    }

    /// Where a new world's spawn goes: the centre of the chosen biome's segment, or (Random, or a
    /// biome without a segment) of a land segment picked by the seed.
    pub fn spawn_x(&self, biome: Option<&str>, seed: i64) -> Option<i32> {
        if let Some(s) = biome.and_then(|b| self.segment_of(b)) {
            return Some(s.centre().rem_euclid(self.circumference));
        }
        let land: Vec<&Segment> = self.segments.iter().filter(|s| is_land(&s.biome)).collect();
        let pick = land.get((mix(seed as u64 ^ 0x5BA4) % land.len().max(1) as u64) as usize)?;
        Some(pick.centre().rem_euclid(self.circumference))
    }

    pub fn segment_of(&self, biome: &str) -> Option<&Segment> {
        self.segments.iter().find(|s| s.biome == biome)
    }

    /// Each planned biome and whether the table really gives it at its core's centre (and its cave
    /// below), with ✗ biomes left out of `table`. `/ringworld biomes` and the tests read this.
    pub fn audit(&self, table: &[Entry]) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        for s in &self.segments {
            // The biome at the surface, and still in a valley 0.3 deep unless a cave rides there.
            // The whole core: every point its spread reaches.
            let ok = s.reach().iter().all(|p| nearest(table, p, 0.0) == Some(s.biome.as_str()))
                && (s.cave.is_some() || nearest(table, &s.point, VALLEY) == Some(s.biome.as_str()));
            out.push((s.biome.clone(), ok));
            if let Some(cave) = &s.cave {
                let depth = table
                    .iter()
                    .find(|e| &e.biome == cave)
                    .map_or(0.5, |e| (e.depth[0] + e.depth[1]) / 2.0);
                let ok = s.reach().iter().all(|p| nearest(table, p, depth) == Some(cave.as_str()));
                out.push((cave.clone(), ok));
            }
        }
        out.extend(self.unplaced.iter().map(|c| (c.clone(), false)));
        out
    }

    /// The belt the terrain's shape reads: the same, with at least [`TERRAIN_SPREAD`] of vanilla's noise
    /// on [`TERRAIN_AXES`], and each core's erosion as near [`TERRAIN_EROSION`] as one of its biome's
    /// surface entries (`table`) allows, so ordinary land lies at ordinary heights.
    pub fn terrain(&self, table: &[Entry]) -> Belt {
        let mut out = self.clone();
        for s in &mut out.segments {
            let nearest = table
                .iter()
                .filter(|e| e.biome == s.biome && e.surface())
                .map(|e| TERRAIN_EROSION.clamp(e.ranges[3][0], e.ranges[3][1]))
                .min_by(|a, b| (a - TERRAIN_EROSION).abs().total_cmp(&(b - TERRAIN_EROSION).abs()));
            if let Some(e) = nearest {
                s.point[3] = e;
            }
            for k in TERRAIN_AXES {
                s.spread[k] = s.spread[k].max(TERRAIN_SPREAD);
            }
        }
        out
    }

    /// The density node JSON for `axis`, value or weight.
    pub fn node_json(&self, kind: &str, axis: usize) -> serde_json::Value {
        serde_json::json!({
            "type": format!("{}:{kind}", crate::MOD_ID),
            "axis": axis,
            "band": self.band,
            "circumference": self.circumference,
            "segments": self.segments.iter().map(|s| {
                serde_json::json!([s.start, s.len, s.point[0], s.point[1], s.point[2], s.point[3], s.point[4],
                    s.spread[0], s.spread[1], s.spread[2], s.spread[3], s.spread[4]])
            }).collect::<Vec<_>>(),
        })
    }

    /// `vanilla` (a climate entry's JSON) driven by the belt: `belt + weight · vanilla`, inside
    /// vanilla's own cache wrapper if it has one.
    pub fn wrap(&self, axis: usize, vanilla: serde_json::Value) -> serde_json::Value {
        let (cache, inner) = match vanilla["type"].as_str() {
            Some("minecraft:cache" | "minecraft:flat_cache" | "minecraft:cache_2d") => {
                (vanilla["type"].clone(), vanilla["input"].clone())
            }
            _ => (serde_json::Value::Null, vanilla),
        };
        let driven = serde_json::json!({
            "type": "minecraft:add",
            "left": {
                "type": "minecraft:mul",
                "left": { "type": "minecraft:clamp", "input": inner, "min": -1.0, "max": 1.0 },
                "right": self.node_json(WEIGHT, axis),
            },
            "right": self.node_json(VALUE, axis),
        });
        if cache.is_null() { driven } else { serde_json::json!({ "type": cache, "input": driven }) }
    }

    fn decode(json: &str) -> Result<(Belt, usize), String> {
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let axis = v["axis"].as_u64().filter(|a| *a < 5).ok_or("axis must be 0..4")? as usize;
        let circumference =
            v["circumference"].as_i64().filter(|c| *c > 0).ok_or("circumference must be positive")?
                as i32;
        let mut segments = Vec::new();
        for s in v["segments"].as_array().ok_or("segments must be a list")? {
            let n = |k: usize| s[k].as_f64().ok_or("segment values must be numbers");
            let spread = |k: usize| s.get(7 + k).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32;
            segments.push(Segment {
                biome: String::new(),
                cave: None,
                start: n(0)? as i32,
                len: n(1)? as i32,
                point: [n(2)? as f32, n(3)? as f32, n(4)? as f32, n(5)? as f32, n(6)? as f32],
                spread: std::array::from_fn(spread),
            });
        }
        let band = v["band"].as_array().and_then(|b| {
            Some([i32::try_from(b.first()?.as_i64()?).ok()?, i32::try_from(b.get(1)?.as_i64()?).ok()?])
        });
        Ok((Belt { circumference, segments, unplaced: Vec::new(), band }, axis))
    }
}

/// How much vanilla noise `s`'s core keeps per axis: as much as keeps every point it reaches inside
/// an entry of its biome (and of its cave), up to [`SPREAD_MAX`], and well clear of other caves.
fn spread(table: &[Entry], caves: &[&Entry], s: &Segment) -> [f32; 5] {
    let p = s.point;
    // Per axis, how far vanilla's noise may move the point and stay inside `e`.
    let room = |e: &Entry| -> Option<[f32; 5]> {
        let mut w = [0.0f32; 5];
        for k in 0..5 {
            let [lo, hi] = e.ranges[k];
            if p[k] < lo || p[k] > hi {
                return None;
            }
            // (1 - w)·p + w·v stays in [lo, hi] for every v in -1..1.
            let up = if p[k] < 1.0 { (hi.min(1.0) - p[k]) / (1.0 - p[k]) } else { 1.0 };
            let down = if p[k] > -1.0 { (p[k] - lo.max(-1.0)) / (p[k] + 1.0) } else { 1.0 };
            w[k] = (0.9 * up.min(down)).clamp(0.0, SPREAD_MAX);
        }
        Some(w)
    };
    let best = |biome: &str, depth_ok: &dyn Fn(&Entry) -> bool| -> Option<[f32; 5]> {
        table
            .iter()
            .filter(|e| e.biome == biome && depth_ok(e))
            .filter_map(room)
            .max_by(|a, b| a.iter().sum::<f32>().total_cmp(&b.iter().sum::<f32>()))
    };
    let mut w = best(&s.biome, &|e: &Entry| e.surface()).unwrap_or([0.0; 5]);
    if let Some(cave) = &s.cave {
        let c = best(cave, &|_: &Entry| true).unwrap_or([0.0; 5]);
        for k in 0..5 {
            w[k] = w[k].min(c[k]);
        }
    }
    // Keep the reach well inside the distance to the nearest other cave, so none comes up in valleys.
    let reach = (0..5).map(|k| (w[k] * (1.0 + p[k].abs())).powi(2)).sum::<f32>().sqrt();
    let clear = cave_clearance(caves, &p, s.cave.as_deref()).sqrt();
    if reach > 0.0 && reach > 0.5 * clear {
        let f = 0.5 * clear / reach;
        w = w.map(|v| v * f);
    }
    w
}

/// The climate point of a biome's core (with a cave riding on it, inside that cave's entry too).
fn choose_point(table: &[Entry], caves: &[&Entry], biome: &str, cave: Option<&str>) -> [f32; 5] {
    cave.and_then(|c| best_point(table, caves, biome, Some(c)))
        .or_else(|| best_point(table, caves, biome, None))
        .map_or([0.0; 5], |(p, _)| p)
}

/// How far (vanilla's squared distance, in a valley [`VALLEY`] deep) `point` is from the nearest entry
/// of a cave biome other than `wanted`. Vanilla picks the nearest entry, so a surface point close to a cave's entry lets
/// that cave come up wherever the ground dips (depth 0.2 and more, in valleys between peaks).
fn cave_clearance(caves: &[&Entry], point: &[f32; 5], wanted: Option<&str>) -> f32 {
    caves
        .iter()
        .filter(|e| Some(e.biome.as_str()) != wanted)
        .map(|e| e.distance(point, VALLEY))
        .fold(f32::INFINITY, f32::min)
}

/// The best point inside one of `land`'s surface entries (and, with `cave`, inside one of that
/// cave's entries too) and how good it is: first as far from unwanted caves as needed (0.25, a valley
/// 0.5 deep), then as far from its own entry's edges as it can be; under a cave, flatter ground
/// (higher erosion) also counts, so less of the cave shows in valleys.
fn best_point(table: &[Entry], caves: &[&Entry], land: &str, cave: Option<&str>) -> Option<([f32; 5], f32)> {
    const STEPS: [f32; 5] = [0.05, 0.25, 0.5, 0.75, 0.95];
    let mut best: Option<([f32; 5], (f32, f32))> = None;
    for l in table.iter().filter(|e| e.biome == land && e.surface()) {
        let boxes: Vec<[[f32; 2]; 5]> = match cave {
            None => vec![l.ranges],
            Some(c) => table
                .iter()
                .filter(|e| e.biome == c)
                .filter_map(|c| {
                    let mut both = [[0.0f32; 2]; 5];
                    for k in 0..5 {
                        let lo = l.ranges[k][0].max(c.ranges[k][0]);
                        let hi = l.ranges[k][1].min(c.ranges[k][1]);
                        if lo > hi {
                            return None;
                        }
                        both[k] = [lo, hi];
                    }
                    Some(both)
                })
                .collect(),
        };
        for b in boxes {
            for i in 0..STEPS.len().pow(5) {
                let mut point = [0.0f32; 5];
                let mut rest = i;
                for (k, p) in point.iter_mut().enumerate() {
                    let f = STEPS[rest % STEPS.len()];
                    rest /= STEPS.len();
                    *p = b[k][0] + f * (b[k][1] - b[k][0]);
                }
                let clear = cave_clearance(caves, &point, cave).min(0.25);
                let margin = (0..5)
                    .map(|k| (point[k] - b[k][0]).min(b[k][1] - point[k]))
                    .fold(f32::INFINITY, f32::min);
                let second = margin + if cave.is_some() { 0.25 * point[3] } else { 0.0 };
                let score = (clear, second);
                if best.is_none_or(|(_, s)| score.0 > s.0 + 1e-6 || (score.0 >= s.0 - 1e-6 && score.1 > s.1)) {
                    best = Some((point, score));
                }
            }
        }
    }
    best.map(|(p, (clear, second))| (p, clear * 100.0 + second))
}

/// `ringworld:belt` and `ringworld:belt_weight`.
pub struct BeltType {
    weight: bool,
}

impl BeltType {
    pub const VALUE: Self = Self { weight: false };
    pub const WEIGHT: Self = Self { weight: true };
}

impl DensityFunctionType for BeltType {
    fn decode(&self, json: &str) -> Result<Arc<dyn DensityFunction>, String> {
        let (belt, axis) = Belt::decode(json)?;
        // Values are (1 - w)·point, so between 0 and the points.
        let (lo, hi) = belt.segments.iter().fold((0.0f32, 0.0f32), |(lo, hi), s| {
            (lo.min(s.point[axis]), hi.max(s.point[axis]))
        });
        let hi = if belt.band.is_some() && OUTSIDE_AXES[axis] { hi.max(OUTSIDE_VALUE) } else { hi };
        Ok(Arc::new(BeltNode { belt, axis, weight: self.weight, range: [lo, hi] }))
    }
}

struct BeltNode {
    belt: Belt,
    axis: usize,
    weight: bool,
    range: [f32; 2],
}

impl BeltNode {
    fn value(&self, x: i32, z: i32) -> f32 {
        let (v, w) = self.belt.at_xz(self.axis, x, z);
        if self.weight { w } else { v }
    }
}

impl DensityFunction for BeltNode {
    fn range(&self) -> [f32; 2] {
        if self.weight { [0.0, NOISE] } else { self.range }
    }

    fn sample(&self, [x, _, z]: [i32; 3], _: i64) -> f32 {
        self.value(x, z)
    }

    fn fill(&self, origin: [i32; 3], step: [i32; 3], count: [usize; 3], _: i64, out: &mut [f32]) {
        // y fastest, then x, then z; the value never depends on y.
        let column = count[1];
        let mut index = 0;
        for k in 0..count[2] {
            let z = origin[2].wrapping_add((k as i32).wrapping_mul(step[2]));
            for i in 0..count[0] {
                let x = origin[0].wrapping_add((i as i32).wrapping_mul(step[0]));
                let v = self.value(x, z);
                out[index..index + column].fill(v);
                index += column;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small stand-in for the vanilla table: a few biomes in distinct boxes.
    fn table() -> Vec<Entry> {
        let e = |biome: &str, t: [f32; 2], h: [f32; 2], c: [f32; 2], depth: [f32; 2]| Entry {
            biome: biome.into(),
            ranges: [t, h, c, [-1.0, 1.0], [-1.0, 1.0]],
            depth,
            offset: 0.0,
        };
        vec![
            e("minecraft:frozen_ocean", [-1.0, -0.45], [-1.0, 1.0], [-1.0, -0.2], [0.0, 0.0]),
            e("minecraft:snowy_taiga", [-1.0, -0.45], [-1.0, 1.0], [-0.2, 1.0], [0.0, 0.0]),
            e("minecraft:ocean", [-0.45, 0.55], [-1.0, 1.0], [-1.0, -0.2], [0.0, 0.0]),
            e("minecraft:plains", [-0.45, 0.2], [-1.0, 0.3], [-0.2, 1.0], [0.0, 0.0]),
            e("minecraft:forest", [-0.45, 0.2], [0.3, 0.7], [-0.2, 1.0], [0.0, 0.0]),
            e("minecraft:jungle", [0.2, 0.55], [0.3, 1.0], [-0.2, 1.0], [0.0, 0.0]),
            e("minecraft:savanna", [0.2, 0.55], [-1.0, 0.3], [-0.2, 1.0], [0.0, 0.0]),
            e("minecraft:desert", [0.55, 1.0], [-1.0, 1.0], [-0.2, 1.0], [0.0, 0.0]),
            e("minecraft:warm_ocean", [0.55, 1.0], [-1.0, 1.0], [-1.0, -0.2], [0.0, 0.0]),
            e("minecraft:lush_caves", [-1.0, 1.0], [0.7, 1.0], [-1.0, 1.0], [0.2, 0.9]),
            e("minecraft:dripstone_caves", [-1.0, 1.0], [-1.0, 1.0], [0.8, 1.0], [0.2, 0.9]),
        ]
    }

    #[test]
    fn every_always_biome_gets_its_core_and_caves_ride_on_their_land() {
        let table = table();
        for size in [8192, 16384, 32768] {
            for seed in [0i64, 1, 97, -5, 123_456_789] {
                let belt = Belt::plan(&table, &RingOptions::default(), size, seed);
                assert_eq!(belt.segments.len(), 9, "surface biomes");
                assert!(belt.unplaced.is_empty(), "{:?}", belt.unplaced);
                let audit = belt.audit(&table);
                assert!(audit.iter().all(|(_, ok)| *ok), "{size} {seed}: {audit:?}");
                assert!(audit.iter().any(|(b, _)| b == "minecraft:lush_caves"));
                // Segments tile the ring.
                let total: i32 = belt.segments.iter().map(|s| s.len).sum();
                assert_eq!(total, size);
                for s in &belt.segments {
                    let (v, w) = belt.at(0, s.centre());
                    assert_eq!(w, s.spread[0]);
                    assert!((v - (1.0 - w) * s.point[0]).abs() < 1e-6);
                    assert_eq!(belt.core_at(s.centre()).map(|c| &c.biome), Some(&s.biome));
                }
            }
        }
    }

    /// The game's own table, when `RINGWORLD_BIOME_PARAMETERS` points at it (it is Mojang's data,
    /// so it isn't in this repository): every ✓ biome checks out for many seeds and the three sizes.
    #[test]
    fn the_games_table_checks_out() {
        let Ok(path) = std::env::var("RINGWORLD_BIOME_PARAMETERS") else { return };
        let table = parse_table(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut dry = RingOptions::default();
        for b in ["minecraft:desert", "minecraft:badlands", "minecraft:eroded_badlands"] {
            dry.set_biome(b, Tri::Never);
        }
        for opts in [RingOptions::default(), dry] {
            let used = filtered(&table, &opts).unwrap_or_else(|| table.clone());
            for size in [8192, 16384, 32768] {
                for seed in 0..5i64 {
                    let belt = Belt::plan(&used, &opts, size, seed * 7919 - 3);
                    let audit = belt.audit(&used);
                    let bad: Vec<_> = audit.iter().filter(|(_, ok)| !ok).collect();
                    assert!(bad.is_empty(), "{size} {seed}: {bad:?}");
                }
            }
        }
    }

    #[test]
    fn borders_wander_but_cores_stay_and_laps_repeat() {
        let belt = Belt::plan(&table(), &RingOptions::default(), 16384, 7);
        let mut moved = 0;
        for s in &belt.segments {
            for z in [-90, 0, 90] {
                // Nothing moves in a core.
                assert_eq!(belt.warp(s.centre(), z), s.centre());
                let border = s.start + s.len;
                let w = belt.warp(border, z);
                assert_eq!(belt.warp(border + 16384, z), w + 16384);
                assert!((w - border).abs() <= WARP as i32);
                moved += ((w - border).abs() > 10) as i32;
                // Along the ring the push changes gently (a border may fold now and then, no more).
                for x in border - 60..border + 60 {
                    assert!((belt.warp(x + 1, z) - belt.warp(x, z) - 1).abs() <= 3, "{x} {z}");
                }
            }
        }
        assert!(moved > belt.segments.len() as i32, "borders barely move: {moved}");
    }

    #[test]
    fn never_biomes_leave_the_table_and_the_belt() {
        let table = table();
        let mut opts = RingOptions::default();
        opts.set_biome("minecraft:desert", Tri::Never);
        opts.set_biome("minecraft:forest", Tri::Chance);
        let kept = filtered(&table, &opts).unwrap();
        assert!(kept.iter().all(|e| e.biome != "minecraft:desert"));
        let belt = Belt::plan(&kept, &opts, 16384, 7);
        assert!(belt.segment_of("minecraft:desert").is_none());
        assert!(belt.segment_of("minecraft:forest").is_none());
        // Everywhere round the ring, with any noise, the desert never comes back.
        for x in (0..16384).step_by(37) {
            for noise in [-1.0f32, -0.3, 0.0, 0.4, 1.0] {
                let point: [f32; 5] = std::array::from_fn(|k| {
                    let (v, w) = belt.at(k, x);
                    v + w * noise
                });
                assert_ne!(nearest(&kept, &point, 0.0), Some("minecraft:desert"));
            }
        }
        assert!(filtered(&table, &RingOptions::default()).is_none());
    }

    #[test]
    fn spawn_goes_to_the_chosen_biome_or_to_land() {
        let belt = Belt::plan(&table(), &RingOptions::default(), 16384, 5);
        let jungle = belt.segment_of("minecraft:jungle").unwrap().centre().rem_euclid(16384);
        assert_eq!(belt.spawn_x(Some("minecraft:jungle"), 1), Some(jungle));
        for seed in 0..50 {
            let x = belt.spawn_x(None, seed).unwrap();
            let core = belt.core_at(x).unwrap();
            assert!(is_land(&core.biome), "{seed}: {}", core.biome);
        }
    }

    #[test]
    fn the_belt_is_continuous_and_wraps_at_the_seam() {
        let belt = Belt::plan(&table(), &RingOptions::default(), 8192, 3);
        for axis in 0..5 {
            let mut last = belt.at(axis, -1).0;
            for x in 0..=8192 {
                let (v, w) = belt.at(axis, x);
                assert!((v - last).abs() < 0.05, "axis {axis} jumps at {x}: {last} -> {v}");
                assert!((0.0..=NOISE).contains(&w));
                last = v;
            }
            assert_eq!(belt.at(axis, 5), belt.at(axis, 5 + 8192));
        }
    }

    #[test]
    fn outside_the_band_is_void_and_inside_never_is() {
        let mut table = table();
        let mut belt = Belt::plan(&table, &RingOptions::default(), 8192, 3);
        belt.band = Some([-128, 127]);
        // Vanilla's surface biomes come again at depth 1.0 under themselves.
        let copies: Vec<Entry> = table.iter().filter(|e| e.surface()).map(|e| Entry { depth: [1.0, 1.0], ..e.clone() }).collect();
        table.extend(copies);
        table.extend(outside_entries());
        for x in (0..8192).step_by(53) {
            let outside: [f32; 5] = std::array::from_fn(|k| belt.at_xz(k, x, 200).0);
            for depth in [-2.0f32, -1.5, 0.0, 0.4, 1.0, 2.5] {
                assert_eq!(nearest(&table, &outside, depth), Some(OUTSIDE), "outside at depth {depth}");
            }
            for z in [-128, 0, 127] {
                for noise in [-1.0f32, 0.0, 1.0] {
                    for depth in [-2.0f32, -1.0, 0.0, 0.5, 1.05, 1.5, 2.5] {
                        let p: [f32; 5] = std::array::from_fn(|k| {
                            let (v, w) = belt.at_xz(k, x, z);
                            v + w * noise
                        });
                        assert_ne!(nearest(&table, &p, depth), Some(OUTSIDE), "{x} {z} {noise}");
                    }
                }
            }
        }
        let (back, _) = Belt::decode(&belt.node_json(VALUE, 0).to_string()).unwrap();
        assert_eq!(back.band, Some([-128, 127]));
    }

    #[test]
    fn node_json_round_trips() {
        let belt = Belt::plan(&table(), &RingOptions::default(), 16384, 11);
        let (back, axis) = Belt::decode(&belt.node_json(VALUE, 2).to_string()).unwrap();
        assert_eq!(axis, 2);
        for x in (0..16384).step_by(101) {
            let (a, b) = (belt.at(2, x), back.at(2, x));
            assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6);
        }
        let wrapped = belt.wrap(3, serde_json::json!({"type": "minecraft:cache", "input": "x"}));
        assert_eq!(wrapped["type"], "minecraft:cache");
        assert_eq!(wrapped["input"]["left"]["left"]["type"], "minecraft:clamp");
        assert_eq!(wrapped["input"]["left"]["left"]["input"], "x");
    }

    #[test]
    fn the_report_format_parses() {
        let text = r#"{"biomes":[{"biome":"minecraft:plains","parameters":{"continentalness":[-0.11,0.03],"depth":0.0,"erosion":[-1.0,1.0],"humidity":[-1.0,-0.35],"offset":0.0,"temperature":[-0.45,-0.15],"weirdness":[-1.0,-0.93]}}]}"#;
        let t = parse_table(text).unwrap();
        assert_eq!(t[0].biome, "minecraft:plains");
        assert_eq!(t[0].ranges[2], [-0.11, 0.03]);
        assert_eq!(t[0].depth, [0.0, 0.0]);
        let mut with_void = t.clone();
        with_void.extend(outside_entries());
        assert_eq!(parse_table(&biome_source_json(&t).to_string()).unwrap(), with_void);
    }
}

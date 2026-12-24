//! The structure planner (TODO §4.3): every ✓ structure gets at least one start on the ring, in the
//! core of a biome segment it can stand in, on the band's centre line and clear of the seam; ✗
//! structures are taken out of the game's structure sets.
//!
//! A ring 256 blocks wide holds one row of 16 chunks, so vanilla's spread placements (a candidate per
//! square of 32–34 chunks) put most candidates outside the band. The planner adds one structure set
//! per ✓ structure (`ringworld:planned/<path>`) with a `random_spread` placement whose spacing is the
//! ring's circumference in chunks: one candidate per lap. Where that candidate falls follows from
//! the world seed and the set's salt by the game's own formula (java.util.Random seeded with
//! `regionX·341873128712 + regionZ·132897987541 + seed + salt`), so the planner searches for a salt
//! that lands it on the chosen chunk. Vanilla's own sets still run on top: the planner guarantees a
//! minimum, nothing more.

use crate::belt::{Belt, Segment};
use crate::create::options::{RingOptions, Tri};
use mod_api::serde_json;
use std::collections::{BTreeMap, BTreeSet};

/// java.util.Random, from its published specification.
pub(crate) struct JavaRandom(i64);

impl JavaRandom {
    const MULTIPLIER: i64 = 0x5_DEEC_E66D;
    const MASK: i64 = (1 << 48) - 1;

    pub(crate) fn new(seed: i64) -> Self {
        Self((seed ^ Self::MULTIPLIER) & Self::MASK)
    }

    pub(crate) fn next(&mut self, bits: u32) -> i32 {
        self.0 = (self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB)) & Self::MASK;
        (self.0 >> (48 - bits)) as i32
    }

    pub(crate) fn next_int(&mut self, bound: i32) -> i32 {
        if bound & -bound == bound {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let val = bits % bound;
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }
}

/// The candidate chunk of a `random_spread` set (separation 0, linear spread) in region (`gx`, `gz`).
pub fn candidate(seed: i64, salt: i32, spacing: i32, gx: i32, gz: i32) -> [i32; 2] {
    let mut r = JavaRandom::new(
        (gx as i64)
            .wrapping_mul(341_873_128_712)
            .wrapping_add((gz as i64).wrapping_mul(132_897_987_541))
            .wrapping_add(seed)
            .wrapping_add(salt as i64),
    );
    let sx = r.next_int(spacing);
    let sz = r.next_int(spacing);
    [gx * spacing + sx, gz * spacing + sz]
}

/// The band's centre rows: chunk Z 0 (region row 0) and -1 (row -1).
const ROWS: [i32; 2] = [0, -1];
/// A candidate of the other row closer than this many chunks to the band's centre would add a
/// second, unplanned start.
const OTHER_ROW_CLEAR: i32 = 12;
/// Chunks kept free on each side of the seam.
const SEAM: i32 = 2;
const SALT_TRIES: u32 = 60_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub structure: String,
    /// The biome segment it stands in.
    pub biome: String,
    pub chunk: [i32; 2],
    pub salt: i32,
    pub spacing: i32,
}

impl Planned {
    pub fn set_id(&self) -> String {
        format!("{}:planned/{}", crate::MOD_ID, self.structure.rsplit(':').next().unwrap_or(&self.structure))
    }

    pub fn set_json(&self) -> serde_json::Value {
        serde_json::json!({
            "placement": {
                "type": "minecraft:random_spread",
                "salt": self.salt,
                "spacing": self.spacing,
                "separation": 0,
            },
            "structures": [{ "structure": self.structure, "weight": 1 }],
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub planned: Vec<Planned>,
    /// ✓ structures with no segment to stand in (none of their biomes is on the ring).
    pub homeless: Vec<String>,
}

/// Which layer a structure takes up: starts of one layer keep apart, layers may overlap.
fn layer(id: &str) -> u8 {
    match id {
        // Shallow: kept clear of what stands above them. Saved worlds count on it: a plan is made anew
        // each time a world opens and must come out the same.
        "minecraft:trail_ruins" | "minecraft:buried_treasure" => 0,
        _ => u8::from(crate::create::catalog::buried(id)),
    }
}

/// How far apart two starts of one layer stay, in chunks.
fn clearance(id: &str) -> i32 {
    let path = id.rsplit(':').next().unwrap_or(id);
    if path.starts_with("village_") || path == "mansion" || path == "monument" || path == "ancient_city" {
        6
    } else {
        3
    }
}

/// How far the first piece of a structure started in a chunk can reach along Z, from the chunk's first
/// row: a start whose first piece touches a wall is dropped whole (`generator::clear_of_rims`).
fn reach(id: &str) -> [i32; 2] {
    match id.rsplit(':').next().unwrap_or(id) {
        // One building, 58 blocks each way, set 29 back.
        "monument" => [-29, 28],
        // Always ahead of the chunk's corner, whichever way they face.
        "desert_pyramid" => [0, 20],
        "jungle_pyramid" => [0, 14],
        // Turned any way round its corner or centre.
        _ => [-24, 39],
    }
}

/// Which of the centre rows leave a structure clear of the walls, `inside` being the first and last Z of
/// the land between them. A ring too narrow for it on either gets both.
fn clear_rows(id: &str, inside: [i32; 2]) -> [bool; 2] {
    let [back, ahead] = reach(id);
    let clear = ROWS.map(|row| row * 16 + back >= inside[0] && row * 16 + ahead <= inside[1]);
    if clear == [false; 2] { [true; 2] } else { clear }
}

/// The chunks of a segment's core, nearest its centre first, clear of the seam.
fn core_chunks(belt: &Belt, s: &Segment) -> Vec<i32> {
    let chunks = belt.circumference / 16;
    let half = s.core_half() - 8;
    let centre = s.centre().rem_euclid(belt.circumference);
    let mut out: Vec<i32> = (-(half / 16)..=half / 16).map(|k| (centre / 16 + k).rem_euclid(chunks)).collect();
    out.retain(|c| *c >= SEAM && *c < chunks - SEAM);
    out.sort_by_key(|c| ((c * 16 + 8) - centre).abs());
    out.dedup();
    out
}

/// Whether a segment can hold a structure that stands in `biomes` (its land, or the cave under it).
fn fits(s: &Segment, biomes: &BTreeSet<String>) -> bool {
    biomes.contains(&s.biome) || s.cave.as_ref().is_some_and(|c| biomes.contains(c))
}

/// Tells which structures the game would start in each chunk (`start_check_native.rs`).
pub type Asker<'a> = dyn FnMut(&[[i32; 2]]) -> Vec<BTreeSet<String>> + 'a;

/// The most chunks asked about for one structure: its start is given up after them.
const ASKED: usize = 160;
/// Chunks asked about together, once the first choice fails: they are looked at side by side.
const TOGETHER: usize = 8;

/// The chunk rows (Z) that keep a structure clear of the walls, the middle ones first; both middle ones on
/// a ring too narrow for any.
fn rows(id: &str, inside: [i32; 2]) -> Vec<i32> {
    let [back, ahead] = reach(id);
    let mut out: Vec<i32> = (inside[0].div_euclid(16)..=inside[1].div_euclid(16))
        .filter(|row| row * 16 + back >= inside[0] && row * 16 + ahead <= inside[1])
        .collect();
    out.sort_by_key(|row| off_middle(*row));
    if out.is_empty() { ROWS.to_vec() } else { out }
}

/// Rows between `row` and the band's middle.
fn off_middle(row: i32) -> i32 {
    if row >= 0 { row } else { -1 - row }
}

/// Every chunk of a segment on `rows`, nearest its middle first (its core, then the rest), clear of the
/// seam. A step toward a wall counts as two along the ring: large structures want the room.
fn spots(belt: &Belt, s: &Segment, rows: &[i32]) -> Vec<[i32; 2]> {
    let chunks = belt.circumference / 16;
    let centre = s.centre().rem_euclid(belt.circumference) / 16;
    let half = s.len / 32;
    let mut out: Vec<(i32, [i32; 2])> = Vec::new();
    for k in -half..=half {
        let x = (centre + k).rem_euclid(chunks);
        if (SEAM..chunks - SEAM).contains(&x) {
            out.extend(rows.iter().map(|z| (k.abs() + 2 * off_middle(*z), [x, *z])));
        }
    }
    out.sort();
    out.into_iter().map(|(_, c)| c).collect()
}

/// A salt whose one candidate per lap in the band is `chunk`. On a ring 65536 round one salt in 17 million is.
fn salt_for(seed: i64, id: &str, spacing: i32, chunk: [i32; 2], inside: [i32; 2]) -> Option<i32> {
    let start = id.bytes().fold(0x2545_F491u32, |h, b| h.rotate_left(5) ^ b as u32);
    let row = if chunk[1] >= 0 { 0 } else { -1 };
    // The other region row's candidate, out of the band.
    let out = (inside[1].max(-inside[0]) / 16 + 2).max(OTHER_ROW_CLEAR);
    // `candidate`'s first draw alone rules out nearly every salt.
    let base = (row as i64).wrapping_mul(132_897_987_541).wrapping_add(seed);
    (0..u32::MAX / 4).map(|k| start.wrapping_add(k) as i32).find(|salt| {
        JavaRandom::new(base.wrapping_add(*salt as i64)).next_int(spacing) == chunk[0]
            && candidate(seed, *salt, spacing, 0, row) == chunk
            && candidate(seed, *salt, spacing, 0, -1 - row)[1].abs() >= out
    })
}

/// Gives each planned start its salt, several at a time.
fn find_salts(seed: i64, planned: &mut [Planned], inside: [i32; 2]) {
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8));
    let next = std::sync::Mutex::new(planned.iter_mut());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let Some(p) = next.lock().unwrap().next() else { return };
                    p.salt = salt_for(seed, &p.structure, p.spacing, p.chunk, inside).unwrap_or_default();
                }
            });
        }
    });
}

/// Plans a start for every ✓ structure, `inside` being the first and last Z between the walls. With an
/// `asker` each stands where the game really starts it, and one it starts nowhere is homeless; without
/// one (worlds from before 25 December 2026, which have no saved plan) the biome alone decides.
pub fn plan(
    belt: &Belt,
    structure_biomes: &BTreeMap<String, BTreeSet<String>>,
    opts: &RingOptions,
    inside: [i32; 2],
    seed: i64,
    mut asker: Option<&mut Asker<'_>>,
) -> Plan {
    let chunks = belt.circumference / 16;
    let mut plan = Plan::default();
    if chunks <= 2 * SEAM || belt.segments.is_empty() {
        return plan;
    }
    // The pickiest structures first, so the broad ones fill in around them.
    let mut wanted: Vec<(&String, &BTreeSet<String>, usize)> = structure_biomes
        .iter()
        .filter(|(id, _)| opts.structure(id) == Tri::Always)
        .map(|(id, b)| (id, b, belt.segments.iter().filter(|s| fits(s, b)).count()))
        .collect();
    wanted.sort_by_key(|(id, _, n)| (*n, *id));
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    let mut taken: Vec<(u8, i32, i32)> = Vec::new(); // (layer, chunk x, clearance)
    for (id, biomes, n) in wanted {
        if n == 0 {
            plan.homeless.push(id.clone());
            continue;
        }
        let mut segments: Vec<&Segment> = belt.segments.iter().filter(|s| fits(s, biomes)).collect();
        segments.sort_by_key(|s| (used.get(&s.biome).copied().unwrap_or(0), -s.len));
        let lay = layer(id);
        let clear = clearance(id);
        let free = |x: i32, taken: &[(u8, i32, i32)]| {
            taken.iter().all(|(l, tx, c)| {
                let d = (x - tx).rem_euclid(chunks).min((tx - x).rem_euclid(chunks));
                *l != lay || d >= clear.max(*c)
            })
        };
        if let Some(ask) = asker.as_deref_mut() {
            let rows = rows(id, inside);
            let all: Vec<(&Segment, [i32; 2])> =
                segments.iter().flat_map(|s| spots(belt, s, &rows).into_iter().map(move |c| (*s, c))).collect();
            // Clear of the others first; close to them rather than nowhere.
            let (apart, close): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, c)| free(c[0], &taken));
            let tried: Vec<(&Segment, [i32; 2])> =
                apart.into_iter().take(ASKED).chain(close.into_iter().take(ASKED / 4)).collect();
            let (first, rest) = tried.split_at(1.min(tried.len()));
            let found = std::iter::once(first).chain(rest.chunks(TOGETHER)).find_map(|some| {
                let chunks_of: Vec<[i32; 2]> = some.iter().map(|(_, c)| *c).collect();
                let starts = ask(&chunks_of);
                some.iter().zip(starts).find(|(_, there)| there.contains(id)).map(|(spot, _)| *spot)
            });
            let Some((segment, chunk)) = found else {
                plan.homeless.push(id.clone());
                continue;
            };
            *used.entry(segment.biome.clone()).or_default() += 1;
            taken.push((lay, chunk[0], clear));
            let (structure, biome) = (id.clone(), segment.biome.clone());
            plan.planned.push(Planned { structure, biome, chunk, salt: 0, spacing: chunks });
            continue;
        }
        let spot = segments
            .iter()
            .find_map(|s| core_chunks(belt, s).into_iter().find(|x| free(*x, &taken)).map(|x| (s, x)))
            .or_else(|| segments.first().and_then(|s| core_chunks(belt, s).first().map(|x| (s, *x))));
        let Some((segment, x)) = spot else {
            plan.homeless.push(id.clone());
            continue;
        };
        let Some((salt, chunk)) = find_salt(seed, id, chunks, x, clear_rows(id, inside)) else {
            plan.homeless.push(id.clone());
            continue;
        };
        *used.entry(segment.biome.clone()).or_default() += 1;
        taken.push((lay, chunk[0], clear));
        plan.planned.push(Planned {
            structure: id.clone(),
            biome: segment.biome.clone(),
            chunk,
            salt,
            spacing: chunks,
        });
    }
    if asker.is_some() {
        find_salts(seed, &mut plan.planned, inside);
    }
    plan
}

/// A salt whose one candidate per lap is chunk `x` (±1) on one of the centre rows in `on`, with the
/// other row's candidate well outside the band. Returns the salt and the chunk it gives.
fn find_salt(seed: i64, id: &str, spacing: i32, x: i32, on: [bool; 2]) -> Option<(i32, [i32; 2])> {
    let start = id.bytes().fold(0x2545_F491u32, |h, b| h.rotate_left(5) ^ b as u32);
    for k in 0..SALT_TRIES {
        let salt = start.wrapping_add(k) as i32;
        let rows = ROWS.map(|row| candidate(seed, salt, spacing, 0, row));
        for (i, c) in rows.iter().enumerate() {
            let other = rows[1 - i];
            if on[i]
                && (c[0] - x).abs() <= 1
                && c[1] == ROWS[i]
                && (other[1] - ROWS[1 - i]).abs() >= OTHER_ROW_CLEAR
                && other[1].abs() >= OTHER_ROW_CLEAR
                && c[0] >= SEAM
                && c[0] < spacing - SEAM
            {
                return Some((salt, *c));
            }
        }
    }
    None
}

/// A set for each ✓ structure that may start in every chunk, for the generator an [`Asker`] asks.
pub fn everywhere_sets(ids: impl Iterator<Item = String>) -> Vec<(String, String, String)> {
    ids.enumerate()
        .map(|(k, id)| {
            let set = serde_json::json!({
                "placement": { "type": "minecraft:random_spread", "salt": k, "spacing": 1, "separation": 0 },
                "structures": [{ "structure": id, "weight": 1 }],
            });
            ("structure_sets".to_owned(), format!("{}:everywhere/{k}", crate::MOD_ID), set.to_string())
        })
        .collect()
}

/// Where a ring world keeps its plan, beside its options.
pub const PLAN_FILE: &str = "plan.json";

impl Plan {
    pub fn encode(&self) -> String {
        let planned: Vec<serde_json::Value> = self
            .planned
            .iter()
            .map(|p| {
                serde_json::json!({
                    "structure": p.structure, "biome": p.biome, "chunk": p.chunk, "salt": p.salt, "spacing": p.spacing,
                })
            })
            .collect();
        format!("{:#}", serde_json::json!({ "planned": planned, "homeless": self.homeless }))
    }

    /// A saved plan, without the structures this game doesn't have (`known`).
    pub fn decode(text: &str, known: impl Fn(&str) -> bool) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let int = |v: &serde_json::Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
        let mut plan = Self::default();
        for p in v["planned"].as_array()? {
            let structure = p["structure"].as_str()?.to_owned();
            let spacing = int(&p["spacing"]).filter(|s| *s > 0)?;
            let (chunk, salt) = ([int(&p["chunk"][0])?, int(&p["chunk"][1])?], int(&p["salt"])?);
            let biome = p["biome"].as_str()?.to_owned();
            if known(&structure) {
                plan.planned.push(Planned { structure, biome, chunk, salt, spacing });
            }
        }
        plan.homeless = v["homeless"].as_array()?.iter().filter_map(|h| h.as_str()).map(str::to_owned).collect();
        Some(plan)
    }
}

/// A structure set without its ✗ structures: None when it has none. A set left empty keeps its
/// structures but never places them (frequency 0).
pub fn filter_set(json: &str, opts: &RingOptions) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(json).ok()?;
    let list = v["structures"].as_array()?.clone();
    let kept: Vec<serde_json::Value> = list
        .iter()
        .filter(|e| e["structure"].as_str().is_none_or(|id| opts.structure(id) != Tri::Never))
        .cloned()
        .collect();
    if kept.len() == list.len() {
        return None;
    }
    if kept.is_empty() {
        v["placement"]["frequency"] = serde_json::json!(0.0);
    } else {
        v["structures"] = serde_json::Value::Array(kept);
    }
    Some(v.to_string())
}

/// The plan of the world last opened, for `/ringworld structures`.
static CURRENT: std::sync::RwLock<Option<Plan>> = std::sync::RwLock::new(None);

pub fn set_current(plan: Option<Plan>) {
    *CURRENT.write().unwrap() = plan;
}

pub fn current() -> Option<Plan> {
    CURRENT.read().unwrap().clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::belt::Entry;

    #[test]
    fn java_random_matches_known_values() {
        // new Random(0).nextInt() == -1155484576, then -723955400; nextInt(16) takes the top bits.
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next(32), -1_155_484_576);
        assert_eq!(r.next(32), -723_955_400);
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next_int(16), 11);
    }

    fn table() -> Vec<Entry> {
        let e = |biome: &str, t: f32, c: f32| Entry {
            biome: biome.into(),
            ranges: [[t - 0.1, t + 0.1], [-1.0, 1.0], [c - 0.1, c + 0.1], [-1.0, 1.0], [-1.0, 1.0]],
            depth: [0.0, 0.0],
            offset: 0.0,
        };
        vec![
            e("minecraft:plains", 0.0, 0.5),
            e("minecraft:desert", 0.8, 0.5),
            e("minecraft:ocean", 0.0, -0.5),
            e("minecraft:snowy_taiga", -0.8, 0.5),
        ]
    }

    fn belt() -> (Belt, BTreeMap<String, BTreeSet<String>>) {
        let set = |b: &[&str]| b.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        let mut sb = BTreeMap::new();
        sb.insert("minecraft:village_plains".into(), set(&["minecraft:plains"]));
        sb.insert("minecraft:village_desert".into(), set(&["minecraft:desert"]));
        sb.insert("minecraft:desert_pyramid".into(), set(&["minecraft:desert"]));
        sb.insert("minecraft:igloo".into(), set(&["minecraft:snowy_taiga"]));
        sb.insert("minecraft:shipwreck".into(), set(&["minecraft:ocean"]));
        sb.insert("minecraft:mineshaft".into(), set(&["minecraft:plains", "minecraft:desert", "minecraft:snowy_taiga"]));
        sb.insert("minecraft:pillager_outpost".into(), set(&["minecraft:plains", "minecraft:desert"]));
        sb.insert("minecraft:jungle_pyramid".into(), set(&["minecraft:jungle"]));
        (Belt::plan(&table(), &RingOptions::default(), 8192, 4), sb)
    }

    #[test]
    fn every_always_structure_lands_on_its_chunk_in_a_fitting_core() {
        let (belt, sb) = belt();
        for seed in [0i64, 97, -31, 1 << 40] {
            let plan = plan(&belt, &sb, &RingOptions::default(), [-106, 105], seed, None);
            // Villages other than plains default to never; the jungle pyramid has no jungle.
            let ids: BTreeSet<&str> = plan.planned.iter().map(|p| p.structure.as_str()).collect();
            assert!(ids.contains("minecraft:village_plains"));
            assert!(!ids.contains("minecraft:village_desert"));
            assert_eq!(plan.homeless, vec!["minecraft:jungle_pyramid".to_owned()]);
            assert_eq!(plan.planned.len(), 6);
            for p in &plan.planned {
                // The game's formula really puts the set's one candidate there…
                let row = if p.chunk[1] == 0 { 0 } else { -1 };
                assert_eq!(candidate(seed, p.salt, p.spacing, 0, row), p.chunk, "{p:?}");
                // …on the centre line, clear of the seam, inside a core of a biome it fits.
                assert!(ROWS.contains(&p.chunk[1]));
                assert!(p.chunk[0] >= SEAM && p.chunk[0] < p.spacing - SEAM);
                let core = belt.core_at(p.chunk[0] * 16 + 8).expect("in a core");
                assert!(fits(core, &sb[&p.structure]), "{p:?} in {}", core.biome);
                // The other row's candidate stays out of the band.
                let other = candidate(seed, p.salt, p.spacing, 0, -1 - row);
                assert!(other[1].abs() >= OTHER_ROW_CLEAR);
            }
            // Surface starts keep apart.
            let surface: Vec<&Planned> = plan.planned.iter().filter(|p| layer(&p.structure) == 0).collect();
            for (i, a) in surface.iter().enumerate() {
                for b in &surface[i + 1..] {
                    assert!((a.chunk[0] - b.chunk[0]).abs() >= 3, "{a:?} {b:?}");
                }
            }
        }
    }

    /// The three ring sizes: circumference, width.
    const SIZES: [(i32, i32); 3] = [(8192, 128), (16384, 256), (32768, 512)];

    /// Every planned start of `plan` is on its chunk, between the walls and clear of them.
    fn check_clear(plan: &Plan, ring: &crate::ring::Ring, seed: i64) {
        for p in &plan.planned {
            let row = if p.chunk[1] == 0 { 0 } else { -1 };
            assert_eq!(candidate(seed, p.salt, p.spacing, 0, row), p.chunk, "{p:?}");
            assert!((0..ring.circumference).contains(&(p.chunk[0] * 16)), "{p:?}");
            let [back, ahead] = reach(&p.structure);
            let z = p.chunk[1] * 16;
            assert!(ring.in_band(z) && ring.in_band(z + 15), "{p:?}");
            assert!(
                crate::generator::clear_of_rims(ring.interior(), z + back, z + ahead),
                "{p:?} reaches a wall of {} x {}, seed {seed}",
                ring.circumference,
                ring.width
            );
        }
    }

    #[test]
    fn planned_structures_stay_off_the_walls_at_every_size() {
        let (_, mut sb) = belt();
        sb.insert("minecraft:monument".into(), BTreeSet::from(["minecraft:ocean".to_owned()]));
        let table = table();
        for (circumference, width) in SIZES {
            let ring = crate::ring::Ring::new(circumference, width, 213, 0).unwrap();
            for seed in 0..if circumference > 16384 { 6 } else { 20i64 } {
                let seed = seed * 7919 - 3;
                let opts = RingOptions::default();
                let belt = Belt::plan(&table, &opts, circumference, seed);
                let plan = plan(&belt, &sb, &opts, ring.interior(), seed, None);
                assert_eq!(plan.planned.len(), 7, "{:?}", plan.homeless);
                check_clear(&plan, &ring, seed);
            }
        }
    }

    /// The same with the game's own biomes and structures, when `RINGWORLD_BIOME_PARAMETERS` points at
    /// its `biome-parameters/overworld.json` (Mojang's data, so not in this repository).
    #[test]
    fn the_games_structures_stay_off_the_walls_at_every_size() {
        let Ok(path) = std::env::var("RINGWORLD_BIOME_PARAMETERS") else { return };
        let path = std::path::Path::new(&path);
        let table = crate::belt::parse_table(&std::fs::read_to_string(path).unwrap()).unwrap();
        let sb = crate::create::catalog::read_structures(path.parent().unwrap().parent().unwrap());
        assert!(sb.len() > 30, "{} structures", sb.len());
        let opts = RingOptions::default();
        let used = crate::belt::filtered(&table, &opts).unwrap_or(table);
        std::thread::scope(|scope| {
            for (circumference, width) in SIZES {
                let (sb, used, opts) = (&sb, &used, &opts);
                scope.spawn(move || {
                    let ring = crate::ring::Ring::new(circumference, width, 213, 0).unwrap();
                    for seed in 0..if circumference > 16384 { 3 } else { 10i64 } {
                        let seed = seed * 7919 - 3;
                        let belt = Belt::plan(used, opts, circumference, seed);
                        let plan = plan(&belt, sb, opts, ring.interior(), seed, None);
                        assert!(plan.planned.len() > 30, "{circumference} {seed}: {:?}", plan.homeless);
                        check_clear(&plan, &ring, seed);
                    }
                });
            }
        });
    }

    #[test]
    fn a_plan_that_asks_the_game_stands_where_it_says_and_comes_back_from_its_file() {
        let (belt, sb) = belt();
        let (opts, inside, seed) = (RingOptions::default(), [-106, 105], 97i64);
        // A game that starts pyramids and outposts in few chunks, igloos nowhere and the rest anywhere.
        let there = |id: &str, [x, z]: [i32; 2]| match id {
            "minecraft:desert_pyramid" => x % 5 == 0 && z > 1,
            "minecraft:pillager_outpost" => x % 7 == 3 && z < -1,
            "minecraft:igloo" => false,
            _ => true,
        };
        let mut asked = 0;
        let mut ask = |chunks: &[[i32; 2]]| -> Vec<BTreeSet<String>> {
            asked += chunks.len();
            chunks.iter().map(|c| sb.keys().filter(|id| there(id, *c)).cloned().collect()).collect()
        };
        let plan = plan(&belt, &sb, &opts, inside, seed, Some(&mut ask));
        assert_eq!(plan.homeless, ["minecraft:jungle_pyramid", "minecraft:igloo"].map(str::to_owned));
        assert_eq!(plan.planned.len(), 5);
        assert!(asked < 400, "{asked}");
        for p in &plan.planned {
            assert!(there(&p.structure, p.chunk), "{p:?}");
            let row = if p.chunk[1] >= 0 { 0 } else { -1 };
            assert_eq!(candidate(seed, p.salt, p.spacing, 0, row), p.chunk);
            assert!(candidate(seed, p.salt, p.spacing, 0, -1 - row)[1].abs() >= OTHER_ROW_CLEAR);
            let [back, ahead] = reach(&p.structure);
            assert!(p.chunk[1] * 16 + back >= inside[0] && p.chunk[1] * 16 + ahead <= inside[1], "{p:?}");
        }
        let text = plan.encode();
        assert_eq!(Plan::decode(&text, |_| true).unwrap(), plan);
        let without = Plan::decode(&text, |id| id != "minecraft:shipwreck").unwrap();
        assert_eq!(without.planned.len(), 4);
        assert_eq!(Plan::decode("{", |_| true), None);
        // As it was before plans were saved: the same again without a game to ask.
        assert_eq!(super::plan(&belt, &sb, &opts, inside, seed, None), super::plan(&belt, &sb, &opts, inside, seed, None));
    }

    #[test]
    fn a_monument_takes_the_row_that_fits_a_narrow_ring() {
        let inside = |width| crate::ring::Ring::new(8192, width, 213, 0).unwrap().interior();
        assert_eq!(clear_rows("minecraft:monument", inside(128)), [true, false]);
        assert_eq!(clear_rows("minecraft:monument", inside(256)), [true, true]);
        assert_eq!(clear_rows("minecraft:igloo", inside(128)), [true, true]);
    }

    #[test]
    fn never_structures_leave_their_sets() {
        let mut opts = RingOptions::default();
        let villages = r#"{"placement":{"type":"minecraft:random_spread","salt":10387312,"separation":8,"spacing":34},"structures":[{"structure":"minecraft:village_plains","weight":1},{"structure":"minecraft:village_desert","weight":1}]}"#;
        let v: serde_json::Value = serde_json::from_str(&filter_set(villages, &opts).unwrap()).unwrap();
        assert_eq!(v["structures"].as_array().unwrap().len(), 1);
        assert_eq!(v["structures"][0]["structure"], "minecraft:village_plains");
        let igloos = r#"{"placement":{"type":"minecraft:random_spread","salt":1,"separation":8,"spacing":32},"structures":[{"structure":"minecraft:igloo","weight":1}]}"#;
        assert_eq!(filter_set(igloos, &opts), None);
        opts.set_structure("minecraft:igloo", Tri::Never);
        let v: serde_json::Value = serde_json::from_str(&filter_set(igloos, &opts).unwrap()).unwrap();
        assert_eq!(v["placement"]["frequency"], 0.0);
    }
}

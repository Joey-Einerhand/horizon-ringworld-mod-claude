//! The structure index (TODO §4.3): every structure start known on the ring, planned
//! (`planner::Plan`) and random, with its box, for `/ringworld structures` and the Atlas.
//!
//! The mod API lists neither a chunk's starts nor a start's box, so both are asked for indirectly:
//!
//! - **Starts.** Where a structure set may start follows from the world seed and the set's
//!   placement by the game's published formulas (`Placement`). When a chunk loads that is such a
//!   candidate, `LevelRef::find_nearest_structure` with radius 0, asked from that very spot, says
//!   whether one of the set's structures really starts there. Few chunks are candidates, so few
//!   are asked about.
//! - **Boxes.** `LevelRef::structures_at` says whether a block is in a start's box. `Measure` looks
//!   for one block of the box in the start's chunk, then walks from it to each of the six faces.
//!
//! X is stored (0 <= X < circumference) in start chunks; a box stays in one piece round its start
//! chunk, so near the seam it may reach below 0 or past the circumference.

use crate::create::options::pretty;
use crate::planner::{JavaRandom, Plan};
use crate::ring::{Ring, layout::{WORLD_HEIGHT, WORLD_MIN_Y}};
use mod_api::{ConfigFileError, ConfigPath, LevelRef, ServerHost, StructureSearch, serde_json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The index's file in the world's mod data.
const FILE: &str = "structures.json";
/// How near a start's box a player has to come for `take_newly_near`, in blocks.
pub const NEAR: f64 = 64.0;
/// The same for structures under the ground, so that walking over one doesn't give it away, and for
/// buried treasure, which has to be dug up.
const NEAR_UNDERGROUND: f64 = 16.0;
const NEAR_TREASURE: f64 = 4.0;

/// How near the box of a start of `id` a player has to come for `take_newly_near`, in blocks.
fn reach(id: &str) -> f64 {
    match id {
        "minecraft:buried_treasure" => NEAR_TREASURE,
        "minecraft:mineshaft"
        | "minecraft:mineshaft_mesa"
        | "minecraft:stronghold"
        | "minecraft:ancient_city"
        | "minecraft:trial_chambers"
        | "minecraft:trail_ruins" => NEAR_UNDERGROUND,
        _ => NEAR,
    }
}

// --- Where a structure set may start ---

/// How a set thins out its candidates.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reduction {
    Default,
    Legacy1,
    Legacy2,
    Legacy3,
}

/// A `random_spread` structure set: one candidate chunk per square of `spacing` chunks.
#[derive(Clone, Debug, PartialEq)]
struct Placement {
    spacing: i32,
    separation: i32,
    triangular: bool,
    salt: i32,
    frequency: f32,
    reduction: Reduction,
    /// Where in the start chunk the game's search reports a start.
    offset: [i32; 2],
    structures: Vec<String>,
}

/// java.util.Random's nextLong, nextFloat and nextDouble, from its published specification.
fn next_long(r: &mut JavaRandom) -> i64 {
    ((r.next(32) as i64) << 32).wrapping_add(r.next(32) as i64)
}
fn next_float(r: &mut JavaRandom) -> f32 {
    r.next(24) as f32 / (1 << 24) as f32
}
fn next_double(r: &mut JavaRandom) -> f64 {
    (((r.next(26) as i64) << 27) + r.next(27) as i64) as f64 / (1i64 << 53) as f64
}

/// The random a structure placement draws from: seeded by the world, two numbers and a salt.
fn salted(seed: i64, a: i32, b: i32, salt: i32) -> JavaRandom {
    JavaRandom::new(
        (a as i64)
            .wrapping_mul(341_873_128_712)
            .wrapping_add((b as i64).wrapping_mul(132_897_987_541))
            .wrapping_add(seed)
            .wrapping_add(salt as i64),
    )
}

impl Placement {
    /// The candidate of square (`gx`, `gz`), whether or not the frequency keeps it.
    fn candidate(&self, seed: i64, gx: i32, gz: i32) -> [i32; 2] {
        let mut r = salted(seed, gx, gz, self.salt);
        let limit = self.spacing - self.separation;
        let mut draw = || {
            if self.triangular { (r.next_int(limit) + r.next_int(limit)) / 2 } else { r.next_int(limit) }
        };
        let (x, z) = (draw(), draw());
        [gx * self.spacing + x, gz * self.spacing + z]
    }

    /// Whether the set's frequency keeps a candidate at this chunk.
    fn kept(&self, seed: i64, [x, z]: [i32; 2]) -> bool {
        if self.frequency >= 1.0 {
            return true;
        }
        match self.reduction {
            // The game passes the salt first, as if it were the X.
            Reduction::Default => next_float(&mut salted(seed, self.salt, x, z)) < self.frequency,
            Reduction::Legacy1 => {
                let mut r = JavaRandom::new(((x >> 4) ^ ((z >> 4) << 4)) as i64 ^ seed);
                r.next(32);
                r.next_int(((1.0 / self.frequency) as i32).max(1)) == 0
            }
            Reduction::Legacy2 => next_float(&mut salted(seed, x, z, 10_387_320)) < self.frequency,
            Reduction::Legacy3 => {
                let mut r = JavaRandom::new(seed);
                let (a, b) = (next_long(&mut r), next_long(&mut r));
                let mixed = (x as i64).wrapping_mul(a) ^ (z as i64).wrapping_mul(b) ^ seed;
                next_double(&mut JavaRandom::new(mixed)) < f64::from(self.frequency)
            }
        }
    }

    /// Whether the set may start in this chunk.
    fn may_start(&self, seed: i64, chunk: [i32; 2]) -> bool {
        let [gx, gz] = chunk.map(|c| c.div_euclid(self.spacing));
        self.candidate(seed, gx, gz) == chunk && self.kept(seed, chunk)
    }

    /// Every chunk of the band the set may start in, at its stored X.
    fn on_ring(&self, seed: i64, ring: &Ring) -> Vec<[i32; 2]> {
        let rows = (ring.min_z() >> 4)..=(ring.max_z() >> 4);
        let squares_z = rows.start().div_euclid(self.spacing)..=rows.end().div_euclid(self.spacing);
        let mut out = Vec::new();
        for gx in 0..=(ring.chunks_around() - 1) / self.spacing {
            for gz in squares_z.clone() {
                let chunk = self.candidate(seed, gx, gz);
                if chunk[0] < ring.chunks_around() && rows.contains(&chunk[1]) && self.kept(seed, chunk) {
                    out.push(chunk);
                }
            }
        }
        out
    }
}

/// The structure sets of the open world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sets {
    seed: i64,
    spread: Vec<Placement>,
    /// Structures of sets placed another way (strongholds, in rings round the origin): no formula
    /// here gives their chunks, only the game's search does.
    ringed: BTreeSet<String>,
}

impl Sets {
    /// From the sets' JSON, as the world generates with them. A set that can't be read is left out.
    pub fn parse<'a>(seed: i64, sets: impl IntoIterator<Item = &'a str>) -> Self {
        let mut out = Self { seed, ..Self::default() };
        for text in sets {
            let Ok(set) = serde_json::from_str::<serde_json::Value>(text) else { continue };
            let structures: Vec<String> = set["structures"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s["structure"].as_str())
                .map(|s| if s.contains(':') { s.to_owned() } else { format!("minecraft:{s}") })
                .filter(|s| !crate::create::catalog::NOT_OVERWORLD_STRUCTURES.contains(&s.as_str()))
                .collect();
            let p = &set["placement"];
            let int = |key: &str| p[key].as_i64().unwrap_or(0) as i32;
            let frequency = p["frequency"].as_f64().unwrap_or(1.0) as f32;
            if structures.is_empty() || frequency <= 0.0 {
                continue;
            }
            let kind = p["type"].as_str().unwrap_or_default();
            if kind.rsplit(':').next() != Some("random_spread") {
                out.ringed.extend(structures);
                continue;
            }
            let (spacing, separation) = (int("spacing"), int("separation"));
            if spacing <= separation || separation < 0 {
                continue;
            }
            out.spread.push(Placement {
                spacing,
                separation,
                triangular: p["spread_type"].as_str() == Some("triangular"),
                salt: int("salt"),
                frequency,
                reduction: match p["frequency_reduction_method"].as_str() {
                    Some("legacy_type_1") => Reduction::Legacy1,
                    Some("legacy_type_2") => Reduction::Legacy2,
                    Some("legacy_type_3") => Reduction::Legacy3,
                    _ => Reduction::Default,
                },
                offset: [0, 2].map(|k: usize| p["locate_offset"][k].as_i64().unwrap_or(0) as i32),
                structures,
            });
        }
        out
    }
}

static SETS: Mutex<Option<Sets>> = Mutex::new(None);

/// The sets of the world being opened; None when it isn't a ring.
pub fn set_sets(sets: Option<Sets>) {
    *SETS.lock().unwrap() = sets;
}

// --- The index ---

/// What is known of a start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Planned, but its chunk hasn't been asked about yet.
    Expected,
    /// The game says it is there.
    Present,
    /// Planned, but the game didn't build it.
    Absent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub id: String,
    /// The chunk it starts in, at its stored X.
    pub chunk: [i32; 2],
    /// First and last block, once measured (its chunks have to be loaded for that).
    pub bounds: Option<[[i32; 3]; 2]>,
    /// Whether the planner put it there, rather than chance.
    pub planned: bool,
    pub state: State,
    /// Its box can't be measured: it overlaps another start's of the same structure, say.
    unclear: bool,
    /// The players who have come near it.
    visitors: BTreeSet<u128>,
}

impl Start {
    fn new(id: &str, chunk: [i32; 2], planned: bool, state: State) -> Self {
        Self {
            id: id.to_owned(),
            chunk,
            bounds: None,
            planned,
            state,
            unclear: false,
            visitors: BTreeSet::new(),
        }
    }

    #[cfg(test)]
    pub fn present(id: &str, chunk: [i32; 2]) -> Self {
        Self::new(id, chunk, false, State::Present)
    }

    /// X and Z of its middle: its box's, or its start chunk's while the box isn't known.
    pub fn centre(&self) -> [i32; 2] {
        match self.bounds {
            Some([lo, hi]) => [(lo[0] + hi[0]).div_euclid(2), (lo[2] + hi[2]).div_euclid(2)],
            None => self.chunk.map(|c| c * 16 + 8),
        }
    }

    /// The height of its middle, once its box is known.
    pub fn centre_y(&self) -> Option<i32> {
        self.bounds.map(|[lo, hi]| (lo[1] + hi[1]).div_euclid(2))
    }

    /// Blocks from `pos` to its box the short way round the ring, 0 inside. Without a box: along
    /// the ground, to its start chunk.
    pub fn distance(&self, pos: [f64; 3], circumference: i32) -> f64 {
        let [lo, hi] = self.bounds.unwrap_or_else(|| {
            let [x, z] = self.chunk.map(|c| c * 16);
            [[x, i32::MIN, z], [x + 15, i32::MAX, z + 15]]
        });
        let middle = f64::from(lo[0] + hi[0] + 1) / 2.0;
        let x = middle + short_way(pos[0] - middle, circumference);
        let gap = |v: f64, lo: i32, hi: i32| (f64::from(lo) - v).max(v - (f64::from(hi) + 1.0)).max(0.0);
        let [dx, dy, dz] = [gap(x, lo[0], hi[0]), gap(pos[1], lo[1], hi[1]), gap(pos[2], lo[2], hi[2])];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

/// A step along X the short way round the ring: from minus half a lap to half a lap.
pub fn short_way(dx: f64, circumference: i32) -> f64 {
    let c = f64::from(circumference);
    let d = dx.rem_euclid(c);
    if d > c / 2.0 { d - c } else { d }
}

/// The X naming the same place as `x` in the lap of someone at `from`.
pub fn in_lap_of(from: f64, x: i32, circumference: i32) -> i32 {
    (from + short_way(f64::from(x) - from, circumference)).round() as i32
}

/// Blocks along the ground from `pos` to a place, the short way round.
fn ground(pos: [f64; 3], [x, z]: [i32; 2], circumference: i32) -> f64 {
    short_way(f64::from(x) - pos[0], circumference).hypot(f64::from(z) - pos[2])
}

type Key = (String, [i32; 2]);

/// The starts known, by structure and start chunk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Index {
    starts: BTreeMap<Key, Start>,
}

impl Index {
    pub const fn new() -> Self {
        Self { starts: BTreeMap::new() }
    }

    /// The starts that are there or expected to be.
    pub fn starts(&self) -> impl Iterator<Item = &Start> {
        self.starts.values().filter(|s| s.state != State::Absent)
    }

    /// Adds the plan's starts, known before their chunks exist.
    pub fn seed(&mut self, plan: &Plan) {
        for p in &plan.planned {
            self.starts
                .entry((p.structure.clone(), p.chunk))
                .or_insert_with(|| Start::new(&p.structure, p.chunk, true, State::Expected))
                .planned = true;
        }
    }

    /// The game says `id` starts in `chunk`.
    fn found(&mut self, id: &str, chunk: [i32; 2]) {
        self.starts
            .entry((id.to_owned(), chunk))
            .or_insert_with(|| Start::new(id, chunk, false, State::Present))
            .state = State::Present;
    }

    /// The game says none of `ids` starts in `chunk`. True when one was thought to.
    fn missed(&mut self, ids: &[String], chunk: [i32; 2]) -> bool {
        let mut changed = false;
        for id in ids {
            if let Some(s) = self.starts.get_mut(&(id.clone(), chunk)) {
                changed |= s.state != State::Absent;
                s.state = State::Absent;
            }
        }
        changed
    }

    /// Whether one of `ids` is known in `chunk`, box and all.
    fn settled(&self, ids: &[String], chunk: [i32; 2]) -> bool {
        ids.iter().any(|id| {
            self.starts
                .get(&(id.clone(), chunk))
                .is_some_and(|s| s.state == State::Present && s.bounds.is_some())
        })
    }

    /// The starts within `radius` blocks of `pos` (of their box), nearest first.
    pub fn near(&self, pos: [f64; 3], radius: f64, circumference: i32) -> Vec<&Start> {
        let mut out: Vec<(f64, &Start)> = self
            .starts()
            .map(|s| (s.distance(pos, circumference), s))
            .filter(|(d, _)| *d <= radius)
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.into_iter().map(|(_, s)| s).collect()
    }

    /// The starts `player` has come within `reach` of for the first time, now marked as visited. A start counts once its box is measured, a moment after its chunks load.
    pub fn take_newly_near(&mut self, player: u128, pos: [f64; 3], circumference: i32) -> Vec<Start> {
        self.starts
            .values_mut()
            .filter(|s| s.state == State::Present && (s.bounds.is_some() || s.unclear))
            .filter(|s| s.distance(pos, circumference) <= reach(&s.id))
            .filter_map(|s| s.visitors.insert(player).then(|| s.clone()))
            .collect()
    }

    /// Everything the game confirmed or denied, as the world's file keeps it. Starts only expected
    /// are left out: the plan gives them again.
    pub fn encode(&self) -> String {
        let starts: Vec<serde_json::Value> = self
            .starts
            .values()
            .filter(|s| s.state != State::Expected)
            .map(|s| {
                let mut v = serde_json::json!({ "id": s.id, "chunk": s.chunk });
                if let Some(bounds) = s.bounds {
                    v["box"] = serde_json::json!(bounds);
                }
                if s.planned {
                    v["planned"] = true.into();
                }
                if s.state == State::Absent {
                    v["absent"] = true.into();
                }
                if !s.visitors.is_empty() {
                    v["visitors"] = s.visitors.iter().map(|u| format!("{u:032x}")).collect();
                }
                v
            })
            .collect();
        serde_json::json!({ "version": 1, "starts": starts }).to_string()
    }

    /// The index of a saved file. An entry that can't be read is left out: its chunk's next load
    /// finds it again.
    pub fn decode(text: &str) -> Result<Self, String> {
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let list = v["starts"].as_array().ok_or("no list of starts")?;
        let int = |v: &serde_json::Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
        let point = |v: &serde_json::Value| Some([int(&v[0])?, int(&v[1])?, int(&v[2])?]);
        let mut index = Self::new();
        for s in list {
            let (Some(id), Some(x), Some(z)) = (s["id"].as_str(), int(&s["chunk"][0]), int(&s["chunk"][1]))
            else {
                continue;
            };
            let state = if s["absent"] == true { State::Absent } else { State::Present };
            let mut start = Start::new(id, [x, z], s["planned"] == true, state);
            start.bounds = point(&s["box"][0]).zip(point(&s["box"][1])).map(|(lo, hi)| [lo, hi]);
            start.visitors = s["visitors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|u| u128::from_str_radix(u.as_str()?, 16).ok())
                .collect();
            index.starts.insert((id.to_owned(), [x, z]), start);
        }
        Ok(index)
    }
}

// --- Measuring a box ---

/// What the game says of one block and the structure being measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Probe {
    In,
    Out,
    /// In the boxes of two starts of the structure.
    Both,
    /// Not loaded, or not known to the game just now.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measured {
    /// Out of blocks to ask about for now.
    More,
    Box([[i32; 3]; 2]),
    /// The box can't be told from another's, or no block of it is in the start chunk.
    Unclear,
    Unknown,
}

/// Columns of the start chunk to look in first: where the game's structures put their first piece.
const COLUMNS: [[i32; 2]; 7] = [[9, 9], [0, 0], [2, 2], [8, 8], [15, 0], [0, 15], [15, 15]];
/// The farthest a face can be from the block found: a start reaches 8 chunks from its own.
const REACH: i32 = 160;

/// One start's box being measured, a few blocks at a time. The walks go block by block: a longer
/// step could land in the box of another start of the same structure.
#[derive(Clone, Debug, PartialEq)]
struct Measure {
    key: Key,
    /// Blocks of the start chunk asked about.
    looked: i32,
    /// The block of the box found, and the face walked to (west, down, north, east, up, south).
    from: Option<[i32; 3]>,
    face: usize,
    bounds: [[i32; 3]; 2],
    not_before: u64,
    tries: u32,
}

impl Measure {
    fn new(key: Key, not_before: u64) -> Self {
        Self { key, looked: 0, from: None, face: 0, bounds: [[0; 3]; 2], not_before, tries: 0 }
    }

    /// The `n`th block of the start chunk to ask about: whole columns, the likely ones first, then
    /// every fourth each way.
    fn block(&self, n: i32) -> Option<[i32; 3]> {
        let (column, y) = (n / WORLD_HEIGHT, n % WORLD_HEIGHT);
        let lattice = column - COLUMNS.len() as i32;
        let [x, z] = match COLUMNS.get(column as usize) {
            Some(c) => *c,
            None if lattice < 16 => [lattice / 4 * 4 + 1, lattice % 4 * 4 + 1],
            None => return None,
        };
        let [cx, cz] = self.key.1;
        Some([cx * 16 + x, WORLD_MIN_Y + y, cz * 16 + z])
    }

    /// Goes on asking `probe`, at most `budget` times.
    fn run(&mut self, budget: u32, probe: impl Fn([i32; 3]) -> Probe) -> Measured {
        for _ in 0..budget {
            let Some(from) = self.from else {
                let Some(at) = self.block(self.looked) else { return Measured::Unclear };
                match probe(at) {
                    Probe::In => {
                        self.from = Some(at);
                        self.bounds = [at, at];
                    }
                    Probe::Out => self.looked += 1,
                    Probe::Both => return Measured::Unclear,
                    Probe::Unknown => return Measured::Unknown,
                }
                continue;
            };
            let (side, axis) = (self.face / 3, self.face % 3);
            let mut at = from;
            at[axis] = self.bounds[side][axis] + if side == 0 { -1 } else { 1 };
            // A box may reach out of the world's height; the game answers there as anywhere.
            if (at[axis] - from[axis]).abs() > REACH {
                return Measured::Unclear;
            }
            match probe(at) {
                Probe::In => self.bounds[side][axis] = at[axis],
                Probe::Out if self.face == 5 => return Measured::Box(self.bounds),
                Probe::Out => self.face += 1,
                Probe::Both => return Measured::Unclear,
                Probe::Unknown => return Measured::Unknown,
            }
        }
        Measured::More
    }
}

// --- The open world ---

/// A candidate chunk to ask the game about: whether one of a set's structures starts there.
#[derive(Clone, Debug, PartialEq)]
struct Check {
    chunk: [i32; 2],
    offset: [i32; 2],
    ids: Vec<String>,
    /// The next of `ids` to ask about.
    next: usize,
}

/// Time spent asking about starts a tick (at least one is asked about while any wait).
const SEARCH_TIME: Duration = Duration::from_millis(1);
/// Blocks asked about a tick while a box is measured.
const PROBES_PER_TICK: u32 = 400;
/// Ticks to let a start's neighbour chunks load before its box is measured, then between tries.
const MEASURE_DELAY: u64 = 40;
const MEASURE_AGAIN: u64 = 200;
/// Tries at a box before waiting for its chunk to load again.
const MEASURE_TRIES: u32 = 30;
/// Ticks before anything asks about strongholds. The game works out where all of them go in the
/// background, within a minute or so of the world opening; asked earlier, it would do it at once.
const RINGED_DELAY: u64 = 1_600;
/// Blocks between the places the ring's strongholds are asked for from.
const SWEEP_STEP: i32 = 256;
/// Places `/ringworld structures nearest` asks about, at most.
const NEAREST_SEARCHES: usize = 64;
/// Starts `/ringworld structures` lists: the chat keeps 100 lines.
const LISTED: usize = 60;

struct Live {
    /// The world's file has been read.
    open: bool,
    /// Differs from the file.
    changed: bool,
    tick: u64,
    index: Index,
    /// Chunks that loaded since the last tick.
    arrived: Vec<[i32; 2]>,
    checks: VecDeque<Check>,
    /// Checks of structures that wait for `RINGED_DELAY`.
    late: Vec<Check>,
    /// How far round the strongholds have been asked for, in blocks.
    swept: i32,
    measures: VecDeque<Measure>,
    /// Chunks asked about by `survey` this session.
    surveyed: BTreeSet<[i32; 2]>,
}

impl Live {
    const fn new() -> Self {
        Self {
            open: false,
            changed: false,
            tick: 0,
            index: Index::new(),
            arrived: Vec::new(),
            checks: VecDeque::new(),
            late: Vec::new(),
            swept: 0,
            measures: VecDeque::new(),
            surveyed: BTreeSet::new(),
        }
    }

    /// Queues what may start in `chunk`, unless it is known already.
    fn arrive(&mut self, sets: &Sets, chunk: [i32; 2]) {
        for p in sets.spread.iter().filter(|p| p.may_start(sets.seed, chunk)) {
            if self.index.settled(&p.structures, chunk) {
                continue;
            }
            let check = Check { chunk, offset: p.offset, ids: p.structures.clone(), next: 0 };
            if self.checks.contains(&check) || self.late.contains(&check) {
                continue;
            }
            if self.tick < RINGED_DELAY && p.structures.iter().any(|id| sets.ringed.contains(id)) {
                self.late.push(check);
            } else {
                self.checks.push_back(check);
            }
        }
    }

    fn found(&mut self, id: &str, chunk: [i32; 2]) {
        self.index.found(id, chunk);
        self.changed = true;
    }

    /// Queues the measuring of a start's box, unless it is known or queued.
    fn measure(&mut self, id: &str, chunk: [i32; 2]) {
        let key = (id.to_owned(), chunk);
        let known = self.index.starts.get(&key).is_some_and(|s| s.bounds.is_some());
        if !known && self.measures.iter().all(|m| m.key != key) {
            self.measures.push_back(Measure::new(key, self.tick + MEASURE_DELAY));
        }
    }
}

static LIVE: Mutex<Live> = Mutex::new(Live::new());

/// The world closed.
pub fn clear() {
    *LIVE.lock().unwrap() = Live::new();
}

/// Forgets the chunks waiting to be looked at: the world turned out not to be a ring.
pub fn clear_arrived() {
    LIVE.lock().unwrap().arrived.clear();
}

/// An Overworld chunk loaded or was generated. Only noted here: the tick looks at it.
pub fn chunk_loaded(chunk: [i32; 2]) {
    LIVE.lock().unwrap().arrived.push(chunk);
}

fn overworld(host: &dyn ServerHost) -> Option<LevelRef> {
    host.level(crate::OVERWORLD)
}

/// The start of `id` the game finds from the block (`x`, `z`), looking no farther than the
/// placement squares there: its chunk at its stored X.
fn search(host: &dyn ServerHost, ring: &Ring, id: &str, [x, z]: [i32; 2], offset: [i32; 2]) -> Option<[i32; 2]> {
    let found = overworld(host)?.find_nearest_structure(host, id, StructureSearch::new([x, 64, z], 0))?;
    let [fx, _, fz] = found.position;
    // A start is reported at its chunk's corner, moved by its set's offset. At the very place asked
    // about that offset is known; elsewhere it is taken to stay in the chunk, as the game's do.
    let [ox, oz] = if [fx, fz] == [x, z] { offset } else { [0, 0] };
    Some([ring.wrap_x(fx - ox) >> 4, (fz - oz) >> 4])
}

/// Whether `id` starts in `chunk`.
fn starts_in(host: &dyn ServerHost, ring: &Ring, id: &str, chunk: [i32; 2], offset: [i32; 2]) -> bool {
    let at = [chunk[0] * 16 + offset[0], chunk[1] * 16 + offset[1]];
    search(host, ring, id, at, offset) == Some(chunk)
}

/// Reads the world's file and adds the plan's starts.
fn open(host: &dyn ServerHost) {
    let read = ConfigPath::new(FILE).and_then(|path| host.world_data_files().read(&path));
    let index = match read {
        Ok(bytes) => Index::decode(&String::from_utf8_lossy(&bytes)),
        // A new world, or one from before the index.
        Err(ConfigFileError::NotFound) => Ok(Index::new()),
        Err(e) => Err(format!("{e:?}")),
    };
    let mut index = index.unwrap_or_else(|e| {
        eprintln!("ringworld structures: {FILE} not read, starting over: {e}");
        Index::new()
    });
    if let Some(plan) = crate::planner::current() {
        index.seed(&plan);
    }
    let mut live = LIVE.lock().unwrap();
    live.index = index;
    live.open = true;
}

/// Saves the index with the world, if it changed.
pub fn save(host: &dyn ServerHost) {
    let text = {
        let live = LIVE.lock().unwrap();
        if !live.open || !live.changed {
            return;
        }
        live.index.encode()
    };
    let written = ConfigPath::new(FILE).and_then(|path| host.world_data_files().write(&path, text.as_bytes()));
    match written {
        Ok(()) => LIVE.lock().unwrap().changed = false,
        Err(e) => eprintln!("ringworld structures: {FILE} not saved: {e:?}"),
    }
}

/// The server tick of a ring world. The locks are never held while the game is asked.
pub fn tick(host: &dyn ServerHost, ring: &Ring) {
    let opened = LIVE.lock().unwrap().open;
    if !opened {
        open(host);
    }
    let sweep = {
        let mut live = LIVE.lock().unwrap();
        live.tick += 1;
        let arrived = std::mem::take(&mut live.arrived);
        let sets = SETS.lock().unwrap();
        let Some(sets) = sets.as_ref() else { return };
        for [x, z] in arrived {
            if !ring.outside_chunk_row(z) {
                live.arrive(sets, [x.rem_euclid(ring.chunks_around()), z]);
            }
        }
        if live.tick >= RINGED_DELAY {
            let late = std::mem::take(&mut live.late);
            live.checks.extend(late);
        }
        // Strongholds the plan didn't place: asked for from all round the ring, once a session.
        if live.tick > RINGED_DELAY && live.swept < ring.circumference && !sets.ringed.is_empty() {
            live.swept += SWEEP_STEP;
            Some((live.swept - SWEEP_STEP, sets.ringed.clone()))
        } else {
            None
        }
    };
    if let Some((x, ids)) = sweep {
        for id in ids {
            if let Some(chunk) = search(host, ring, &id, [x, 0], [0, 0]) {
                LIVE.lock().unwrap().found(&id, chunk);
            }
        }
    }
    check(host, ring);
    measure(host);
}

/// Asks the game about waiting candidates.
fn check(host: &dyn ServerHost, ring: &Ring) {
    let began = Instant::now();
    loop {
        let next = LIVE.lock().unwrap().checks.pop_front();
        let Some(mut check) = next else { return };
        let id = check.ids[check.next].clone();
        let here = starts_in(host, ring, &id, check.chunk, check.offset);
        let mut live = LIVE.lock().unwrap();
        check.next += 1;
        if here {
            // A set starts at most one structure in a chunk.
            live.found(&id, check.chunk);
            live.measure(&id, check.chunk);
        } else if check.next < check.ids.len() {
            live.checks.push_front(check);
        } else if live.index.missed(&check.ids, check.chunk) {
            live.changed = true;
        }
        drop(live);
        if began.elapsed() >= SEARCH_TIME {
            return;
        }
    }
}

/// Goes on measuring one box.
fn measure(host: &dyn ServerHost) {
    let Some(level) = overworld(host) else { return };
    let next = {
        let mut live = LIVE.lock().unwrap();
        let now = live.tick;
        let due = live.measures.iter().position(|m| m.not_before <= now);
        due.and_then(|k| live.measures.remove(k))
    };
    let Some(mut m) = next else { return };
    let id = m.key.0.clone();
    let result = m.run(PROBES_PER_TICK, |pos| match level.structures_at(host, pos) {
        None => Probe::Unknown,
        Some(list) => match list.iter().filter(|s| s.in_box && s.structure == id).count() {
            0 => Probe::Out,
            1 => Probe::In,
            _ => Probe::Both,
        },
    });
    let mut live = LIVE.lock().unwrap();
    match result {
        Measured::More => live.measures.push_front(m),
        Measured::Box(bounds) => {
            if let Some(s) = live.index.starts.get_mut(&m.key) {
                s.bounds = Some(bounds);
                live.changed = true;
            }
        }
        Measured::Unclear => {
            if let Some(s) = live.index.starts.get_mut(&m.key) {
                s.unclear = true;
            }
        }
        // Part of it isn't loaded: all over again later, as chunks may have come and gone.
        Measured::Unknown if m.tries < MEASURE_TRIES => {
            let again = Measure { tries: m.tries + 1, ..Measure::new(m.key, live.tick + MEASURE_AGAIN) };
            live.measures.push_back(again);
        }
        Measured::Unknown => {}
    }
}

// --- For the rest of the mod ---

/// The open world's circumference; None when it isn't a ring.
fn circumference() -> Option<i32> {
    match crate::state::world() {
        crate::state::World::Ring(ring) => Some(ring.circumference),
        _ => None,
    }
}

/// The starts within `radius` blocks of `pos` (any lap), nearest first. Those still `Expected` are
/// among them.
pub fn near(pos: [f64; 3], radius: f64) -> Vec<Start> {
    let Some(c) = circumference() else { return Vec::new() };
    LIVE.lock().unwrap().index.near(pos, radius, c).into_iter().cloned().collect()
}

/// Asks the game what starts in `chunks` (at their stored X), loaded or not, each once a session.
pub fn survey(chunks: &[[i32; 2]]) {
    let mut live = LIVE.lock().unwrap();
    let sets = SETS.lock().unwrap();
    let Some(sets) = sets.as_ref().filter(|_| live.open) else { return };
    for &chunk in chunks {
        if live.surveyed.insert(chunk) {
            live.arrive(sets, chunk);
        }
    }
}

/// Whether no chunk waits to be asked about.
pub fn survey_done() -> bool {
    LIVE.lock().unwrap().checks.is_empty()
}

/// The start of `id` in `chunk`, if the index has it.
pub fn known(id: &str, chunk: [i32; 2]) -> Option<Start> {
    let live = LIVE.lock().unwrap();
    live.index.starts.get(&(id.to_owned(), chunk)).filter(|s| s.state != State::Absent).cloned()
}

/// The starts `player` has now come within `reach` of for the first time in this world. Each
/// is given once and saved as visited, so one caller should ask (once a second is plenty) and
/// tell whoever else wants to know; `visited` can be asked at any time.
pub fn take_newly_near(player: u128, pos: [f64; 3]) -> Vec<Start> {
    let Some(c) = circumference() else { return Vec::new() };
    let mut live = LIVE.lock().unwrap();
    let new = live.index.take_newly_near(player, pos, c);
    live.changed |= !new.is_empty();
    new
}

/// The starts `player` has come near so far, as `take_newly_near` told them.
pub fn visited(player: u128) -> Vec<Start> {
    let live = LIVE.lock().unwrap();
    live.index.starts().filter(|s| s.visitors.contains(&player)).cloned().collect()
}

/// A start as a command line, its X in the lap of `pos`.
fn line(start: &Start, pos: [f64; 3], circumference: i32) -> String {
    let [x, z] = start.centre();
    let y = start.centre_y().map(|y| format!(" y {y}")).unwrap_or_default();
    let kind = match (start.planned, start.state) {
        (true, State::Expected) => "planned, not seen yet",
        (true, _) => "planned",
        (false, _) => "random",
    };
    format!(
        "{} at x {}{y} z {z}, {:.0} blocks away ({kind})",
        pretty(&start.id),
        in_lap_of(pos[0], x, circumference),
        ground(pos, [x, z], circumference),
    )
}

/// `/ringworld structures`: the starts known, nearest first, and the structures with nowhere to stand.
pub fn list_lines(pos: [f64; 3]) -> Vec<String> {
    let Some(c) = circumference() else {
        return vec!["This world is not a ring.".to_owned()];
    };
    let mut lines = {
        let live = LIVE.lock().unwrap();
        let mut starts: Vec<&Start> = live.index.starts().collect();
        starts.sort_by(|a, b| ground(pos, a.centre(), c).total_cmp(&ground(pos, b.centre(), c)));
        let planned = starts.iter().filter(|s| s.planned).count();
        let mut lines = vec![format!(
            "{} structure starts known ({planned} planned, {} random), nearest first:",
            starts.len(),
            starts.len() - planned
        )];
        lines.extend(starts.iter().take(LISTED).map(|s| format!("  {}", line(s, pos, c))));
        if starts.len() > LISTED {
            lines.push(format!("  and {} farther away", starts.len() - LISTED));
        }
        lines
    };
    let homeless = crate::planner::current().map(|p| p.homeless).unwrap_or_default();
    if !homeless.is_empty() {
        let names: Vec<String> = homeless.iter().map(|s| pretty(s)).collect();
        lines.push(format!("Nowhere to stand: {}", names.join(", ")));
    }
    lines
}

/// `/ringworld structures nearest <id>`: the nearest start, planned or random, of the whole ring.
/// Unlike the list it doesn't stop at the chunks that have been loaded: it asks the game about the
/// places the structure may start, nearest first, up to the nearest start known.
pub fn nearest_line(host: &dyn ServerHost, ring: &Ring, id: &str, pos: [f64; 3]) -> String {
    let c = ring.circumference;
    let away = |chunk: [i32; 2]| ground(pos, chunk.map(|v| v * 16 + 8), c);
    let Some(sets) = SETS.lock().unwrap().clone() else {
        return "This ring's structures are not known.".to_owned();
    };
    if sets.ringed.contains(id) {
        let at = [ring.wrap_x(pos[0].floor() as i32), pos[2].floor() as i32];
        if let Some(chunk) = search(host, ring, id, at, [0, 0]) {
            LIVE.lock().unwrap().found(id, chunk);
        }
    }
    let known = {
        let live = LIVE.lock().unwrap();
        let there = live.index.starts().filter(|s| s.id == id && s.state == State::Present);
        there.map(|s| away(s.chunk)).min_by(f64::total_cmp).unwrap_or(f64::INFINITY)
    };
    let mut places: Vec<(f64, [i32; 2], [i32; 2])> = sets
        .spread
        .iter()
        .filter(|p| p.structures.iter().any(|s| s == id))
        .flat_map(|p| p.on_ring(sets.seed, ring).into_iter().map(|chunk| (away(chunk), chunk, p.offset)))
        .filter(|(d, ..)| *d < known)
        .collect();
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut found = false;
    for (_, chunk, offset) in places.iter().take(NEAREST_SEARCHES) {
        if starts_in(host, ring, id, *chunk, *offset) {
            LIVE.lock().unwrap().found(id, *chunk);
            found = true;
            break;
        }
    }
    let gave_up = !found && places.len() > NEAREST_SEARCHES;
    let live = LIVE.lock().unwrap();
    let best = live
        .index
        .starts()
        .filter(|s| s.id == id)
        // One the plan only expects counts when the search didn't get as far.
        .filter(|s| gave_up || s.state == State::Present)
        .min_by(|a, b| away(a.chunk).total_cmp(&away(b.chunk)));
    match best {
        Some(s) if gave_up => {
            format!("Nearest known: {} (not every place nearer was tried)", line(s, pos, c))
        }
        Some(s) => format!("Nearest: {}", line(s, pos, c)),
        None if gave_up => {
            format!("No {} in the {NEAREST_SEARCHES} nearest places it may start.", pretty(id))
        }
        None => format!("There is no {} on this ring.", pretty(id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::Planned;

    const C: i32 = 16_384;
    const HUT: &str = "minecraft:swamp_hut";

    fn set(placement: &str, structures: &[&str]) -> String {
        let list: Vec<_> = structures.iter().map(|s| serde_json::json!({ "structure": s, "weight": 1 })).collect();
        format!(r#"{{"placement":{placement},"structures":{}}}"#, serde_json::json!(list))
    }

    fn huts() -> String {
        set(r#"{"type":"minecraft:random_spread","salt":14357620,"separation":8,"spacing":32}"#, &[HUT])
    }

    fn index_of(starts: &[(&str, [i32; 2])]) -> Index {
        let mut index = Index::new();
        for (id, chunk) in starts {
            index.found(id, *chunk);
        }
        index
    }

    #[test]
    fn what_lies_underground_is_found_from_nearer() {
        let at = |id: &str, away: f64| {
            let mut index = index_of(&[(id, [0, 0])]);
            let start = index.starts.values_mut().next().unwrap();
            start.bounds = Some([[0, -40, 0], [15, -20, 15]]);
            index.take_newly_near(1, [8.0, -19.0 + away, 8.0], C).len()
        };
        assert_eq!((at(HUT, 60.0), at(HUT, 70.0)), (1, 0));
        assert_eq!((at("minecraft:trial_chambers", 15.0), at("minecraft:trial_chambers", 20.0)), (1, 0));
        assert_eq!((at("minecraft:buried_treasure", 3.0), at("minecraft:buried_treasure", 6.0)), (1, 0));
    }

    #[test]
    fn java_random_draws_match_known_values() {
        assert_eq!(next_long(&mut JavaRandom::new(0)), -4_962_768_465_676_381_896);
        assert!((next_double(&mut JavaRandom::new(0)) - 0.730967787376657).abs() < 1e-15);
        assert!((next_float(&mut JavaRandom::new(0)) - 0.73096776).abs() < 1e-7);
    }

    #[test]
    fn sets_are_read_as_the_game_has_them() {
        let sets = Sets::parse(
            7,
            [
                huts().as_str(),
                &set(r#"{"type":"minecraft:concentric_rings","count":128}"#, &["minecraft:stronghold"]),
                &set(r#"{"type":"minecraft:random_spread","salt":0,"separation":0,"spacing":1,"frequency":0.01,
                    "frequency_reduction_method":"legacy_type_2","locate_offset":[9,0,9]}"#, &["buried_treasure"]),
                // Not of the Overworld, emptied by the options, unreadable.
                &set(r#"{"type":"minecraft:random_spread","spacing":20,"separation":11}"#, &["minecraft:end_city"]),
                &set(r#"{"type":"minecraft:random_spread","spacing":20,"frequency":0.0}"#, &["minecraft:igloo"]),
                "{",
            ],
        );
        assert_eq!(sets.spread.len(), 2);
        assert_eq!(sets.spread[1].structures, ["minecraft:buried_treasure"]);
        assert_eq!((sets.spread[1].offset, sets.spread[1].reduction), ([9, 9], Reduction::Legacy2));
        assert_eq!(sets.ringed, BTreeSet::from(["minecraft:stronghold".to_owned()]));
    }

    #[test]
    fn candidates_follow_the_planners_formula() {
        let text = set(r#"{"type":"minecraft:random_spread","salt":99,"separation":0,"spacing":1024}"#, &[HUT]);
        let sets = Sets::parse(-31, [text.as_str()]);
        for gz in [-1, 0] {
            let chunk = crate::planner::candidate(-31, 99, 1024, 0, gz);
            assert_eq!(sets.spread[0].candidate(-31, 0, gz), chunk);
            assert!(sets.spread[0].may_start(-31, chunk));
            assert!(!sets.spread[0].may_start(-31, [chunk[0] + 1, chunk[1]]));
        }
    }

    #[test]
    fn every_place_on_the_ring_is_one_a_loaded_chunk_would_be() {
        let ring = Ring::new(C, 256, 213, 0).unwrap();
        let shafts = set(
            r#"{"type":"minecraft:random_spread","salt":0,"separation":0,"spacing":1,"frequency":0.004,
                "frequency_reduction_method":"legacy_type_3"}"#,
            &["minecraft:mineshaft"],
        );
        for text in [huts(), shafts] {
            let sets = Sets::parse(12345, [text.as_str()]);
            let places: BTreeSet<[i32; 2]> = sets.spread[0].on_ring(12345, &ring).into_iter().collect();
            let mut loaded = BTreeSet::new();
            for x in 0..ring.chunks_around() {
                loaded.extend((-8..8).map(|z| [x, z]).filter(|c| sets.spread[0].may_start(12345, *c)));
            }
            assert_eq!(places, loaded);
            // About 1024 × 16 × 0.004 shafts; a hut in some of the 32 × 2 squares.
            assert!((8..130).contains(&places.len()), "{}", places.len());
        }
    }

    #[test]
    fn a_frequency_keeps_about_its_share() {
        for method in ["default", "legacy_type_1", "legacy_type_2", "legacy_type_3"] {
            let text = set(
                &format!(
                    r#"{{"type":"minecraft:random_spread","salt":5,"spacing":1,"separation":0,"frequency":0.2,
                        "frequency_reduction_method":"{method}"}}"#
                ),
                &[HUT],
            );
            let p = &Sets::parse(4, [text.as_str()]).spread[0];
            // legacy_type_1 decides by squares of 16 chunks: step over them.
            let kept = (0..10_000).filter(|k| p.kept(4, [k % 100 * 16, k / 100 * 16])).count();
            assert!((1_000..3_000).contains(&kept), "{method}: {kept}");
        }
    }

    #[test]
    fn distances_go_the_short_way_across_the_seam() {
        let mut index = index_of(&[(HUT, [1, 0]), (HUT, [1022, 0]), ("minecraft:igloo", [500, 0])]);
        // Just before the seam, two laps on.
        let pos = [f64::from(3 * C) - 10.0, 70.0, 8.0];
        let near: Vec<i32> = index.near(pos, 100.0, C).iter().map(|s| s.chunk[0]).collect();
        assert_eq!(near, [1022, 1]);
        assert_eq!(in_lap_of(pos[0], 24, C), 3 * C + 24);
        assert_eq!(in_lap_of(pos[0], 1022 * 16 + 8, C), 3 * C - 24);
        assert_eq!(in_lap_of(-5.0, 1022 * 16 + 8, C), -24);
        // A box across the seam holds a player on either side of it.
        let start = index.starts.get_mut(&(HUT.to_owned(), [1022, 0])).unwrap();
        start.bounds = Some([[C - 32, 60, 0], [C + 19, 80, 15]]);
        assert_eq!(start.distance([5.0, 70.0, 8.0], C), 0.0);
        assert_eq!(start.distance([-5.0, 70.0, 8.0], C), 0.0);
        assert_eq!(start.distance([30.0, 70.0, 8.0], C), 10.0);
        assert_eq!(start.centre(), [C - 7, 7]);
    }

    #[test]
    fn the_plan_is_known_first_and_the_game_settles_it() {
        let planned = |id: &str, x| Planned {
            structure: id.into(),
            biome: "minecraft:swamp".into(),
            chunk: [x, 0],
            salt: 0,
            spacing: 1024,
        };
        let plan = Plan { planned: vec![planned(HUT, 10), planned("minecraft:igloo", 20)], homeless: vec![] };
        let mut index = Index::new();
        index.seed(&plan);
        assert!(index.starts().all(|s| s.planned && s.state == State::Expected));
        index.found(HUT, [10, 0]);
        index.found(HUT, [40, 3]);
        assert!(index.missed(&["minecraft:igloo".to_owned()], [20, 0]));
        assert!(!index.missed(&["minecraft:igloo".to_owned()], [21, 0]));
        let known: Vec<(i32, bool)> = index.starts().map(|s| (s.chunk[0], s.planned)).collect();
        assert_eq!(known, [(10, true), (40, false)]);
        // Saved and opened again with the same plan, nothing changes: the igloo stays away.
        let mut again = Index::decode(&index.encode()).unwrap();
        assert_eq!(again, index);
        again.seed(&plan);
        assert_eq!(again, index);
    }

    #[test]
    fn a_file_keeps_boxes_and_visitors() {
        let mut index = index_of(&[(HUT, [1, 0])]);
        index.starts.values_mut().next().unwrap().bounds = Some([[16, 60, 0], [22, 66, 8]]);
        assert_eq!(index.take_newly_near(u128::MAX, [20.0, 64.0, 4.0], C).len(), 1);
        let again = Index::decode(&index.encode()).unwrap();
        assert_eq!(again, index);
        assert!(Index::decode("not json").is_err());
        // One bad entry doesn't lose the others.
        let mut file: serde_json::Value = serde_json::from_str(&index.encode()).unwrap();
        file["starts"].as_array_mut().unwrap().insert(0, serde_json::json!({ "id": 5 }));
        assert_eq!(Index::decode(&file.to_string()).unwrap(), index);
    }

    #[test]
    fn coming_near_is_told_once_to_each_player() {
        let mut index = index_of(&[(HUT, [1, 0])]);
        let pos = [16.0 - NEAR, 64.0, 4.0];
        assert!(index.take_newly_near(1, pos, C).is_empty(), "no box yet");
        index.starts.values_mut().next().unwrap().bounds = Some([[16, 60, 0], [22, 66, 8]]);
        assert!(index.take_newly_near(1, [pos[0] - 1.0, 64.0, 4.0], C).is_empty(), "too far");
        assert_eq!(index.take_newly_near(1, pos, C).len(), 1);
        assert!(index.take_newly_near(1, pos, C).is_empty(), "told already");
        // Another player, another lap.
        assert_eq!(index.take_newly_near(2, [pos[0] - f64::from(C), 64.0, 4.0], C).len(), 1);
    }

    /// Measures with the boxes `boxes`, a few blocks at a time.
    fn measured(boxes: &[[[i32; 3]; 2]], loaded: impl Fn([i32; 3]) -> bool) -> Measured {
        let mut m = Measure::new((HUT.to_owned(), [1, 0]), 0);
        loop {
            let result = m.run(100, |at| {
                let holds = |[lo, hi]: &&[[i32; 3]; 2]| (0..3).all(|k| (lo[k]..=hi[k]).contains(&at[k]));
                match boxes.iter().filter(holds).count() {
                    _ if !loaded(at) => Probe::Unknown,
                    0 => Probe::Out,
                    1 => Probe::In,
                    _ => Probe::Both,
                }
            });
            if result != Measured::More {
                return result;
            }
        }
    }

    #[test]
    fn a_box_is_measured_to_the_block() {
        let everywhere = |_: [i32; 3]| true;
        for b in [
            // A treasure's one block, a hut, a village over the chunk's edges, one below the world.
            [[25, 90, 9], [25, 90, 9]],
            [[16, 64, 0], [22, 70, 8]],
            [[-60, 50, -70], [90, 101, 66]],
            [[10, WORLD_MIN_Y - 4, 3], [40, -20, 30]],
        ] {
            assert_eq!(measured(&[b], everywhere), Measured::Box(b));
        }
        // Another start of the structure close by doesn't stretch it…
        let hut = [[16, 64, 0], [22, 70, 8]];
        assert_eq!(measured(&[hut, [[24, 64, 0], [40, 70, 8]]], everywhere), Measured::Box(hut));
        // …and one that overlaps can't be told apart.
        assert_eq!(measured(&[hut, [[20, 60, 0], [40, 70, 8]]], everywhere), Measured::Unclear);
        assert_eq!(measured(&[], everywhere), Measured::Unclear);
        assert_eq!(measured(&[hut], |at| at[0] < 20), Measured::Unknown);
    }

    #[test]
    fn a_loaded_chunk_is_asked_about_once_and_strongholds_later() {
        let stronghold = "minecraft:stronghold";
        let planned = set(r#"{"type":"minecraft:random_spread","salt":3,"separation":0,"spacing":1024}"#, &[stronghold]);
        let rings = set(r#"{"type":"minecraft:concentric_rings"}"#, &[stronghold]);
        let sets = Sets::parse(1, [huts().as_str(), &planned, &rings]);
        let mut live = Live::new();
        let hut = sets.spread[0].candidate(1, 0, 0);
        live.arrive(&sets, hut);
        live.arrive(&sets, hut);
        live.arrive(&sets, [hut[0] + 1, hut[1]]);
        assert_eq!(live.checks.len(), 1);
        live.arrive(&sets, sets.spread[1].candidate(1, 0, 0));
        assert_eq!((live.checks.len(), live.late.len()), (1, 1));
        // Known without its box: asked again, so it gets measured. With it, nothing is left to ask.
        live.checks.clear();
        live.index.found(HUT, hut);
        live.arrive(&sets, hut);
        assert_eq!(live.checks.len(), 1);
        live.checks.clear();
        live.index.starts.values_mut().next().unwrap().bounds = Some([[0; 3]; 2]);
        live.arrive(&sets, hut);
        assert!(live.checks.is_empty());
    }
}

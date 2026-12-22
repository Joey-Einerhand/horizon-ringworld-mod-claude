//! What the running game has loaded: the bootstrap config, and the open world's ring settings.
//! Hooks run on the game's threads one at a time per side, so a lock around each is enough.

use crate::ring::{Ring, RingError, config::Config};
use std::{
    collections::{BTreeSet, VecDeque},
    sync::{
        Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};

/// The open world, as far as the ring is concerned.
#[derive(Clone, Debug, PartialEq)]
pub enum World {
    /// No world is open, or it hasn't been looked at yet.
    Unknown,
    /// Opened with no ring settings saved: a new world that may still become a ring when its spawn is
    /// chosen. Its new chunks are held until then.
    Undecided,
    /// A world with no ring settings: vanilla, left alone.
    NotARing,
    /// A ring, as its saved files and the world seed make it.
    Ring(Ring),
    /// It should be a ring but its settings could not be made or read; why.
    Failed(String),
}

static CONFIG: RwLock<Option<Result<Config, RingError>>> = RwLock::new(None);
static WORLD: RwLock<World> = RwLock::new(World::Unknown);

/// The config file's settings: its defaults until the file is read.
pub fn config() -> Result<Config, RingError> {
    CONFIG
        .read()
        .unwrap()
        .clone()
        .unwrap_or_else(|| Ok(Config::default()))
}

pub fn set_config(config: Result<Config, RingError>) {
    *CONFIG.write().unwrap() = Some(config);
}

pub fn world() -> World {
    WORLD.read().unwrap().clone()
}

pub fn world_known() -> bool {
    *WORLD.read().unwrap() != World::Unknown
}

pub fn set_world(world: World) {
    if let World::Ring(ring) = &world {
        crate::generator::set_far_ring(Some(ring));
    }
    *WORLD.write().unwrap() = world;
}

pub fn clear_world() {
    set_world(World::Unknown);
    clear_chunks();
    crate::structures::clear();
    debug::reset();
}

/// A new ring world whose spawn still has to be lifted onto the surface.
static SPAWN_TO_SURFACE: Mutex<bool> = Mutex::new(false);

pub fn set_spawn_to_surface(pending: bool) {
    *SPAWN_TO_SURFACE.lock().unwrap() = pending;
}

pub fn spawn_to_surface() -> bool {
    *SPAWN_TO_SURFACE.lock().unwrap()
}

/// Server ticks since the world opened, for delayed work.
static TICK: Mutex<u64> = Mutex::new(0);

pub fn tick() -> u64 {
    let mut tick = TICK.lock().unwrap();
    *tick += 1;
    *tick
}

/// Exterior chunks to clear once more at a tick: water that flowed in from a neighbour cleared after
/// them is never told its source went.
static RECLEAR: Mutex<VecDeque<(u64, [i32; 2])>> = Mutex::new(VecDeque::new());

pub fn reclear_at(tick: u64, chunk: [i32; 2]) {
    RECLEAR.lock().unwrap().push_back((tick, chunk));
}

/// The exterior chunks due by `now`.
pub fn due_reclears(now: u64) -> Vec<[i32; 2]> {
    let mut queue = RECLEAR.lock().unwrap();
    let mut due = Vec::new();
    while queue.front().is_some_and(|(at, _)| *at <= now) {
        due.push(queue.pop_front().unwrap().1);
    }
    due
}

/// Overworld chunks generated since the last tick, waiting for their rim pass.
static PENDING_CHUNKS: Mutex<VecDeque<[i32; 2]>> = Mutex::new(VecDeque::new());

/// Chunks by a wall or outside the band: they show what the generator made until their pass runs,
/// so they go first.
static URGENT_CHUNKS: Mutex<VecDeque<[i32; 2]>> = Mutex::new(VecDeque::new());

pub fn queue_chunk(chunk: [i32; 2], urgent: bool) {
    if urgent {
        URGENT_CHUNKS.lock().unwrap().push_back(chunk);
    } else {
        PENDING_CHUNKS.lock().unwrap().push_back(chunk);
    }
}

/// Up to `urgent` of the urgent chunks, then up to `normal` of the others, oldest first.
pub fn take_chunks(urgent: usize, normal: usize) -> Vec<[i32; 2]> {
    let mut taken: Vec<[i32; 2]> = {
        let mut queue = URGENT_CHUNKS.lock().unwrap();
        let n = urgent.min(queue.len());
        queue.drain(..n).collect()
    };
    let mut queue = PENDING_CHUNKS.lock().unwrap();
    let n = normal.min(queue.len());
    taken.extend(queue.drain(..n));
    taken
}

pub fn clear_chunks() {
    PENDING_CHUNKS.lock().unwrap().clear();
    URGENT_CHUNKS.lock().unwrap().clear();
    RECLEAR.lock().unwrap().clear();
    crate::structures::clear_arrived();
    *TICK.lock().unwrap() = 0;
    set_spawn_to_surface(false);
}

/// Counters `/ringworld debug` reports, to see where the ring pass stops.
pub mod debug {
    use super::*;

    pub static CHUNK_EVENTS: AtomicU64 = AtomicU64::new(0);
    pub static NEW_OVERWORLD_CHUNKS: AtomicU64 = AtomicU64::new(0);
    pub static QUEUED: AtomicU64 = AtomicU64::new(0);
    pub static PROCESSED: AtomicU64 = AtomicU64::new(0);
    pub static EDITS_OK: AtomicU64 = AtomicU64::new(0);
    pub static BLOCKS_CHANGED: AtomicU64 = AtomicU64::new(0);
    pub static EDIT_ERRORS: AtomicU64 = AtomicU64::new(0);
    pub static SPAWN_HOOK: AtomicU64 = AtomicU64::new(0);
    static LAST_ERROR: Mutex<String> = Mutex::new(String::new());
    static DIMENSIONS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    static SPAWN: Mutex<Option<[i32; 3]>> = Mutex::new(None);
    /// What the generator made of the world last opened (`generator::ring_final_density`).
    static GENERATOR: Mutex<String> = Mutex::new(String::new());

    pub fn set_generator(message: String) {
        *GENERATOR.lock().unwrap() = message;
    }
    pub fn generator() -> String {
        GENERATOR.lock().unwrap().clone()
    }

    /// What the biome belt made of the world last opened (`generator::ring_belt`).
    static BELT: Mutex<String> = Mutex::new(String::new());

    pub fn set_belt(message: String) {
        *BELT.lock().unwrap() = message;
    }
    pub fn belt() -> String {
        BELT.lock().unwrap().clone()
    }

    pub fn bump(counter: &AtomicU64, by: u64) {
        counter.fetch_add(by, Ordering::Relaxed);
    }
    pub fn get(counter: &AtomicU64) -> u64 {
        counter.load(Ordering::Relaxed)
    }
    pub fn error(message: String) {
        bump(&EDIT_ERRORS, 1);
        *LAST_ERROR.lock().unwrap() = message;
    }
    pub fn last_error() -> String {
        LAST_ERROR.lock().unwrap().clone()
    }
    pub fn dimension(name: &str) {
        let mut seen = DIMENSIONS.lock().unwrap();
        if seen.len() < 16 {
            seen.insert(name.to_owned());
        }
    }
    pub fn dimensions() -> Vec<String> {
        DIMENSIONS.lock().unwrap().iter().cloned().collect()
    }
    pub fn set_spawn(position: [i32; 3]) {
        *SPAWN.lock().unwrap() = Some(position);
    }
    pub fn spawn() -> Option<[i32; 3]> {
        *SPAWN.lock().unwrap()
    }
    pub fn reset() {
        for c in [
            &CHUNK_EVENTS,
            &NEW_OVERWORLD_CHUNKS,
            &QUEUED,
            &PROCESSED,
            &EDITS_OK,
            &BLOCKS_CHANGED,
            &EDIT_ERRORS,
            &SPAWN_HOOK,
        ] {
            c.store(0, Ordering::Relaxed);
        }
        LAST_ERROR.lock().unwrap().clear();
        DIMENSIONS.lock().unwrap().clear();
        *SPAWN.lock().unwrap() = None;
    }
}

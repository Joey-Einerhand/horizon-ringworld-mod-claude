//! The options screen's seed preview (TODO.md §4.2): the ring a new world with this seed and these
//! options would be, drawn like the Atlas. No world or chunk is made: the game crate's
//! `seed-preview` module registers a builder (`set_builder`) that puts a generator together from the
//! worldgen overrides `generator::preview_entries` gives, and worker threads sample its surface at
//! coarse cells, structures left out.

use super::options::RingOptions;
use crate::atlas::map::{Cell, Grid, Sampler, Terrain};
use crate::atlas::view::Ring;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Makes a sampler for one thread.
pub type SamplerFactory = Arc<dyn Fn() -> Sampler + Send + Sync>;
/// Puts a generator together over worldgen overrides (`(bundle, id, json)`) for a seed.
pub type Builder =
    Arc<dyn Fn(&[(String, String, String)], i64) -> Result<SamplerFactory, String> + Send + Sync>;

/// The finest cell, in blocks; coarser on rings with more cells than `MAX_CELLS`.
const CELL: i32 = 16;
const MAX_CELLS: i32 = 40_000;

static BUILDER: Mutex<Option<(Builder, PathBuf)>> = Mutex::new(None);

/// The game crate's builder, and the game's resources (the worldgen bundle under them).
pub fn set_builder(builder: Builder, resources: PathBuf) {
    *BUILDER.lock().unwrap() = Some((builder, resources));
}

pub fn has_builder() -> bool {
    BUILDER.lock().unwrap().is_some()
}

/// The seed box's text, and the stand-in seed previewed while the box is empty.
static SEED: Mutex<(String, Option<i64>)> = Mutex::new((String::new(), None));

/// The title tells the text in Create New World's seed box, each frame the screen is open.
pub fn set_seed_text(text: &str) {
    let mut seed = SEED.lock().unwrap();
    if seed.0 != text {
        seed.0 = text.to_owned();
    }
}

/// A seed for the title to type into the seed box (taken once): the stand-in, when the player
/// chose to use it.
static TO_WRITE: Mutex<Option<String>> = Mutex::new(None);

/// Types the stand-in seed into the seed box, so the world made is the one previewed.
pub fn use_stand_in() {
    let (seed, stand_in) = seed();
    if stand_in {
        *TO_WRITE.lock().unwrap() = Some(seed.to_string());
    }
}

/// The seed `use_stand_in` chose, for the title to type in.
pub fn take_seed_to_write() -> Option<String> {
    TO_WRITE.lock().unwrap().take()
}

/// The seed to preview, and whether it is a stand-in: the box's number, or the hash of its text
/// (`WorldOptions.parseSeed`). An empty box leaves the world a random seed of its own, so the
/// preview shows a random stand-in (the same one until Create New World closes) and the box is
/// left alone.
pub fn seed() -> (i64, bool) {
    let mut seed = SEED.lock().unwrap();
    if let Some(v) = parse_seed(&seed.0) {
        return (v, false);
    }
    (*seed.1.get_or_insert_with(random_seed), true)
}

pub fn parse_seed(text: &str) -> Option<i64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    Some(t.parse::<i64>().unwrap_or_else(|_| {
        i64::from(t.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c))))
    }))
}

fn random_seed() -> i64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    h.finish() as i64
}

/// What the preview shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Nothing asked for yet.
    Idle,
    /// Putting the generator together.
    Building,
    /// Sampling: cells done of all.
    Sampling(usize, usize),
    Ready,
    Failed(String),
}

struct Job {
    key: String,
    seed: i64,
    ring: Ring,
    grid: Arc<Mutex<Grid>>,
    done: Arc<AtomicUsize>,
    total: usize,
    sampling: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    error: Arc<Mutex<Option<String>>>,
    cancel: Arc<AtomicBool>,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
/// Bumped when a job finishes, so the screen draws its faces again.
static VERSION: AtomicU64 = AtomicU64::new(0);

pub fn version() -> u64 {
    VERSION.load(Ordering::Relaxed)
}

/// What decides the terrain: the seed and every option but the structures (left out of the
/// preview).
fn key(seed: i64, opts: &RingOptions) -> String {
    let mut o = opts.clone();
    o.structures.clear();
    format!("{seed}\n{}", o.encode())
}

/// The cell for a ring `circumference` long and `width` wide: `CELL`, doubled until the grid has
/// at most `MAX_CELLS` cells.
pub fn cell_for(circumference: i32, width: i32) -> i32 {
    let mut cell = CELL;
    while (circumference / cell) * ((width + cell - 1) / cell) > MAX_CELLS {
        cell *= 2;
    }
    cell
}

/// Starts sampling the ring for `seed` and `opts`, unless that is what the preview holds or works
/// on already. A job for anything else stops.
pub fn want(seed: i64, opts: &RingOptions) {
    let key = key(seed, opts);
    let mut job = JOB.lock().unwrap();
    if job.as_ref().is_some_and(|j| j.key == key) {
        return;
    }
    if let Some(old) = job.take() {
        old.cancel.store(true, Ordering::Relaxed);
    }
    let error = Arc::new(Mutex::new(None));
    let ring = match crate::generator::settings_for(opts) {
        Ok(settings) => {
            let shape = crate::generator::Shape::of(&settings);
            Ring {
                circumference: settings.circumference as f32,
                min_z: shape.min_z as f32,
                max_z: shape.max_z as f32,
                thickness: shape.thickness as f32,
                wall_top: shape.wall_top as f32,
            }
        }
        Err(e) => {
            *error.lock().unwrap() = Some(e);
            Ring { circumference: 1.0, min_z: 0.0, max_z: 0.0, thickness: 0.0, wall_top: 0.0 }
        }
    };
    let width = (ring.max_z - ring.min_z + 1.0) as i32;
    let cell = cell_for(ring.circumference as i32, width);
    let columns = (ring.circumference as i32 / cell).max(1);
    let rows = ((width + cell - 1) / cell).max(1);
    let grid = Grid {
        cell,
        columns,
        rows,
        min_z: ring.min_z as i32,
        cells: vec![Cell { height: 64, rgb: 0x7FB238 }; (columns * rows) as usize],
        have: Vec::new(),
    };
    let new = Job {
        key,
        seed,
        ring,
        grid: Arc::new(Mutex::new(grid)),
        done: Arc::new(AtomicUsize::new(0)),
        total: (columns * rows) as usize,
        sampling: Arc::new(AtomicBool::new(false)),
        finished: Arc::new(AtomicBool::new(false)),
        error,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    if new.error.lock().unwrap().is_none() {
        start(&new, opts.clone());
    }
    *job = Some(new);
}

fn start(job: &Job, opts: RingOptions) {
    let builder = BUILDER.lock().unwrap().clone();
    let (grid, done, sampling, finished, error, cancel) = (
        job.grid.clone(),
        job.done.clone(),
        job.sampling.clone(),
        job.finished.clone(),
        job.error.clone(),
        job.cancel.clone(),
    );
    let seed = job.seed;
    let spawned = std::thread::Builder::new().name("ringworld-seed-preview".into()).spawn(move || {
        let fail = |e: String| {
            eprintln!("ringworld: seed preview failed: {e}");
            *error.lock().unwrap() = Some(e);
            VERSION.fetch_add(1, Ordering::Relaxed);
        };
        let Some((builder, resources)) = builder else {
            return fail("the game offers no generator to sample".to_owned());
        };
        let started = std::time::Instant::now();
        let factory = match crate::generator::preview_entries(&resources, &opts, seed) {
            Ok((_, noise, entries)) => {
                match crate::generator::with_preview_noise(noise, || builder(&entries, seed)) {
                    Ok(f) => f,
                    Err(e) => return fail(e),
                }
            }
            Err(e) => return fail(e),
        };
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let built = started.elapsed();
        sampling.store(true, Ordering::Relaxed);
        let (cell, columns, rows, min_z) = {
            let g = grid.lock().unwrap();
            (g.cell, g.columns, g.rows, g.min_z)
        };
        let next = Arc::new(AtomicUsize::new(0));
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1)).clamp(1, 8);
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                let (factory, grid, done, cancel, next) =
                    (factory.clone(), grid.clone(), done.clone(), cancel.clone(), next.clone());
                std::thread::spawn(move || {
                    let mut sampler = factory();
                    let mut column = Vec::with_capacity(rows as usize);
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed) as i32;
                        if i >= columns || cancel.load(Ordering::Relaxed) {
                            break;
                        }
                        column.clear();
                        for j in 0..rows {
                            let x = i * cell + cell / 2;
                            let z = min_z + j * cell + cell / 2;
                            column.push(sampler(x, z).unwrap_or(Cell { height: 64, rgb: 0x7FB238 }));
                        }
                        let first = (i * rows) as usize;
                        grid.lock().unwrap().cells[first..first + rows as usize].copy_from_slice(&column);
                        done.fetch_add(rows as usize, Ordering::Relaxed);
                    }
                })
            })
            .collect();
        for w in workers {
            let _ = w.join();
        }
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        eprintln!(
            "ringworld: seed preview of {seed}: generator in {:.1} s, {} cells of {cell} blocks in {:.1} s",
            built.as_secs_f32(),
            columns * rows,
            (started.elapsed() - built).as_secs_f32()
        );
        finished.store(true, Ordering::Relaxed);
        VERSION.fetch_add(1, Ordering::Relaxed);
    });
    if let Err(e) = spawned {
        *job.error.lock().unwrap() = Some(e.to_string());
    }
}

pub fn status() -> Status {
    let job = JOB.lock().unwrap();
    let Some(j) = job.as_ref() else {
        return Status::Idle;
    };
    if let Some(e) = j.error.lock().unwrap().clone() {
        return Status::Failed(e);
    }
    if j.finished.load(Ordering::Relaxed) {
        Status::Ready
    } else if j.sampling.load(Ordering::Relaxed) {
        Status::Sampling(j.done.load(Ordering::Relaxed), j.total)
    } else {
        Status::Building
    }
}

/// The finished preview: the ring, its terrain, and the seed it shows.
pub fn ready() -> Option<(Ring, Terrain, i64)> {
    let job = JOB.lock().unwrap();
    let j = job.as_ref().filter(|j| j.finished.load(Ordering::Relaxed))?;
    let grid = j.grid.lock().unwrap().clone();
    Some((j.ring, Terrain::of_grid(grid), j.seed))
}

/// Stops a job still at work, keeping a finished one (the options screen closed).
pub fn stop_unfinished() {
    let mut job = JOB.lock().unwrap();
    if job.as_ref().is_some_and(|j| !j.finished.load(Ordering::Relaxed)) {
        if let Some(old) = job.take() {
            old.cancel.store(true, Ordering::Relaxed);
        }
    }
}

/// Stops the job, if any, and forgets the stand-in seed (Create New World closed).
pub fn stop() {
    SEED.lock().unwrap().1 = None;
    if let Some(old) = JOB.lock().unwrap().take() {
        old.cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_parse_like_the_game() {
        assert_eq!(parse_seed(" 97 "), Some(97));
        assert_eq!(parse_seed(""), None);
        // "hello".hashCode()
        assert_eq!(parse_seed("hello"), Some(99_162_322));
    }

    #[test]
    fn big_rings_get_coarser_cells() {
        assert_eq!(cell_for(16384, 256), 16);
        assert!(cell_for(24320 * 4, 768) > 16);
        let c = cell_for(24320 * 4, 768);
        assert!((24320 * 4 / c) * (768 / c) <= MAX_CELLS);
    }

    #[test]
    fn structures_do_not_change_the_key() {
        let mut o = RingOptions::default();
        let k = key(1, &o);
        o.set_structure("minecraft:igloo", super::super::options::Tri::Never);
        assert_eq!(key(1, &o), k);
        o.set_biome("minecraft:desert", super::super::options::Tri::Never);
        assert_ne!(key(1, &o), k);
        assert_ne!(key(2, &RingOptions::default()), k);
    }
}

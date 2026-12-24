//! The Atlas map's data: the ring's measures and a low-resolution grid of the band, a top height
//! and a colour per cell, the whole ring at once (nothing waits to be explored).
//!
//! The server samples the grid with the far-terrain sampler the game crate registers here
//! (`set_sampler`, from the `far-terrain` native module): saved chunks first, so player builds
//! show, the generator elsewhere. Clients get it in tiles (`net`).

use super::view::Ring;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Blocks per map cell along each axis.
pub const CELL: i32 = 8;

/// One sampled cell: its top block's height and its map colour (RGB).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Cell {
    pub height: i16,
    pub rgb: u32,
}

/// Samples a column's top: the far-terrain sampler, made for one thread.
pub type Sampler = Box<dyn FnMut(i32, i32) -> Option<Cell>>;
/// Makes samplers.
pub type SamplerFactory = Arc<dyn Fn() -> Sampler + Send + Sync>;

static SAMPLER: RwLock<Option<SamplerFactory>> = RwLock::new(None);

/// The game crate's far-terrain module registers its sampler here.
pub fn set_sampler(factory: SamplerFactory) {
    *SAMPLER.write().unwrap() = Some(factory);
}

/// The world closed: its land is not the next one's.
pub fn clear_sampler() {
    *SAMPLER.write().unwrap() = None;
}

pub fn sampler_ready() -> bool {
    SAMPLER.read().unwrap().is_some()
}

pub fn sampler() -> Option<Sampler> {
    SAMPLER.read().unwrap().as_ref().map(|f| f())
}

/// A column's map cell: its top block's `MapColor` id and colour (`base`, the game's map colour of
/// that id), the biome's grass, foliage and water colours, and the water's level when it stands
/// over the top. Grass and leaves take their biome's colours and water its biome's water colour,
/// darker the deeper it is, so biomes and oceans tell apart on the map.
pub fn cell_of(height: i32, map_id: u8, base: u32, tint: (u32, u32, u32), water: Option<i32>) -> Cell {
    /// `MapColor` ids: grass blocks, plants (leaves and the like), water.
    const GRASS: u8 = 1;
    const PLANT: u8 = 7;
    const WATER: u8 = 12;
    fn scale(rgb: u32, f: f32) -> u32 {
        let c = |s: u32| ((((rgb >> s) & 0xFF) as f32 * f).clamp(0.0, 255.0) as u32) << s;
        c(16) | c(8) | c(0)
    }
    let (grass, foliage, water_rgb) = tint;
    let mut top = height - 1;
    let mut rgb = match map_id {
        GRASS => scale(grass, 0.86),
        PLANT => scale(foliage, 0.8),
        WATER => water_rgb,
        _ => base,
    };
    if let Some(level) = water
        && level > height
    {
        let depth = (level - height) as f32;
        rgb = scale(water_rgb, 1.05 - (depth / 40.0).min(1.0) * 0.5);
        top = level - 1;
    }
    if rgb == 0 {
        rgb = 0x707070;
    }
    Cell { height: top as i16, rgb }
}

/// The band's cells, `columns` along X by `rows` across Z from `min_z`.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub cell: i32,
    pub columns: i32,
    pub rows: i32,
    pub min_z: i32,
    pub cells: Vec<Cell>,
    /// Which tiles (`TILE_COLUMNS` columns each) have arrived.
    pub have: Vec<bool>,
}

/// Columns per tile sent to a client.
pub const TILE_COLUMNS: i32 = 32;

impl Grid {
    pub fn new(ring: &Ring) -> Self {
        let columns = (ring.circumference as i32 / CELL).max(1);
        let rows = ((ring.max_z - ring.min_z + 1.0) as i32 + CELL - 1) / CELL;
        let tiles = (columns + TILE_COLUMNS - 1) / TILE_COLUMNS;
        Self {
            cell: CELL,
            columns,
            rows,
            min_z: ring.min_z as i32,
            cells: vec![Cell { height: 64, rgb: 0x7FB238 }; (columns * rows) as usize],
            have: vec![false; tiles as usize],
        }
    }
    fn index(&self, x: f32, z: f32) -> usize {
        let i = ((x / self.cell as f32).floor() as i32).rem_euclid(self.columns);
        let j = (((z - self.min_z as f32) / self.cell as f32).floor() as i32).clamp(0, self.rows - 1);
        (i * self.rows + j) as usize
    }
    pub fn height_at(&self, x: f32, z: f32) -> i16 {
        self.cells[self.index(x, z)].height
    }
    pub fn colour_at(&self, x: f32, z: f32) -> u32 {
        0xFF00_0000 | self.cells[self.index(x, z)].rgb
    }
    pub fn tiles(&self) -> i32 {
        self.have.len() as i32
    }
    /// Tile `tile`'s cells, column by column.
    pub fn tile(&self, tile: i32) -> Vec<Cell> {
        let first = (tile * TILE_COLUMNS) as usize * self.rows as usize;
        let last = (((tile + 1) * TILE_COLUMNS).min(self.columns)) as usize * self.rows as usize;
        self.cells[first..last].to_vec()
    }
    pub fn set_tile(&mut self, tile: i32, cells: &[Cell]) {
        let first = (tile * TILE_COLUMNS) as usize * self.rows as usize;
        let n = cells.len().min(self.cells.len().saturating_sub(first));
        self.cells[first..first + n].copy_from_slice(&cells[..n]);
        if let Some(h) = self.have.get_mut(tile as usize) {
            *h = true;
        }
    }
}

/// A grid of `cell`-block cells over the ring: its columns, rows and tiles.
pub fn layout(ring: &Ring, cell: i32) -> (i32, i32, i32) {
    let columns = (ring.circumference as i32 / cell).max(1);
    let rows = ((ring.max_z - ring.min_z + 1.0) as i32 + cell - 1) / cell;
    (columns, rows, (columns + TILE_COLUMNS - 1) / TILE_COLUMNS)
}

/// Samples tile `tile` of a ring's grid: each cell's middle column.
pub fn sample_tile(ring: &Ring, tile: i32, sampler: &mut Sampler) -> Vec<Cell> {
    sample_tile_at(ring, CELL, tile, sampler)
}

/// Samples tile `tile` of the ring's `cell`-block grid.
pub fn sample_tile_at(ring: &Ring, cell: i32, tile: i32, sampler: &mut Sampler) -> Vec<Cell> {
    let (columns, grid_rows, _) = layout(ring, cell);
    let mut out = Vec::new();
    for i in tile * TILE_COLUMNS..((tile + 1) * TILE_COLUMNS).min(columns) {
        for j in 0..grid_rows {
            let x = i * cell + cell / 2;
            let z = ring.min_z as i32 + j * cell + cell / 2;
            out.push(sampler(x, z).unwrap_or(Cell {
                height: 64,
                rgb: 0x7FB238,
            }));
        }
    }
    out
}

/// Bumped whenever what the client knows of the map changes, so the screen redraws.
static VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn changed() {
    VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

pub fn version() -> u64 {
    VERSION.load(std::sync::atomic::Ordering::Relaxed)
}

/// The finer cell sizes the Atlas can ask for, beyond the grid's `CELL`.
pub const DETAIL_CELLS: [i32; 3] = [4, 2, 1];

/// A finer grid of the ring, tile by tile as they arrive (only what was asked for).
struct Detail {
    cell: i32,
    columns: i32,
    rows: i32,
    tiles: HashMap<i32, (Instant, Arc<Vec<Cell>>)>,
    /// Asked for and not arrived yet, with when.
    pending: HashMap<i32, Instant>,
}

/// What this client knows of the ring: its measures (from the server), the grid so far and the
/// finer tiles it asked for.
struct Known {
    ring: Option<Ring>,
    grid: Option<Grid>,
    details: Vec<Detail>,
    /// Finer tiles to ask the server for, `(cell, tile)`.
    asks: Vec<(i32, i32)>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known {
    ring: None,
    grid: None,
    details: Vec::new(),
    asks: Vec::new(),
});

/// Tiles asked for at once, at most; an answer not come in this long is asked again.
const MAX_PENDING: usize = 48;
const PENDING_TIMEOUT: Duration = Duration::from_secs(20);
/// Finer tiles older than this are asked for again when the screen opens, so builds show.
const DETAIL_FRESH: Duration = Duration::from_secs(120);

/// The terrain to draw: the finest tiles that arrived at or coarser than the wanted cell, the
/// grid where none did.
pub struct Terrain {
    pub grid: Option<Grid>,
    /// Finest first: `(cell, columns, rows, tiles)`.
    levels: Vec<(i32, i32, i32, HashMap<i32, Arc<Vec<Cell>>>)>,
    /// The finest cell any level here has.
    pub cell: i32,
}

impl Terrain {
    /// One grid alone: the seed preview's.
    pub fn of_grid(grid: Grid) -> Self {
        Self { cell: grid.cell, grid: Some(grid), levels: Vec::new() }
    }
    fn lookup(&self, x: f32, z: f32) -> Option<Cell> {
        let min_z = self.grid.as_ref().map(|g| g.min_z)?;
        for (cell, columns, rows, tiles) in &self.levels {
            let i = ((x / *cell as f32).floor() as i32).rem_euclid(*columns);
            let j = (((z - min_z as f32) / *cell as f32).floor() as i32).clamp(0, rows - 1);
            if let Some(t) = tiles.get(&(i / TILE_COLUMNS)) {
                let k = ((i % TILE_COLUMNS) * rows + j) as usize;
                if let Some(c) = t.get(k) {
                    return Some(*c);
                }
            }
        }
        None
    }
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        match self.lookup(x, z) {
            Some(c) => c.height as f32,
            None => self.grid.as_ref().map_or(64.0, |g| g.height_at(x, z) as f32),
        }
    }
    pub fn colour_at(&self, x: f32, z: f32) -> u32 {
        match self.lookup(x, z) {
            Some(c) => 0xFF00_0000 | c.rgb,
            None => self.grid.as_ref().map_or(0xFF7FB238, |g| g.colour_at(x, z)),
        }
    }
}

/// The terrain down to `cell` blocks a cell (finer tiles where they arrived).
pub fn terrain(cell: i32) -> Terrain {
    let known = KNOWN.lock().unwrap();
    let mut levels: Vec<_> = known
        .details
        .iter()
        .filter(|d| d.cell >= cell && d.cell < CELL)
        .map(|d| {
            let tiles: HashMap<i32, Arc<Vec<Cell>>> =
                d.tiles.iter().map(|(k, (_, t))| (*k, t.clone())).collect();
            (d.cell, d.columns, d.rows, tiles)
        })
        .collect();
    levels.sort_by_key(|l| l.0);
    let finest = levels.iter().find(|l| !l.3.is_empty()).map_or(CELL, |l| l.0);
    Terrain {
        grid: known.grid.clone(),
        levels,
        cell: finest,
    }
}

/// Ask for `cell`-block tiles `tiles` (most wanted first) that haven't come and aren't on their
/// way, up to the limit of tiles asked for at once.
pub fn want(cell: i32, tiles: &[i32]) {
    if cell >= CELL {
        return;
    }
    let mut known = KNOWN.lock().unwrap();
    let Some(ring) = known.ring else { return };
    let now = Instant::now();
    let pending: usize = known
        .details
        .iter_mut()
        .map(|d| {
            d.pending.retain(|_, t| now.duration_since(*t) < PENDING_TIMEOUT);
            d.pending.len()
        })
        .sum();
    let mut room = MAX_PENDING.saturating_sub(pending);
    if room == 0 {
        return;
    }
    let k = match known.details.iter().position(|d| d.cell == cell) {
        Some(k) => k,
        None => {
            let (columns, rows, _) = layout(&ring, cell);
            known.details.push(Detail {
                cell,
                columns,
                rows,
                tiles: HashMap::new(),
                pending: HashMap::new(),
            });
            known.details.len() - 1
        }
    };
    let mut asks = Vec::new();
    let d = &mut known.details[k];
    for &t in tiles {
        if room == 0 {
            break;
        }
        if d.tiles.contains_key(&t) || d.pending.contains_key(&t) {
            continue;
        }
        d.pending.insert(t, now);
        asks.push((cell, t));
        room -= 1;
    }
    known.asks.extend(asks);
}

/// The finer tiles to ask the server for now.
pub fn take_asks() -> Vec<(i32, i32)> {
    std::mem::take(&mut KNOWN.lock().unwrap().asks)
}

/// A finer tile arrived.
pub fn receive_detail(cell: i32, tile: i32, cells: Vec<Cell>) {
    let mut known = KNOWN.lock().unwrap();
    if let Some(d) = known.details.iter_mut().find(|d| d.cell == cell) {
        d.pending.remove(&tile);
        d.tiles.insert(tile, (Instant::now(), Arc::new(cells)));
    }
    changed();
}

/// The screen opened: forget finer tiles old enough that the ground may have changed.
pub fn refresh_details() {
    let now = Instant::now();
    for d in KNOWN.lock().unwrap().details.iter_mut() {
        d.tiles.retain(|_, (t, _)| now.duration_since(*t) < DETAIL_FRESH);
    }
    changed();
}

pub fn ring() -> Option<Ring> {
    KNOWN.lock().unwrap().ring
}

pub fn grid() -> Option<Grid> {
    KNOWN.lock().unwrap().grid.clone()
}

/// The height of the grid at (`x`, `z`), once its tile has arrived; `None` outside the band.
pub fn ground(x: f32, z: f32) -> Option<f32> {
    let known = KNOWN.lock().unwrap();
    let (ring, grid) = (known.ring?, known.grid.as_ref()?);
    let tile = (x.rem_euclid(ring.circumference) as i32 / grid.cell / TILE_COLUMNS) as usize;
    let there = (ring.min_z..=ring.max_z).contains(&z) && grid.have.get(tile) == Some(&true);
    there.then(|| f32::from(grid.height_at(x, z)))
}

/// The server told this client the ring's measures.
pub fn set_ring(ring: Option<Ring>) {
    let mut known = KNOWN.lock().unwrap();
    if known.ring != ring {
        known.grid = ring.as_ref().map(Grid::new);
        known.details.clear();
        known.asks.clear();
    }
    known.ring = ring;
    changed();
}

/// A tile arrived.
pub fn receive_tile(tile: i32, cells: &[Cell]) {
    if let Some(grid) = KNOWN.lock().unwrap().grid.as_mut() {
        grid.set_tile(tile, cells);
    }
    changed();
}

/// Tiles not yet arrived.
pub fn missing_tiles() -> Vec<i32> {
    KNOWN
        .lock()
        .unwrap()
        .grid
        .as_ref()
        .map(|g| (0..g.tiles()).filter(|t| !g.have[*t as usize]).collect())
        .unwrap_or_default()
}

/// Forget the world (left it).
pub fn clear() {
    let mut known = KNOWN.lock().unwrap();
    known.ring = None;
    known.grid = None;
    known.details.clear();
    known.asks.clear();
}

/// The ring's measures as the server knows them (its generator's ring).
pub fn server_ring() -> Option<Ring> {
    crate::generator::far_ring_measures().map(|(c, min_z, max_z, thickness, wall_top)| Ring {
        circumference: c as f32,
        min_z: min_z as f32,
        max_z: max_z as f32,
        thickness: thickness as f32,
        wall_top: wall_top as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_the_grid_and_land_where_they_came_from() {
        let ring = Ring {
            circumference: 16384.0,
            min_z: -128.0,
            max_z: 127.0,
            thickness: 22.0,
            wall_top: 149.0,
        };
        let mut grid = Grid::new(&ring);
        assert_eq!((grid.columns, grid.rows), (2048, 32));
        assert_eq!(grid.tiles(), 64);
        let cells = vec![Cell { height: 99, rgb: 1 }; (TILE_COLUMNS * 32) as usize];
        grid.set_tile(3, &cells);
        assert_eq!(grid.height_at((3 * TILE_COLUMNS * CELL) as f32 + 1.0, -128.0), 99);
        assert_eq!(grid.height_at((3 * TILE_COLUMNS * CELL) as f32 - 1.0, -128.0), 64);
        assert_eq!(grid.tile(3), cells);
        // Past the seam wraps.
        assert_eq!(grid.height_at(16384.0 + (3 * TILE_COLUMNS * CELL) as f32, 0.0), 99);
    }
}

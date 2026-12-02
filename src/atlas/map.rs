//! The Atlas map's data: the ring's measures and a low-resolution grid of the band, a top height
//! and a colour per cell, the whole ring at once (nothing waits to be explored).
//!
//! The server samples the grid with the far-terrain sampler the game crate registers here
//! (`set_sampler`, from the `far-terrain` native module): saved chunks first, so player builds
//! show, the generator elsewhere. Clients get it in tiles (`net`).

use super::view::Ring;
use std::sync::{Arc, Mutex, RwLock};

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

pub fn sampler_ready() -> bool {
    SAMPLER.read().unwrap().is_some()
}

pub fn sampler() -> Option<Sampler> {
    SAMPLER.read().unwrap().as_ref().map(|f| f())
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

/// Samples tile `tile` of a ring's grid: each cell's middle column.
pub fn sample_tile(ring: &Ring, tile: i32, sampler: &mut Sampler) -> Vec<Cell> {
    let grid_rows = ((ring.max_z - ring.min_z + 1.0) as i32 + CELL - 1) / CELL;
    let columns = (ring.circumference as i32 / CELL).max(1);
    let mut out = Vec::new();
    for i in tile * TILE_COLUMNS..((tile + 1) * TILE_COLUMNS).min(columns) {
        for j in 0..grid_rows {
            let x = i * CELL + CELL / 2;
            let z = ring.min_z as i32 + j * CELL + CELL / 2;
            out.push(sampler(x, z).unwrap_or(Cell {
                height: 64,
                rgb: 0x7FB238,
            }));
        }
    }
    out
}

/// What this client knows of the ring: its measures (from the server) and the grid so far.
struct Known {
    ring: Option<Ring>,
    grid: Option<Grid>,
}

static KNOWN: Mutex<Known> = Mutex::new(Known {
    ring: None,
    grid: None,
});

pub fn ring() -> Option<Ring> {
    KNOWN.lock().unwrap().ring
}

pub fn grid() -> Option<Grid> {
    KNOWN.lock().unwrap().grid.clone()
}

/// The server told this client the ring's measures.
pub fn set_ring(ring: Option<Ring>) {
    let mut known = KNOWN.lock().unwrap();
    if known.ring != ring {
        known.grid = ring.as_ref().map(Grid::new);
    }
    known.ring = ring;
}

/// A tile arrived.
pub fn receive_tile(tile: i32, cells: &[Cell]) {
    if let Some(grid) = KNOWN.lock().unwrap().grid.as_mut() {
        grid.set_tile(tile, cells);
    }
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

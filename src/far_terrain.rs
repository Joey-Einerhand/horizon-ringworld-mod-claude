// The ring's far terrain: a support module the launcher compiles into the game crate beside
// `game::levels` (horizon-mod.toml, `[[native.module]] far-terrain`). It wraps the Overworld's
// far-terrain source so each column the sampler gives passes `generator::far_column`: a wall up to
// the wall top on the rims, the generator's own inside, and outside the band void, or what the save
// has where players built (`ring::builds`).
//
// Every request goes to the stored lap here (`ring::laps`). The engine means to do that
// (`Streaming::lod_source`, the chunk alias), but a level that opens with its alias never hands it to
// far terrain, so past the seam it drew the generator's land without anything players built. Narrow
// far cells it samples at a density step on its own (`lod_grid`).

use horizon_client::{
    lod::{Column, Span, Surface},
    streaming::{LodDetail, LodSampler, LodSource},
};
use horizon_world::registry::{BlockRegistry, BlockStateId};
use mod_ringworld::generator::{
    Far, far_cell_z, far_column, far_outside, far_outside_row, far_wall_blocks, far_wall_runs,
    ring_circumference,
};
use mod_ringworld::ring::builds::{Builds, Saved};
use mod_ringworld::ring::laps::{Laps, stored};
use horizon_client::save::{SaveDir, far_changes::Changed};
use horizon_core::nbt::Tag;
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// The wall's blocks with their states, found once the ring is known (empty: not a ring, or no wall
/// block the game knows).
type Blocks = Arc<OnceLock<Vec<(&'static str, BlockStateId)>>>;

/// The source last wrapped and the save of the level it is of. Neither is held here: whoever draws
/// or serves the terrain holds the source, and it goes with them.
static KEPT: Mutex<Option<(Weak<SaveDir>, Weak<RingSource>)>> = Mutex::new(None);

/// The wrapped source of the level saved in `save`, while anyone still uses it.
pub fn kept(save: &Arc<SaveDir>) -> Option<Arc<dyn LodSource>> {
    let kept = KEPT.lock().unwrap();
    let (of, source) = kept.as_ref()?;
    let same = std::ptr::eq(of.as_ptr(), Arc::as_ptr(save));
    Some(source.upgrade().filter(|_| same)? as Arc<dyn LodSource>)
}

/// Always wrapped: a new world's window asks for its far terrain before the world knows it is a ring,
/// and a source left unwrapped then drew the generator's raw rims (stone pillars with grass on top)
/// for the whole session. The blocks are looked up on first use instead.
pub fn wrap(
    source: Arc<dyn LodSource>,
    save: &Arc<SaveDir>,
    registry: &'static BlockRegistry,
    map_ids: Vec<u8>,
    tints: Vec<(u32, u32, u32)>,
) -> Arc<dyn LodSource> {
    let wrapped: Arc<RingSource> = Arc::new(RingSource {
        inner: source,
        registry,
        blocks: Arc::default(),
        builds: Arc::new(Outside { save: Arc::downgrade(save), index: Builds::default() }),
    });
    *KEPT.lock().unwrap() = Some((Arc::downgrade(save), Arc::downgrade(&wrapped)));
    register_map_sampler(wrapped.clone(), Arc::new(map_ids), Arc::new(tints));
    wrapped
}

/// The Atlas map samples the ring through the same source: each column's top and its colour
/// (`atlas::map::cell_of`).
fn register_map_sampler(source: Arc<RingSource>, map_ids: Arc<Vec<u8>>, tints: Arc<Vec<(u32, u32, u32)>>) {
    mod_ringworld::atlas::map::set_sampler(Arc::new(move || {
        let mut sampler = source.clone().sampler();
        let (map_ids, tints) = (map_ids.clone(), tints.clone());
        Box::new(move |x, z| {
            let surface = sampler.column(x, z).surface?;
            Some(map_cell(&map_ids, &tints, surface.height, surface.state.0 as usize, surface.biome as usize, surface.water.map(|w| w.0)))
        })
    }));
}

/// A column's Atlas cell from its top block state, biome and water level.
pub fn map_cell(
    map_ids: &[u8],
    tints: &[(u32, u32, u32)],
    height: i32,
    state: usize,
    biome: usize,
    water: Option<i32>,
) -> mod_ringworld::atlas::map::Cell {
    let tint = tints.get(biome).copied().unwrap_or((0x7FB238, 0x48B518, 0x3F76E4));
    let id = map_ids.get(state).copied().unwrap_or(0);
    let base = horizon_client::blocks::MAP_COLORS.get(id as usize).copied().unwrap_or(0);
    mod_ringworld::atlas::map::cell_of(height, id, base, tint, water)
}

/// Which way a far column came, for the `RINGWORLD_FAR_DEBUG` tint.
#[derive(Clone, Copy)]
enum Way {
    /// A tile's samples (`grid`).
    Grid,
    /// A generated chunk's detail (`drain_details`).
    Detail,
    /// One column (`column`, `reduced_column`, `sample`).
    Column,
}

/// `RINGWORLD_FAR_DEBUG=1`: rim columns are drawn in one block per way they came (emerald from
/// tile samples, gold from generated detail, lapis from single columns), to tell which one a far
/// wall shows. A rim drawn otherwise did not come through here.
fn debug_tint(way: Way) -> Option<&'static str> {
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("RINGWORLD_FAR_DEBUG").is_some_and(|v| v != "0")) {
        return None;
    }
    Some(match way {
        Way::Grid => "minecraft:emerald_block",
        Way::Detail => "minecraft:gold_block",
        Way::Column => "minecraft:lapis_block",
    })
}

/// The level's save, for what stands outside the band.
struct Outside {
    save: Weak<SaveDir>,
    index: Builds,
}

/// The widest far column that shows saved chunks (the engine's `SAVED_LOD_STRIDE`).
const SAVED_WIDTH: i32 = 16;

impl Outside {
    fn follow(&self) {
        if let Some(save) = self.save.upgrade() {
            self.index.follow(&Level(&save), &far_outside_row);
        }
    }
    /// Whether the chunk of column (`x`, `z`), on any lap, is saved with blocks in it.
    fn has(&self, x: i32, z: i32) -> bool {
        let Some(save) = self.save.upgrade() else {
            return false;
        };
        self.index.has(&Level(&save), on_stored_lap(x) >> 4, z >> 4)
    }
    /// Whether any chunk under the square of `size` blocks from (`x`, `z`) is.
    fn any(&self, x: i32, z: i32, size: i32) -> bool {
        let far = |from: i32| (from >> 4..=(from + size - 1) >> 4).map(|c| c * 16);
        far(z).any(|z| far(x).any(|x| self.has(x, z)))
    }
}

/// Block X on the stored lap (itself, when the world isn't a ring).
fn on_stored_lap(x: i32) -> i32 {
    ring_circumference().map_or(x, |around| stored(x, around))
}

struct Level<'a>(&'a SaveDir);

impl Saved for Level<'_> {
    fn chunks(&self) -> Vec<(i32, i32)> {
        let saved = self.0.saved_chunk_positions();
        saved.map_or_else(|_| Vec::new(), |chunks| chunks.iter().map(|c| (c.x, c.z)).collect())
    }
    fn changed(&self, cursor: &mut u64) -> Option<Vec<(i32, i32)>> {
        match self.0.far_changes().since(cursor) {
            Changed::Chunks(chunks) => Some(chunks),
            Changed::All => None,
        }
    }
    fn has_blocks(&self, x: i32, z: i32) -> bool {
        let Some(root) = self.0.raw_chunk(x, z) else {
            return false;
        };
        let whole = matches!(root.tag.get("status").or_else(|| root.tag.get("Status")),
            Some(Tag::String(s)) if s.to_string_lossy().trim_start_matches("minecraft:") == "full");
        let Some(Tag::List(sections)) = root.tag.get("sections").filter(|_| whole) else {
            return false;
        };
        sections.iter().any(|section| {
            let palette = section.get("block_states").and_then(|b| b.get("palette"));
            matches!(palette, Some(Tag::List(states)) if !states.iter().all(is_air))
        })
    }
}

/// Whether a palette entry is air: a name, or a compound with one.
fn is_air(state: &Tag) -> bool {
    match state {
        Tag::String(name) => {
            matches!(name.to_string_lossy().as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
        }
        Tag::Compound(_) => state.get("Name").or_else(|| state.get("")).is_some_and(is_air),
        _ => false,
    }
}

struct RingSource {
    inner: Arc<dyn LodSource>,
    registry: &'static BlockRegistry,
    blocks: Blocks,
    builds: Arc<Outside>,
}

impl LodSource for RingSource {
    fn sampler(self: Arc<Self>) -> Box<dyn LodSampler> {
        Box::new(RingSampler {
            inner: self.inner.clone().sampler(),
            registry: self.registry,
            blocks: self.blocks.clone(),
            builds: self.builds.clone(),
            void: Vec::new(),
            laps: Laps::default(),
        })
    }
    fn keeps_observed(&self) -> bool {
        self.inner.keeps_observed()
    }
}

struct RingSampler {
    inner: Box<dyn LodSampler>,
    registry: &'static BlockRegistry,
    blocks: Blocks,
    builds: Arc<Outside>,
    /// Untouched chunks asked for outside the band, answered empty at the next drain.
    void: Vec<(i32, i32)>,
    laps: Laps,
}

impl RingSampler {
    /// The wall blocks, once the ring is known (`None` before, or for a world that isn't one).
    fn blocks(&self) -> Option<&[(&'static str, BlockStateId)]> {
        if let Some(blocks) = self.blocks.get() {
            return (!blocks.is_empty()).then_some(blocks.as_slice());
        }
        let found: Vec<_> = far_wall_blocks()
            .into_iter()
            .filter_map(|name| self.registry.default_state(name).map(|state| (name, state)))
            .collect();
        if found.is_empty() {
            // Not known yet: asked again next time.
            return None;
        }
        Some(self.blocks.get_or_init(|| found).as_slice())
    }

    fn state(&self, block: &str) -> BlockStateId {
        let blocks = self.blocks().unwrap_or_default();
        blocks
            .iter()
            .find(|(name, _)| *name == block)
            .or(blocks.first())
            .map_or(BlockStateId(0), |b| b.1)
    }

    /// The tile's columns from the stored lap: at once, or one by one where it crosses the seam.
    fn stored_grid(&mut self, x: i32, z: i32, stride: i32, side: usize) -> Vec<Column> {
        let at = |i: usize| x + i as i32 * stride;
        let first = on_stored_lap(x);
        if on_stored_lap(at(side - 1)) - first == at(side - 1) - x {
            return self.inner.grid(first, z, stride, side);
        }
        if stride > SAVED_WIDTH {
            // The generator's alone, which repeats every lap.
            return self.inner.grid(x, z, stride, side);
        }
        let cells = (0..side * side).map(|index| (at(index % side), z + (index / side) as i32 * stride));
        cells.map(|(x, z)| self.inner.reduced_column(on_stored_lap(x), z, stride)).collect()
    }

    /// Whether the square of `width` blocks from (`x`, `z`) is outside the band with nothing built there.
    fn untouched(&self, x: i32, z: i32, width: i32) -> bool {
        if !far_outside(z, z + width - 1) {
            return false;
        }
        self.builds.follow();
        width > SAVED_WIDTH || !self.builds.has(x, z)
    }

    /// Column (`x`, `z`) (a cell's centre) as the ring has it.
    fn fix(&self, x: i32, z: i32, column: Column, way: Way) -> Column {
        if self.blocks().is_none() {
            return column;
        }
        match far_column(x, z) {
            Far::Keep => column,
            Far::Void if self.builds.has(x, z) => column,
            Far::Void => Column::default(),
            Far::Wall { top, block } => {
                let biome = column.surface.map_or(0, |s| s.biome);
                let tint = debug_tint(way).and_then(|name| self.registry.default_state(name));
                if let Some(state) = tint {
                    let surface = Surface { height: top, state, water: None, biome };
                    return Column::from_surface(Some(surface));
                }
                let mut wall = Column::default();
                for (min, max, block) in far_wall_runs(x, z) {
                    let state = self.state(block);
                    wall.push(Span { min: min as i16, max: max as i16, state, biome, light: 240 });
                    wall.surface = Some(Surface { height: max, state, water: None, biome });
                }
                if wall.surface.is_none() {
                    // No pattern to hand (the ring changed meanwhile): one block to the top.
                    return Column::from_surface(Some(Surface {
                        height: top,
                        state: self.state(block),
                        water: None,
                        biome,
                    }));
                }
                wall
            }
            Far::Trim { top } => trim(column, top),
        }
    }

    fn fix_chunk(&self, (cx, cz): (i32, i32), columns: Arc<[Column; 256]>) -> Arc<[Column; 256]> {
        let (x0, z0) = (cx * 16, cz * 16);
        // Most far chunks are all interior or all void: decide by the row's ends first.
        if (0..16).all(|dz| far_column(x0, z0 + dz) == Far::Keep) {
            return columns;
        }
        let mut columns = columns;
        let out = Arc::make_mut(&mut columns);
        for (index, column) in out.iter_mut().enumerate() {
            let (x, z) = (x0 + (index & 15) as i32, z0 + (index >> 4) as i32);
            *column = self.fix(x, z, std::mem::take(column), Way::Detail);
        }
        columns
    }
}

impl LodSampler for RingSampler {
    fn fork(&self) -> Option<Box<dyn LodSampler>> {
        let inner = self.inner.fork()?;
        Some(Box::new(RingSampler {
            inner,
            registry: self.registry,
            blocks: self.blocks.clone(),
            builds: self.builds.clone(),
            void: Vec::new(),
            laps: Laps::default(),
        }))
    }
    fn request_detail(&mut self, chunks: &[(i32, i32)], center: [i32; 2]) {
        // Chunks outside the band that nobody built in are void: answered at once, not generated.
        self.builds.follow();
        let (void, chunks): (Vec<_>, Vec<_>) = chunks.iter().partition(|&&(cx, cz)| {
            far_outside(cz * 16, cz * 16 + 15) && !self.builds.has(cx * 16, cz * 16)
        });
        self.void.extend(void);
        let Some(around) = ring_circumference() else {
            return self.inner.request_detail(&chunks, center);
        };
        let chunks = self.laps.ask(&chunks, center[0] >> 4, around / 16);
        self.inner.request_detail(&chunks, [stored(center[0], around), center[1]]);
    }
    fn drain_details(&mut self) -> Vec<LodDetail> {
        let details = self.inner.drain_details();
        let mut out = Vec::with_capacity(details.len() + self.void.len());
        if !self.void.is_empty() {
            let empty: Arc<[Column; 256]> = Arc::new(std::array::from_fn(|_| Column::default()));
            out.extend(self.void.drain(..).map(|key| (key, empty.clone())));
        }
        for (key, columns) in details {
            let columns = self.fix_chunk(key, columns);
            match ring_circumference() {
                Some(around) => {
                    let places = self.laps.answer(key, around / 16);
                    out.extend(places.into_iter().map(|at| (at, columns.clone())));
                }
                None => out.push((key, columns)),
            }
        }
        out
    }
    fn observed(&mut self, key: (i32, i32), columns: &Arc<[Column; 256]>) {
        // A loaded chunk: the chunk pass has shaped it already.
        self.inner.observed((on_stored_lap(key.0 * 16) >> 4, key.1), columns);
    }
    fn set_approximate(&mut self, approximate: bool) {
        self.inner.set_approximate(approximate);
    }
    fn sample(&mut self, x: i32, z: i32) -> Option<Surface> {
        if self.untouched(x, z, 1) {
            return None;
        }
        let column = Column::from_surface(self.inner.sample(on_stored_lap(x), z));
        self.fix(x, z, column, Way::Column).surface
    }
    fn column(&mut self, x: i32, z: i32) -> Column {
        if self.untouched(x, z, 1) {
            return Column::default();
        }
        let column = self.inner.column(on_stored_lap(x), z);
        self.fix(x, z, column, Way::Column)
    }
    fn reduced_column(&mut self, x: i32, z: i32, width: i32) -> Column {
        if self.untouched(x, z, width) {
            return Column::default();
        }
        let column = self.inner.reduced_column(on_stored_lap(x), z, width);
        self.fix(x + width / 2, far_cell_z(z, width), column, Way::Column)
    }
    fn grid(&mut self, x: i32, z: i32, stride: i32, side: usize) -> Vec<Column> {
        let size = stride * side as i32;
        self.builds.follow();
        let columns = if far_outside(z, z + size - 1) {
            // Wholly outside the band: void, not sampled.
            let void = vec![Column::default(); side * side];
            if stride > SAVED_WIDTH || !self.builds.any(x, z, size) {
                return void;
            }
            void
        } else {
            self.stored_grid(x, z, stride, side)
        };
        columns
            .into_iter()
            .enumerate()
            .map(|(index, column)| {
                let (x, z) = (x + (index % side) as i32 * stride, z + (index / side) as i32 * stride);
                let (cx, cz) = (x + stride / 2, far_cell_z(z, stride));
                if far_column(cx, cz) != Far::Void {
                    return self.fix(cx, cz, column, Way::Grid);
                }
                // Its saved blocks: the tile's own column may be the generator's.
                if stride <= SAVED_WIDTH && self.builds.has(x, z) {
                    return self.inner.reduced_column(on_stored_lap(x), z, stride);
                }
                Column::default()
            })
            .collect()
    }
}

/// `column` with nothing at or above `top`: its surface drops to the highest span left.
fn trim(column: Column, top: i32) -> Column {
    let reaches = column.spans.iter().any(|s| i32::from(s.max) > top)
        || column.surface.is_some_and(|s| s.height > top);
    if !reaches {
        return column;
    }
    let mut out = Column::default();
    for span in column.spans.iter() {
        if i32::from(span.min) >= top {
            continue;
        }
        let mut span = *span;
        span.max = span.max.min(top as i16);
        out.push(span);
    }
    let biome = column.surface.map_or(0, |s| s.biome);
    out.surface = out.spans.last().map(|s| Surface {
        height: i32::from(s.max),
        state: s.state,
        water: None,
        biome,
    });
    out
}

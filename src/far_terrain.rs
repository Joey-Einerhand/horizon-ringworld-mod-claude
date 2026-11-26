// The ring's far terrain: a support module the launcher compiles into the game crate beside
// `game::levels` (horizon-mod.toml, `[[native.module]] far-terrain`). It wraps the Overworld's
// far-terrain source so each column the sampler gives passes `generator::far_column`: void outside
// the band, a wall up to the wall top on the rims, the generator's own inside.
//
// The Overworld repeats every circumference along X, and the world stores each chunk once, at
// 0 <= x < circumference. The far terrain is drawn where the player is, which past the seam is
// another copy, so every request goes to the stored copy and comes back where it was asked: the
// generator's decoration (trees, villages, ruined portals) is seeded by real chunk positions, and
// asked at a copy it drew structures there that the real chunks never get.

use horizon_client::{
    lod::{Column, Span, Surface},
    streaming::{LodDetail, LodSampler, LodSource},
};
use horizon_world::registry::{BlockRegistry, BlockStateId};
use mod_ringworld::generator::{
    Far, far_cell_z, far_column, far_outside, far_unbled_z, far_wall_blocks, far_wall_runs, ring_circumference,
};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock},
};

/// The wall's blocks with their states, found once the ring is known (empty: not a ring, or no wall
/// block the game knows).
type Blocks = Arc<OnceLock<Vec<(&'static str, BlockStateId)>>>;

/// Always wrapped: a new world's window asks for its far terrain before the world knows it is a ring,
/// and a source left unwrapped then drew the generator's raw rims (stone pillars with grass on top)
/// for the whole session. The blocks are looked up on first use instead.
pub fn wrap(source: Arc<dyn LodSource>, registry: &'static BlockRegistry) -> Arc<dyn LodSource> {
    Arc::new(RingSource {
        inner: source,
        registry,
        blocks: Arc::default(),
    })
}

/// The ring's period along X in blocks, when it is a whole number of chunks (`None`: not a ring).
fn period() -> Option<i32> {
    ring_circumference().filter(|&p| p > 0 && p % 16 == 0)
}

/// How far `x` is from its stored copy: a whole number of periods.
fn copy_offset(x: i32) -> i32 {
    period().map_or(0, |p| x.div_euclid(p) * p)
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

/// The Z to read column (`x`, `z`) at instead, when the generator's `column` there is the rims'
/// bleed (`RingSampler::unbled`).
fn bled(x: i32, z: i32, column: &Column) -> Option<i32> {
    let z2 = far_unbled_z(z)?;
    let Far::Trim { top } = far_column(x, z) else {
        return None;
    };
    // The bleed stops a few blocks short of the top (147 under a top of 149 in a 2026-11-26 test);
    // terrain pressed down by the walls' fade never comes this near it.
    let reaches = column.spans.iter().any(|s| i32::from(s.max) >= top - 8)
        || column.surface.is_some_and(|s| s.height >= top - 8);
    reaches.then_some(z2)
}

struct RingSource {
    inner: Arc<dyn LodSource>,
    registry: &'static BlockRegistry,
    blocks: Blocks,
}

impl LodSource for RingSource {
    fn sampler(self: Arc<Self>) -> Box<dyn LodSampler> {
        Box::new(RingSampler {
            inner: self.inner.clone().sampler(),
            registry: self.registry,
            blocks: self.blocks.clone(),
            asked: HashMap::new(),
            centre_x: 0,
            void: Vec::new(),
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
    /// The chunk X of each copy asked for, by stored chunk (`request_detail`).
    asked: HashMap<(i32, i32), Vec<i32>>,
    /// The chunk X the last detail request centred on.
    centre_x: i32,
    /// Chunks asked for outside the band, answered empty at the next drain.
    void: Vec<(i32, i32)>,
}

/// The most stored chunks `RingSampler::asked` remembers: each request replaces the last, so what
/// a request left out is never answered.
const ASKED: usize = 8192;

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

    /// Column (`x`, `z`) (a cell's centre) as the ring has it.
    fn fix(&self, x: i32, z: i32, column: Column, way: Way) -> Column {
        if self.blocks().is_none() {
            return column;
        }
        match far_column(x, z) {
            Far::Keep => column,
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

    /// `column` (`x`, `z`), read from the generator, without the rims' bleed: a column within
    /// `FAR_BLEED` of a wall that reaches near its top is the wall's solid interpolated over, a stone
    /// pillar with grass on top that drew a one-block lining in front of the far wall (and went
    /// once the real chunk came). Read again past the bleed instead.
    fn unbled(&mut self, x: i32, z: i32, column: Column) -> Column {
        match bled(x, z, &column) {
            Some(z2) => self.inner.column(x - copy_offset(x), z2),
            None => column,
        }
    }

    fn fix_chunk(
&self, (cx, cz): (i32, i32), columns: Arc<[Column; 256]>) -> Arc<[Column; 256]> {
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
            asked: HashMap::new(),
            centre_x: self.centre_x,
            void: Vec::new(),
        }))
    }
    fn request_detail(&mut self, chunks: &[(i32, i32)], center: [i32; 2]) {
        // Chunks outside the band are void: answered at once, not generated.
        let (void, chunks): (Vec<_>, Vec<_>) =
            chunks.iter().partition(|&&(_, cz)| far_outside(cz * 16, cz * 16 + 15));
        self.void.extend(void);
        let chunks = chunks.as_slice();
        let Some(p) = period() else {
            return self.inner.request_detail(chunks, center);
        };
        let pc = p / 16;
        self.centre_x = center[0].div_euclid(16);
        if self.asked.len() > ASKED {
            self.asked.clear();
        }
        let mut seen = HashSet::with_capacity(chunks.len());
        let mut stored = Vec::with_capacity(chunks.len());
        for &(cx, cz) in chunks {
            let key = (cx.rem_euclid(pc), cz);
            let copies = self.asked.entry(key).or_default();
            if !copies.contains(&cx) {
                copies.push(cx);
            }
            if seen.insert(key) {
                stored.push(key);
            }
        }
        self.inner.request_detail(&stored, [center[0].rem_euclid(p), center[1]]);
    }
    fn drain_details(&mut self) -> Vec<LodDetail> {
        let details = self.inner.drain_details();
        let mut out = Vec::with_capacity(details.len() + self.void.len());
        if !self.void.is_empty() {
            let empty: Arc<[Column; 256]> = Arc::new(std::array::from_fn(|_| Column::default()));
            out.extend(self.void.drain(..).map(|key| (key, empty.clone())));
        }
        let Some(p) = period() else {
            out.extend(details.into_iter().map(|(key, columns)| (key, self.fix_chunk(key, columns))));
            return out;
        };
        let pc = p / 16;
        for (key, columns) in details {
            let columns = self.fix_chunk(key, columns);
            // The copy nearest the player as well: a batch also brings neighbours nobody asked for.
            let nearest = key.0 + (self.centre_x - key.0 + pc / 2).div_euclid(pc) * pc;
            let mut copies = self.asked.remove(&key).unwrap_or_default();
            if !copies.contains(&nearest) {
                copies.push(nearest);
            }
            for cx in copies {
                out.push(((cx, key.1), columns.clone()));
            }
        }
        out
    }
    fn observed(&mut self, (cx, cz): (i32, i32), columns: &Arc<[Column; 256]>) {
        // A loaded chunk: the chunk pass has shaped it already.
        let cx = cx - copy_offset(cx * 16) / 16;
        self.inner.observed((cx, cz), columns);
    }
    fn set_approximate(&mut self, approximate: bool) {
        self.inner.set_approximate(approximate);
    }
    fn sample(&mut self, x: i32, z: i32) -> Option<Surface> {
        if far_outside(z, z) {
            return None;
        }
        let column = Column::from_surface(self.inner.sample(x - copy_offset(x), z));
        let column = self.unbled(x, z, column);
        self.fix(x, z, column, Way::Column).surface
    }
    fn column(&mut self, x: i32, z: i32) -> Column {
        if far_outside(z, z) {
            return Column::default();
        }
        let column = self.inner.column(x - copy_offset(x), z);
        let column = self.unbled(x, z, column);
        self.fix(x, z, column, Way::Column)
    }
    fn reduced_column(&mut self, x: i32, z: i32, width: i32) -> Column {
        if far_outside(z, z + width - 1) {
            return Column::default();
        }
        let column = self.inner.reduced_column(x - copy_offset(x), z, width);
        let (cx, cz) = (x + width / 2, far_cell_z(z, width));
        let column = self.unbled(cx, cz, column);
        self.fix(cx, cz, column, Way::Column)
    }
    fn grid(&mut self, x: i32, z: i32, stride: i32, side: usize) -> Vec<Column> {
        // From the stored copy of its first column: a grid over the seam reads past the period
        // there, where the terrain noise repeats.
        if far_outside(z, z + stride * side as i32 - 1) {
            // Wholly outside the band: void, not sampled.
            return vec![Column::default(); side * side];
        }
        let offset = copy_offset(x);
        let mut columns = self.inner.grid(x - offset, z, stride, side);
        let centre = |index: usize| {
            let cx = x + (index % side) as i32 * stride + stride / 2;
            (cx, far_cell_z(z + (index / side) as i32 * stride, stride))
        };
        // Bled columns take the tile's own column past the bleed, sampled with the rest; only one
        // past the tile's edge is read again (one column at a time is far slower than a grid).
        let swaps: Vec<(usize, Option<usize>, i32)> = (0..columns.len())
            .filter_map(|index| {
                let (cx, cz) = centre(index);
                let z2 = bled(cx, cz, &columns[index])?;
                let row = (z2 - z).div_euclid(stride);
                let inside = (0..side as i32).contains(&row) && row != (index / side) as i32;
                let from = inside.then(|| row as usize * side + index % side);
                Some((index, from, z2))
            })
            .collect();
        let replaced: Vec<Column> = swaps
            .iter()
            .map(|&(index, from, z2)| match from {
                Some(from) => columns[from].clone(),
                None => self.inner.column(centre(index).0 - offset, z2),
            })
            .collect();
        for (&(index, ..), column) in swaps.iter().zip(replaced) {
            columns[index] = column;
        }
        columns
            .into_iter()
            .enumerate()
            .map(|(index, column)| {
                let (cx, cz) = centre(index);
                self.fix(cx, cz, column, Way::Grid)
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

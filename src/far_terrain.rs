// The ring's far terrain: a support module the launcher compiles into the game crate beside
// `game::levels` (horizon-mod.toml, `[[native.module]] far-terrain`). It wraps the Overworld's
// far-terrain source so each column the sampler gives passes `generator::far_column`: void outside
// the band, a wall up to the wall top on the rims, the generator's own inside.

use horizon_client::{
    lod::{Column, Span, Surface},
    streaming::{LodDetail, LodSampler, LodSource},
};
use horizon_world::registry::{BlockRegistry, BlockStateId};
use mod_ringworld::generator::{Far, far_cell_z, far_column, far_wall_blocks, far_wall_runs};
use std::sync::{Arc, OnceLock};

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

    /// Column (`x`, `z`) (a cell's centre) as the ring has it.
    fn fix(&self, x: i32, z: i32, column: Column) -> Column {
        if self.blocks().is_none() {
            return column;
        }
        match far_column(x, z) {
            Far::Keep => column,
            Far::Void => Column::default(),
            Far::Wall { top, block } => {
                let biome = column.surface.map_or(0, |s| s.biome);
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
            *column = self.fix(x, z, std::mem::take(column));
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
        }))
    }
    fn request_detail(&mut self, chunks: &[(i32, i32)], center: [i32; 2]) {
        self.inner.request_detail(chunks, center);
    }
    fn drain_details(&mut self) -> Vec<LodDetail> {
        self.inner
            .drain_details()
            .into_iter()
            .map(|(key, columns)| (key, self.fix_chunk(key, columns)))
            .collect()
    }
    fn observed(&mut self, key: (i32, i32), columns: &Arc<[Column; 256]>) {
        // A loaded chunk: the chunk pass has shaped it already.
        self.inner.observed(key, columns);
    }
    fn set_approximate(&mut self, approximate: bool) {
        self.inner.set_approximate(approximate);
    }
    fn sample(&mut self, x: i32, z: i32) -> Option<Surface> {
        let column = Column::from_surface(self.inner.sample(x, z));
        self.fix(x, z, column).surface
    }
    fn column(&mut self, x: i32, z: i32) -> Column {
        let column = self.inner.column(x, z);
        self.fix(x, z, column)
    }
    fn reduced_column(&mut self, x: i32, z: i32, width: i32) -> Column {
        let column = self.inner.reduced_column(x, z, width);
        self.fix(x + width / 2, far_cell_z(z, width), column)
    }
    fn grid(&mut self, x: i32, z: i32, stride: i32, side: usize) -> Vec<Column> {
        let columns = self.inner.grid(x, z, stride, side);
        columns
            .into_iter()
            .enumerate()
            .map(|(index, column)| {
                let cx = x + (index % side) as i32 * stride + stride / 2;
                let cz = far_cell_z(z + (index / side) as i32 * stride, stride);
                self.fix(cx, cz, column)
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

//! The ring's shape in the world generator itself, so chunk fill, far terrain (LOD), aquifers and
//! structure heights all see a band instead of an endless Overworld.
//!
//! A world's Overworld `final_density` becomes
//! `max(min(vanilla, ringworld:ceiling), ringworld:floor)`: vanilla's own graph (read from the
//! game's prepared bundle or a data pack when the world opens, never copied into this repository)
//! bounded by two density nodes of this mod.
//!
//! - Outside the band: solid below sea level and air above, so the aquifer never places water
//!   there. The chunk pass clears that stone.
//! - In the rim columns: solid up to the wall top and air above it.
//! - In the interior: vanilla terrain, with a solid floor at the bottom. Toward the rims,
//!   `ringworld:fade` presses terrain above `FADE_BASE` down, more the nearer the wall, so
//!   mountains rise in the middle of the band and are not cut off by the walls.
//!
//! The far terrain (LOD) is built from the same graph, then two more mixins (`far_column`) clear
//! it outside the band and draw the walls as walls, without the trees and soil the generator puts
//! on them.
//!
//! The chunk pass (`ring::rim`) still paints the rim material and clears the exterior.

use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, RwLock},
};

use mod_api::{DensityFunction, DensityFunctionType, serde_json};

use crate::{
    ring::{
        config::RingWorldConfig,
        persist,
        RingGeometry, noise_mapping,
        rim::{AIR, OVERHANG, RimSpec},
        settings::RingWorldSettings,
        wall_pattern::{rim_block, wall_top_exclusive},
        wall_style::RingWallStyle,
    },
    state,
};

/// The density function the mixin replaces.
pub const FINAL_DENSITY: &str = "minecraft:overworld/final_density";
/// The type names, registered in `Hooks::register`.
pub const CEILING: &str = "ceiling";
pub const FLOOR: &str = "floor";
pub const FADE: &str = "fade";
/// The fade as it acts on `minecraft:overworld/depth` (worlds made with the options): terrain and the
/// biome source then see the same depth, so ground pressed down near a wall still counts as surface
/// and no cave biome comes up on it.
pub const FADE_DEPTH: &str = "fade_depth";
/// The overworld depth entry the depth fade is added to.
pub const DEPTH: &str = "minecraft:overworld/depth";
/// The surface height the surface rules test against (`above_preliminary_surface`). Vanilla's spells
/// out the depth instead of naming it, so it would miss the walls' press and leave pressed ground
/// bare stone; the ring's names the pressed depth.
pub const PRELIMINARY: &str = "minecraft:overworld/preliminary_surface_level";
/// The entries that shape the land from erosion and weirdness; a ring's read the terrain's own copies
/// of those two ([`crate::belt::Belt::terrain`]).
pub const TERRAIN_READERS: [&str; 4] = [
    "minecraft:overworld/offset",
    "minecraft:overworld/factor",
    "minecraft:overworld/jaggedness",
    "minecraft:overworld/ridges_folded",
];
/// Every density entry `ring_belt` rewrites, in the order its `packs` lists a data pack's versions.
pub const BELT_PACKS: [&str; 11] = [
    crate::belt::DENSITIES[0],
    crate::belt::DENSITIES[1],
    crate::belt::DENSITIES[2],
    crate::belt::DENSITIES[3],
    crate::belt::DENSITIES[4],
    DEPTH,
    PRELIMINARY,
    TERRAIN_READERS[0],
    TERRAIN_READERS[1],
    TERRAIN_READERS[2],
    TERRAIN_READERS[3],
];
/// The vanilla Overworld's noise range and sea level, which the ring's numbers assume.
const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;
const SEA_LEVEL: i32 = 63;
/// Layers of the interior floor the generator keeps solid (the chunk pass paints them).
pub const FLOOR_LAYERS: i32 = 5;
/// Density of "certainly solid" / "certainly air". Any magnitude works outside vanilla's graph.
const SOLID: f32 = 64.0;
/// Terrain above this Y is pressed down near the walls (sea level + 32).
const FADE_BASE: i32 = SEA_LEVEL + 32;
/// How far from a rim's inner face the press reaches, in blocks.
pub const FADE_WIDTH: i32 = 64;
/// At a rim's face, density drops by one per this many blocks above `FADE_BASE`: vanilla's own
/// terrain gradient is about 0.02 a block, so mountains there end near Y 120, well under the wall.
const FADE_BLOCKS_PER_UNIT: f32 = 10.0;
/// The same press in depth units (vanilla's depth falls 1 per 128 blocks): mountains at a rim's face
/// end near Y 120 again.
const FADE_DEPTH_BLOCKS_PER_UNIT: f32 = 24.0;

/// One world's band, as the density nodes read it from their JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub min_z: i32,
    pub max_z: i32,
    pub thickness: i32,
    pub wall_top: i32,
    pub floor_top: i32,
    pub sea_level: i32,
    pub fade_base: i32,
    pub fade_width: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Region {
    Exterior,
    Rim,
    Interior,
}

impl Shape {
    pub fn of(settings: &RingWorldSettings) -> Self {
        let g = settings.geometry();
        Self {
            min_z: g.min_width_z(),
            max_z: g.max_width_z(),
            thickness: settings.wall_style().thickness_blocks(),
            wall_top: wall_top_exclusive(MIN_Y, HEIGHT, settings.wall_height_blocks()),
            floor_top: MIN_Y + FLOOR_LAYERS,
            sea_level: SEA_LEVEL,
            fade_base: FADE_BASE,
            fade_width: FADE_WIDTH,
        }
    }

    /// How strongly the walls press the terrain at `z`: 1 at a rim's inner face, easing to 0
    /// `fade_width` blocks in.
    fn fade_weight(&self, z: i32) -> f32 {
        let inward = (z - self.min_z).min(self.max_z - z) - self.thickness;
        if inward < 0 || self.fade_width <= 0 {
            return 0.0;
        }
        let t = 1.0 - (inward as f32 / self.fade_width as f32).min(1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// `ringworld:fade`: zero away from the walls; near them, negative and growing with height.
    fn fade(&self, region: Region, z: i32, y: i32) -> f32 {
        if region != Region::Interior || y <= self.fade_base {
            return 0.0;
        }
        // Far sampling asks above the world's top too; the press stops growing there, so the value
        // stays inside the range `fade_min` declares (the engine checks it).
        let y = y.min(MIN_Y + HEIGHT);
        -((y - self.fade_base) as f32 / FADE_BLOCKS_PER_UNIT) * self.fade_weight(z)
    }

    /// `ringworld:fade_depth`: the fade in depth units.
    fn fade_depth(&self, region: Region, z: i32, y: i32) -> f32 {
        self.fade(region, z, y) * FADE_BLOCKS_PER_UNIT / FADE_DEPTH_BLOCKS_PER_UNIT
    }

    /// The lowest value `fade` gives.
    fn fade_min(&self) -> f32 {
        -((MIN_Y + HEIGHT - self.fade_base).max(0) as f32 / FADE_BLOCKS_PER_UNIT)
    }

    fn region(&self, z: i32) -> Region {
        if z < self.min_z || z > self.max_z {
            Region::Exterior
        } else if (z - self.min_z).min(self.max_z - z) < self.thickness {
            Region::Rim
        } else {
            Region::Interior
        }
    }

    /// The upper bound on terrain: air outside the band above sea level and above the walls.
    fn ceiling(&self, region: Region, y: i32) -> f32 {
        let solid = match region {
            Region::Exterior => y < self.sea_level,
            Region::Rim => y < self.wall_top,
            Region::Interior => true,
        };
        if solid { SOLID } else { -SOLID }
    }

    /// The lower bound on terrain: solid below sea level outside the band, the walls, the floor.
    fn floor(&self, region: Region, y: i32) -> f32 {
        let solid = match region {
            Region::Exterior => y < self.sea_level,
            Region::Rim => y < self.wall_top,
            Region::Interior => y < self.floor_top,
        };
        if solid { SOLID } else { -SOLID }
    }

    fn json(&self, kind: &str) -> serde_json::Value {
        serde_json::json!({
            "type": format!("{}:{kind}", crate::MOD_ID),
            "min_z": self.min_z,
            "max_z": self.max_z,
            "thickness": self.thickness,
            "wall_top": self.wall_top,
            "floor_top": self.floor_top,
            "sea_level": self.sea_level,
            "fade_base": self.fade_base,
            "fade_width": self.fade_width,
        })
    }

    /// `vanilla` (a density function's JSON) bounded by this band, and pressed down near the walls
    /// when `fade` (rings made before the options; newer ones press through [`Shape::depth_wrap`]):
    /// `max(min(vanilla + fade, ceiling), floor)`.
    pub fn wrap(&self, vanilla: serde_json::Value, fade: bool) -> serde_json::Value {
        let inner = if fade {
            serde_json::json!({ "type": "minecraft:add", "left": vanilla, "right": self.json(FADE) })
        } else {
            vanilla
        };
        serde_json::json!({
            "type": "minecraft:max",
            "left": { "type": "minecraft:min", "left": inner, "right": self.json(CEILING) },
            "right": self.json(FLOOR),
        })
    }

    /// Vanilla's depth entry pressed down near the walls: `depth + fade_depth`.
    pub fn depth_wrap(&self, vanilla: serde_json::Value) -> serde_json::Value {
        serde_json::json!({ "type": "minecraft:add", "left": vanilla, "right": self.json(FADE_DEPTH) })
    }

    fn decode(json: &str) -> Result<Self, String> {
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let int = |key: &str| -> Result<i32, String> {
            v[key]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(|| format!("{key} must be an integer"))
        };
        let shape = Self {
            min_z: int("min_z")?,
            max_z: int("max_z")?,
            thickness: int("thickness")?,
            wall_top: int("wall_top")?,
            floor_top: int("floor_top")?,
            sea_level: int("sea_level")?,
            fade_base: int("fade_base")?,
            fade_width: int("fade_width")?,
        };
        if shape.min_z > shape.max_z || shape.thickness < 0 {
            return Err("min_z must not exceed max_z, and thickness must not be negative".into());
        }
        Ok(shape)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Ceiling,
    Floor,
    Fade,
    FadeDepth,
}

/// `ringworld:ceiling`, `ringworld:floor` or `ringworld:fade`.
pub struct BoundType {
    kind: Kind,
}

impl BoundType {
    pub const CEILING: Self = Self {
        kind: Kind::Ceiling,
    };
    pub const FLOOR: Self = Self { kind: Kind::Floor };
    pub const FADE: Self = Self { kind: Kind::Fade };
    pub const FADE_DEPTH: Self = Self { kind: Kind::FadeDepth };
}

impl DensityFunctionType for BoundType {
    fn decode(&self, json: &str) -> Result<Arc<dyn DensityFunction>, String> {
        Ok(Arc::new(Bound {
            shape: Shape::decode(json)?,
            kind: self.kind,
        }))
    }
}

struct Bound {
    shape: Shape,
    kind: Kind,
}

impl Bound {
    fn value(&self, region: Region, z: i32, y: i32) -> f32 {
        match self.kind {
            Kind::Ceiling => self.shape.ceiling(region, y),
            Kind::Floor => self.shape.floor(region, y),
            Kind::Fade => self.shape.fade(region, z, y),
            Kind::FadeDepth => self.shape.fade_depth(region, z, y),
        }
    }
}

impl DensityFunction for Bound {
    fn range(&self) -> [f32; 2] {
        match self.kind {
            Kind::Fade => [self.shape.fade_min(), 0.0],
            Kind::FadeDepth => [self.shape.fade_min() * FADE_BLOCKS_PER_UNIT / FADE_DEPTH_BLOCKS_PER_UNIT, 0.0],
            _ => [-SOLID, SOLID],
        }
    }

    fn sample(&self, [_, y, z]: [i32; 3], _: i64) -> f32 {
        self.value(self.shape.region(z), z, y)
    }

    fn fill(&self, origin: [i32; 3], step: [i32; 3], count: [usize; 3], _: i64, out: &mut [f32]) {
        // y fastest, then x, then z; the value never depends on x.
        let column = count[1];
        let mut index = 0;
        for k in 0..count[2] {
            let z = origin[2].wrapping_add((k as i32).wrapping_mul(step[2]));
            let region = self.shape.region(z);
            let first = index;
            for j in 0..column {
                let y = origin[1].wrapping_add((j as i32).wrapping_mul(step[1]));
                out[index] = self.value(region, z, y);
                index += 1;
            }
            for _ in 1..count[0] {
                out.copy_within(first..first + column, index);
                index += column;
            }
        }
    }
}

/// The ring the world last opened is, for the far-terrain mixins (which have no world at hand).
struct FarRing {
    shape: Shape,
    style: RingWallStyle,
    geometry: RingGeometry,
    /// `noise_mapping`'s version for this world's terrain noise.
    mapping: i32,
    circumference: i32,
    seed: i64,
    spec: RimSpec,
}

static FAR_RING: RwLock<Option<FarRing>> = RwLock::new(None);

/// What the far terrain shows in column (`x`, `z`) of a ring world's Overworld.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Far {
    /// The generator's own column: the interior, or not a ring.
    Keep,
    /// Nothing: outside the band.
    Void,
    /// A wall column of `block` up to `top` (exclusive); `far_wall_runs` has its pattern.
    Wall { top: i32, block: &'static str },
    /// The generator's column, cut off at `top`: crowns of trees on the wall reach over it.
    Trim { top: i32 },
}

/// The Z a far-terrain cell covering `z0..z0 + width` is shaped by: a Z on a rim when the cell reaches
/// one, its centre otherwise. A coarse cell judged by its centre alone drew terrain (or void) in place
/// of a wall wherever the centre missed the rim, and tiles of other sizes drew the wall there: the
/// wall flickered between the two as tiles changed level.
pub fn far_cell_z(z0: i32, width: i32) -> i32 {
    let centre = z0 + width / 2;
    let ring = FAR_RING.read().unwrap();
    let Some(ring) = ring.as_ref() else {
        return centre;
    };
    cell_z(&ring.shape, z0, width)
}

/// [`far_cell_z`] on `s`.
fn cell_z(s: &Shape, z0: i32, width: i32) -> i32 {
    let centre = z0 + width / 2;
    let z1 = z0 + width.max(1) - 1;
    for (lo, hi) in [(s.min_z, s.min_z + s.thickness - 1), (s.max_z - s.thickness + 1, s.max_z)] {
        let (a, b) = (z0.max(lo), z1.min(hi));
        if a <= b {
            return centre.clamp(a, b);
        }
    }
    centre
}

pub fn far_column(x: i32, z: i32) -> Far {
    let ring = FAR_RING.read().unwrap();
    let Some(ring) = ring.as_ref() else {
        return Far::Keep;
    };
    let s = &ring.shape;
    match s.region(z) {
        Region::Interior => {
            let inward = (z - s.min_z).min(s.max_z - z) - s.thickness;
            if inward < OVERHANG {
                Far::Trim { top: s.wall_top }
            } else {
                Far::Keep
            }
        }
        Region::Exterior => Far::Void,
        Region::Rim => {
            let depth = (z - s.min_z).min(s.max_z - z);
            let top = s.wall_top;
            Far::Wall {
                top,
                block: rim_block(
                    &ring.style,
                    x,
                    top - 1,
                    depth,
                    ring.circumference,
                    ring.seed,
                ),
            }
        }
    }
}

/// The blocks a far wall column can be: the open ring's palette, first the one to fall back on.
pub fn far_wall_blocks() -> Vec<&'static str> {
    FAR_RING
        .read()
        .unwrap()
        .as_ref()
        .map(|ring| crate::ring::wall_pattern::palette_blocks(ring.style.palette()))
        .unwrap_or_default()
}

/// Rim column (`x`, `z`) of the open ring as `(min y, max y exclusive, block)`, bottom up, its
/// pattern and collapsed top as the chunk pass builds them; empty off the rims.
pub fn far_wall_runs(x: i32, z: i32) -> Vec<(i32, i32, &'static str)> {
    let ring = FAR_RING.read().unwrap();
    let Some(ring) = ring.as_ref() else {
        return Vec::new();
    };
    ring.spec
        .wall_column(x, z)
        .unwrap_or_default()
        .into_iter()
        .filter(|run| run.block != AIR)
        .map(|run| (run.y, run.y + run.height as i32, run.block))
        .collect()
}

/// The ring far terrain draws: set when a world's worldgen data is put together (seed 0 for a new
/// world) and again once its settings are known, so far walls get the world's own pattern.
pub fn set_far_ring(settings: Option<&RingWorldSettings>) {
    *FAR_RING.write().unwrap() = settings.map(|s| FarRing {
        shape: Shape::of(s),
        style: s.wall_style(),
        geometry: s.geometry(),
        mapping: s.terrain_noise_mapping(),
        circumference: s.circumference_blocks(),
        seed: s.generator_seed(),
        spec: RimSpec {
            geometry: s.geometry(),
            style: s.wall_style(),
            seed: s.generator_seed(),
            wall_height: s.wall_height_blocks(),
            world_min_y: MIN_Y,
            world_height: HEIGHT,
        },
    });
}

/// Where a ring's terrain noise reads each column (the `ring-coordinate-map` mixin's map): on a
/// circle of the noise plane for the annular mappings, so terrain, climate and biomes repeat
/// exactly every circumference along X and meet at the seam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingNoise {
    geometry: RingGeometry,
    mapping: i32,
}

impl RingNoise {
    pub fn new(geometry: RingGeometry, mapping: i32) -> Self {
        Self { geometry, mapping }
    }
    /// The noise-plane column block column (`x`, `z`) reads.
    pub fn map(&self, x: i32, z: i32) -> [i32; 2] {
        if self.mapping >= noise_mapping::ANNULAR {
            noise_mapping::annular_block_column(&self.geometry, x, z)
        } else {
            [self.geometry.wrap_block_x(x), z]
        }
    }
    /// The chunk whose seed a carver started in chunk (`x`, `z`) draws from.
    pub fn seed_chunk(&self, x: i32, z: i32) -> [i32; 2] {
        let x = noise_mapping::carver_seed_chunk_x(&self.geometry, self.mapping, x).unwrap_or(x);
        [x, z]
    }
}

/// The noise map of the ring the world being opened is; `None`: not a ring. Read when the
/// Overworld's generator is built, after `ring_final_density` set the ring.
/// The rims and void of the ring the world last opened (the `ring-chunk-shaper` mixin's plan),
/// when it is a ring.
pub fn ring_rims() -> Option<RimSpec> {
    FAR_RING.read().unwrap().as_ref().map(|ring| ring.spec)
}

/// The Z the ring's interior spans (inclusive, rims outside it) for the world last opened; `None`:
/// not a ring.
pub fn ring_interior() -> Option<[i32; 2]> {
    let ring = FAR_RING.read().unwrap();
    let s = &ring.as_ref()?.shape;
    Some([s.min_z + s.thickness, s.max_z - s.thickness])
}

/// Whether a structure piece spanning `z0..=z1` stays inside `interior` ([`ring_interior`]): the
/// ring's chunk shaper (`keeps_piece`) drops pieces that would reach into a rim (the walls would cut them).
pub fn clear_of_rims(interior: [i32; 2], z0: i32, z1: i32) -> bool {
    z0 >= interior[0] && z1 <= interior[1]
}

thread_local! {
    /// The seed preview's ring, for generators built on its thread (`with_preview_noise`).
    static PREVIEW_NOISE: std::cell::Cell<Option<RingNoise>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` with `ring_noise` answering `noise` on this thread: the seed preview builds its
/// generator for a ring that isn't the open world's.
pub fn with_preview_noise<R>(noise: RingNoise, f: impl FnOnce() -> R) -> R {
    PREVIEW_NOISE.with(|p| p.set(Some(noise)));
    let out = f();
    PREVIEW_NOISE.with(|p| p.set(None));
    out
}

pub fn ring_noise() -> Option<RingNoise> {
    if let Some(noise) = PREVIEW_NOISE.with(std::cell::Cell::get) {
        return Some(noise);
    }
    let ring = FAR_RING.read().unwrap();
    ring.as_ref()
        .map(|ring| RingNoise::new(ring.geometry, ring.mapping))
}

/// How the ring bends seen from a camera at height `camera_y`: blocks along X per radian (the
/// circumference over 2π, so the ring closes on itself exactly once) and the camera's distance
/// below the ring's axis. `None`: not a ring, or the camera at or above the axis.
pub fn ring_warp(camera_y: f64) -> Option<(f32, f32)> {
    let ring = FAR_RING.read().unwrap();
    let geometry = ring.as_ref()?.geometry;
    warp_of(&geometry, camera_y)
}

fn warp_of(geometry: &RingGeometry, camera_y: f64) -> Option<(f32, f32)> {
    let eye = geometry.physical_radius_at(camera_y);
    (eye > 1.0).then_some((geometry.radius() as f32, eye as f32))
}

/// The ring's circumference in blocks, where X wraps; `None`: not a ring.
/// The ring's circumference, band edges (Z), wall thickness and wall top (exclusive Y), for the
/// Atlas map.
pub fn far_ring_measures() -> Option<(i32, i32, i32, i32, i32)> {
    FAR_RING.read().unwrap().as_ref().map(|ring| {
        (
            ring.circumference,
            ring.shape.min_z,
            ring.shape.max_z,
            ring.shape.thickness,
            ring.shape.wall_top,
        )
    })
}

pub fn ring_circumference() -> Option<i32> {
    FAR_RING.read().unwrap().as_ref().map(|ring| ring.circumference)
}

/// Whether every column with `z0 <= z <= z1` is outside the band (void): far terrain skips sampling
/// those, nearly all of a far view, whose generator columns the ring throws away.
pub fn far_outside(z0: i32, z1: i32) -> bool {
    let ring = FAR_RING.read().unwrap();
    ring.as_ref()
        .is_some_and(|ring| z1 < ring.shape.min_z || z0 > ring.shape.max_z)
}

/// The ring settings the world in `world_root` has or, for a new world, will get from the
/// config. `None`: not a ring.
fn world_ring(world_root: &Path) -> Result<Option<RingWorldSettings>, String> {
    let saved = world_root
        .join("horizon-mod-data")
        .join(crate::MOD_ID)
        .join(persist::FILE);
    match std::fs::read_to_string(&saved) {
        Ok(text) => return persist::decode(&text).map(Some).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", saved.display())),
    }
    if has_overworld_chunks(world_root) {
        // An existing world without ring settings: vanilla.
        return Ok(None);
    }
    let config: RingWorldConfig = state::config().map_err(|e| e.to_string())?;
    let Some(options) = crate::preset::new_world(Some(world_root)) else {
        return Ok(None);
    };
    let chosen = crate::preset::options_for(&config, options.as_deref());
    new_ring(&config, &chosen).map(Some)
}

/// The ring a new world made with `opts` gets (what `world_ring` makes when the world is created):
/// for the seed preview.
pub fn settings_for(opts: &crate::create::options::RingOptions) -> Result<RingWorldSettings, String> {
    let config: RingWorldConfig = state::config().map_err(|e| e.to_string())?;
    new_ring(&config, opts)
}

fn new_ring(
    config: &RingWorldConfig,
    chosen: &crate::create::options::RingOptions,
) -> Result<RingWorldSettings, String> {
    crate::ring::report::validate_new_world_layout(
        chosen.width,
        chosen.circumference,
        chosen.wall_height,
        config.wall_style.thickness_blocks(),
    )
    .map_err(|e| e.to_string())?;
    // The seed only patterns the rim's material, which the generator does not read.
    RingWorldSettings::for_new_world(
        chosen.width,
        chosen.circumference,
        0,
        chosen.wall_height,
        config.wall_style,
        config.generation,
    )
    .map_err(|e| e.to_string())
}

/// Everything a generator needs to make the ring a new world with `opts` and `seed` would be:
/// its settings, its noise map and the worldgen overrides (no structures), for the seed preview.
pub fn preview_entries(
    resources: &Path,
    opts: &crate::create::options::RingOptions,
    seed: i64,
) -> Result<(RingWorldSettings, RingNoise, Vec<(String, String, String)>), String> {
    let settings = settings_for(opts)?;
    let vanilla = vanilla_density(resources, FINAL_DENSITY, None)?;
    let mut out = vec![(
        "densities".to_owned(),
        FINAL_DENSITY.to_owned(),
        Shape::of(&settings).wrap(vanilla, false).to_string(),
    )];
    out.extend(belt_entries(&settings, opts, resources, seed, &[], &[], false)?.out);
    let noise = RingNoise::new(settings.geometry(), settings.terrain_noise_mapping());
    Ok((settings, noise, out))
}

fn has_overworld_chunks(world_root: &Path) -> bool {
    [
        world_root.join("region"),
        world_root.join("dimensions/minecraft/overworld/region"),
    ]
    .iter()
    .any(|dir| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|e| e.path().extension().is_some_and(|x| x == "mca"))
        })
    })
}

/// The ring's `final_density` for the world in `world_root`, over `pack` (a data pack's
/// replacement) or else the game's prepared bundle under `resources`. `None` leaves vanilla's.
/// Called by the `ring-final-density` mixin each time a world's worldgen data is put together.
pub fn ring_final_density(
    world_root: &Path,
    resources: &Path,
    pack: Option<&str>,
) -> Option<String> {
    let result = (|| -> Result<Option<String>, String> {
        let settings = world_ring(world_root)?;
        set_far_ring(settings.as_ref());
        let Some(settings) = settings else {
            return Ok(None);
        };
        let vanilla = vanilla_density(resources, FINAL_DENSITY, pack)?;
        let shape = Shape::of(&settings);
        state::debug::set_generator(format!(
            "ring shape (Z {}..{}, rim {}, wall top Y {})",
            shape.min_z, shape.max_z, shape.thickness, shape.wall_top
        ));
        // Worlds made with the options press through the depth entry (`ring_belt`) instead.
        let fade = world_options(world_root).is_none();
        Ok(Some(shape.wrap(vanilla, fade).to_string()))
    })();
    match result {
        Ok(Some(json)) => Some(json),
        Ok(None) => {
            state::debug::set_generator("vanilla (not a ring)".to_owned());
            None
        }
        Err(e) => {
            set_far_ring(None);
            state::debug::set_generator(format!("vanilla, failed: {e}"));
            None
        }
    }
}

/// The id of the terrain's own copy of a climate entry (`minecraft:overworld/erosion` →
/// `ringworld:terrain/erosion`).
fn terrain_copy(id: &str) -> String {
    format!("{}:terrain/{}", crate::MOD_ID, id.rsplit('/').next().unwrap_or(id))
}

/// Points every reference to a renamed entry in `json` at its new id; returns how many it changed.
fn rename_refs(json: &mut serde_json::Value, renames: &[(String, String)]) -> usize {
    match json {
        serde_json::Value::String(s) => match renames.iter().find(|(from, _)| from == s) {
            Some((_, to)) => {
                *s = to.clone();
                1
            }
            None => 0,
        },
        serde_json::Value::Object(map) => map.values_mut().map(|v| rename_refs(v, renames)).sum(),
        serde_json::Value::Array(list) => list.iter_mut().map(|v| rename_refs(v, renames)).sum(),
        _ => 0,
    }
}

/// Replaces each spelled-out overworld depth (`y gradient 1.5 at -64 to -1.5 at 320` plus
/// `minecraft:overworld/offset`) in `json` by the named entry [`DEPTH`]; returns how many it replaced.
fn name_depth(json: &mut serde_json::Value) -> usize {
    let is_depth = |v: &serde_json::Value| {
        let g = &v["left"];
        v["type"] == "minecraft:add"
            && v["right"] == "minecraft:overworld/offset"
            && g["type"] == "minecraft:gradient"
            && g["axis"] == "y"
            && g["from_coordinate"].as_f64() == Some(-64.0)
            && g["to_coordinate"].as_f64() == Some(320.0)
            && g["from_value"].as_f64() == Some(1.5)
            && g["to_value"].as_f64() == Some(-1.5)
    };
    if is_depth(json) {
        *json = serde_json::Value::String(DEPTH.to_owned());
        return 1;
    }
    match json {
        serde_json::Value::Object(map) => map.values_mut().map(name_depth).sum(),
        serde_json::Value::Array(list) => list.iter_mut().map(name_depth).sum(),
        _ => 0,
    }
}

/// A density entry as the world sees it: a data pack's, else the game's prepared bundle's.
fn vanilla_density(resources: &Path, id: &str, pack: Option<&str>) -> Result<serde_json::Value, String> {
    let text = match pack {
        Some(text) => text.to_owned(),
        None => {
            let bundle = resources.join("worldgen").join("densities.json");
            let text = std::fs::read_to_string(&bundle)
                .map_err(|e| format!("{}: {e}", bundle.display()))?;
            let all: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| format!("densities.json: {e}"))?;
            match &all[id] {
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Null => return Err(format!("densities.json has no {id}")),
                other => other.to_string(),
            }
        }
    };
    serde_json::from_str(&text).map_err(|e| format!("{id}: {e}"))
}

/// The options a ring world was made with: saved with it, or, for a world being made, the ones
/// chosen on the options screen. None for a ring made before the options existed (it keeps
/// vanilla's climate).
fn world_options(world_root: &Path) -> Option<crate::create::options::RingOptions> {
    let saved = world_root
        .join("horizon-mod-data")
        .join(crate::MOD_ID)
        .join(crate::preset::OPTIONS_FILE);
    if let Ok(text) = std::fs::read_to_string(&saved) {
        return Some(crate::create::options::RingOptions::decode(&text));
    }
    if has_overworld_chunks(world_root) {
        return None;
    }
    let options = crate::preset::new_world(Some(world_root))?;
    let config = state::config().ok()?;
    Some(crate::preset::options_for(&config, options.as_deref()))
}

/// The biome belt's overrides for a ring world (`(bundle, id, json)`): the five climate entries
/// driven round the ring and, when some biome is set to never, the Overworld stem with a biome
/// table that leaves it out. `packs` holds a data pack's version of each of `belt::DENSITIES`.
/// Empty for a world that isn't a ring or keeps vanilla's climate.
pub fn ring_belt(
    world_root: &Path,
    resources: &Path,
    seed: i64,
    packs: &[Option<String>],
    pack_sets: &[(String, String)],
) -> Vec<(String, String, String)> {
    let result = (|| -> Result<Vec<(String, String, String)>, String> {
        crate::planner::set_current(None);
        let Some(settings) = world_ring(world_root)? else {
            crate::belt::set_current(None);
            return Ok(Vec::new());
        };
        let Some(opts) = world_options(world_root) else {
            crate::belt::set_current(None);
            return Ok(Vec::new());
        };
        let built = belt_entries(&settings, &opts, resources, seed, packs, pack_sets, true)?;
        let plan = built.plan.unwrap_or_default();
        state::debug::set_belt(format!(
            "{} segments, {} biomes left out; {} structures planned, {} with nowhere to stand",
            built.belt.segments.len(),
            built.left_out,
            plan.planned.len(),
            plan.homeless.len()
        ));
        crate::planner::set_current(Some(plan));
        crate::belt::set_current(Some((built.belt, built.used)));
        Ok(built.out)
    })();
    result.unwrap_or_else(|e| {
        crate::belt::set_current(None);
        state::debug::set_belt(format!("vanilla climate, failed: {e}"));
        Vec::new()
    })
}

/// What `belt_entries` puts together: the overrides, and the belt and plan behind them.
pub struct BeltEntries {
    pub out: Vec<(String, String, String)>,
    pub belt: crate::belt::Belt,
    pub used: Vec<crate::belt::Entry>,
    /// Biomes of the table the belt leaves out.
    pub left_out: usize,
    /// The structure plan, when `structures` was asked for.
    pub plan: Option<crate::planner::Plan>,
}

/// The ring's climate, depth and terrain overrides for `settings` and `opts` and, with `structures`,
/// its structure sets: no state of the open world is read or changed, so the seed preview builds
/// them for a world not made yet.
pub fn belt_entries(
    settings: &RingWorldSettings,
    opts: &crate::create::options::RingOptions,
    resources: &Path,
    seed: i64,
    packs: &[Option<String>],
    pack_sets: &[(String, String)],
    structures: bool,
) -> Result<BeltEntries, String> {
    {
        let path = resources.join("biome-parameters").join("overworld.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let table = crate::belt::parse_table(&text)?;
        let kept = crate::belt::filtered(&table, &opts);
        let used = kept.as_deref().unwrap_or(&table);
        let mut belt = crate::belt::Belt::plan(used, &opts, settings.circumference_blocks(), seed);
        let g = settings.geometry();
        belt.band = Some([g.min_width_z(), g.max_width_z()]);
        let mut out = Vec::new();
        for (k, id) in crate::belt::DENSITIES.iter().enumerate() {
            let vanilla = vanilla_density(resources, id, packs.get(k).and_then(|p| p.as_deref()))?;
            out.push(("densities".to_owned(), id.to_string(), belt.wrap(k, vanilla).to_string()));
        }
        // The walls' press, through the depth both terrain and biomes read.
        let depth = vanilla_density(resources, DEPTH, packs.get(5).and_then(|p| p.as_deref()))?;
        out.push(("densities".to_owned(), DEPTH.to_owned(), Shape::of(&settings).depth_wrap(depth).to_string()));
        let mut preliminary = vanilla_density(resources, PRELIMINARY, packs.get(6).and_then(|p| p.as_deref()))?;
        if name_depth(&mut preliminary) > 0 {
            out.push(("densities".to_owned(), PRELIMINARY.to_owned(), preliminary.to_string()));
        }
        // The land's shape reads looser copies of erosion and weirdness.
        let terrain = belt.terrain();
        let mut renames = Vec::new();
        for k in crate::belt::TERRAIN_AXES {
            let id = crate::belt::DENSITIES[k];
            let copy = terrain_copy(id);
            let vanilla = vanilla_density(resources, id, packs.get(k).and_then(|p| p.as_deref()))?;
            out.push(("densities".to_owned(), copy.clone(), terrain.wrap(k, vanilla).to_string()));
            renames.push((id.to_owned(), copy));
        }
        for (n, id) in TERRAIN_READERS.iter().enumerate() {
            let mut json = vanilla_density(resources, id, packs.get(7 + n).and_then(|p| p.as_deref()))?;
            if rename_refs(&mut json, &renames) > 0 {
                out.push(("densities".to_owned(), id.to_string(), json.to_string()));
            }
        }
        {
            let kept = used;
            let stem = serde_json::json!({
                "type": "minecraft:overworld",
                "generator": {
                    "type": "minecraft:noise",
                    "settings": "minecraft:overworld",
                    "biome_source": crate::belt::biome_source_json(kept),
                },
            });
            out.push(("dimensions".to_owned(), "minecraft:overworld".to_owned(), stem.to_string()));
        }
        if !structures {
            let used = used.to_vec();
            return Ok(BeltEntries { out, belt, left_out: table.len() - used.len(), used, plan: None });
        }
        // Structures: a planned start for every always-structure, never-structures out of their sets.
        let structure_biomes = crate::create::catalog::read_structures(resources);
        let plan = crate::planner::plan(&belt, &structure_biomes, &opts, seed);
        for p in &plan.planned {
            out.push(("structure_sets".to_owned(), p.set_id(), p.set_json().to_string()));
        }
        let mut sets: BTreeMap<String, String> = BTreeMap::new();
        let bundle = resources.join("worldgen").join("structure_sets.json");
        if let Ok(text) = std::fs::read_to_string(&bundle)
            && let Ok(serde_json::Value::Object(all)) = serde_json::from_str::<serde_json::Value>(&text)
        {
            for (id, v) in all {
                let json = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
                sets.insert(id, json);
            }
        }
        for (id, json) in pack_sets {
            sets.insert(id.clone(), json.clone());
        }
        for (id, json) in &sets {
            if let Some(filtered) = crate::planner::filter_set(json, &opts) {
                out.push(("structure_sets".to_owned(), id.clone(), filtered));
            }
        }
        let used = used.to_vec();
        Ok(BeltEntries { out, belt, left_out: table.len() - used.len(), used, plan: Some(plan) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::{
        RingGeometry, settings::RingWorldGenerationSettings, wall_pattern::rim_depth_at_z,
        wall_style::RingWallStyle,
    };

    fn settings() -> RingWorldSettings {
        RingWorldSettings::for_new_world(
            256,
            16_384,
            0,
            213,
            RingWallStyle::DEFAULT,
            RingWorldGenerationSettings::DEFAULT,
        )
        .unwrap()
    }

    #[test]
    fn a_far_cell_reaching_a_rim_is_shaped_as_wall() {
        let s = Shape::of(&settings());
        let rim = |z| s.region(z) == Region::Rim;
        // A cell whose centre is in the interior but whose edge reaches the rim: a rim Z.
        let z0 = s.max_z - s.thickness - 20;
        assert!(!rim(z0 + 16) && rim(cell_z(&s, z0, 32)));
        // A cell whose centre is outside the band (void) but reaches the rim: a rim Z.
        assert!(rim(cell_z(&s, s.min_z - 24, 32)));
        // A cell all inside the band, away from the rims: its centre.
        assert_eq!(cell_z(&s, 0, 16), 8);
        // A cell all on the rim: its own centre.
        assert_eq!(cell_z(&s, s.min_z, 8), s.min_z + 4);
    }

    #[test]
        fn regions_match_the_rim_pass() {
        let s = settings();
        let shape = Shape::of(&s);
        let g = RingGeometry::new(256, 16_384).unwrap();
        for z in -200..200 {
            let expected = if z < g.min_width_z() || z > g.max_width_z() {
                Region::Exterior
            } else if rim_depth_at_z(&g, &s.wall_style(), z).is_some() {
                Region::Rim
            } else {
                Region::Interior
            };
            assert_eq!(shape.region(z), expected, "z {z}");
        }
    }

    #[test]
    fn no_water_outside_and_nothing_above_the_walls() {
        let shape = Shape::of(&settings());
        assert_eq!(shape.wall_top, 149);
        let at = |y, z| {
            let r = shape.region(z);
            shape
                .floor(r, y)
                .max(shape.ceiling(r, y).min(-1.0 + shape.fade(r, z, y)))
        };
        // Outside: solid under sea level (no aquifer water), air from it up.
        assert!(at(62, 200) > 0.0 && at(63, 200) < 0.0);
        // Rim: solid to the wall top, air above.
        assert!(at(148, -128) > 0.0 && at(149, -128) < 0.0);
        // Interior: the floor is solid, the rest is vanilla's (here air).
        assert!(at(-60, 0) > 0.0 && at(-59, 0) < 0.0);
    }

    #[test]
    fn fill_gives_what_sample_gives() {
        let shape = Shape::of(&settings());
        for kind in [Kind::Ceiling, Kind::Floor, Kind::Fade, Kind::FadeDepth] {
            let f = Bound { shape, kind };
            let (origin, step, count) = ([5, -64, -140], [4, 8, 4], [3usize, 48usize, 20usize]);
            let mut out = vec![f32::NAN; 3 * 48 * 20];
            f.fill(origin, step, count, 0, &mut out);
            let mut i = 0;
            for k in 0..20 {
                for x in 0..3 {
                    for j in 0..48i32 {
                        let p = [
                            origin[0] + x * step[0],
                            origin[1] + j * step[1],
                            origin[2] + k * step[2],
                        ];
                        assert_eq!(out[i], f.sample(p, 0), "{p:?}");
                        i += 1;
                    }
                }
            }
        }
    }

    #[test]
    fn the_wrap_names_both_bounds_and_decodes() {
        let shape = Shape::of(&settings());
        let json = shape.wrap(serde_json::json!("minecraft:overworld/base"), true);
        assert_eq!(json["type"], "minecraft:max");
        assert_eq!(json["left"]["left"]["left"], "minecraft:overworld/base");
        assert_eq!(json["left"]["left"]["right"]["type"], "ringworld:fade");
        assert_eq!(json["left"]["right"]["type"], "ringworld:ceiling");
        assert_eq!(json["right"]["type"], "ringworld:floor");
        assert_eq!(Shape::decode(&json["right"].to_string()).unwrap(), shape);
        let plain = shape.wrap(serde_json::json!("minecraft:overworld/base"), false);
        assert_eq!(plain["left"]["left"], "minecraft:overworld/base");
        let depth = shape.depth_wrap(serde_json::json!(DEPTH));
        assert_eq!(depth["right"]["type"], "ringworld:fade_depth");
    }
}

#[cfg(test)]
mod fade_tests {
    #[test]
    fn pieces_reaching_a_rim_are_not_clear() {
        let inside = [-100, 100];
        assert!(super::clear_of_rims(inside, -100, 100));
        assert!(super::clear_of_rims(inside, -20, 30));
        assert!(!super::clear_of_rims(inside, -101, 0));
        assert!(!super::clear_of_rims(inside, 90, 101));
    }

    #[test]
    fn the_preliminary_surface_reads_the_pressed_depth() {
        let mut json = serde_json::json!({"type": "minecraft:find_top_surface", "density": {"type": "minecraft:mul",
            "left": {"type": "minecraft:add", "left": {"type": "minecraft:gradient", "axis": "y",
                "from_coordinate": -64, "from_value": 1.5, "to_coordinate": 320, "to_value": -1.5},
                "right": "minecraft:overworld/offset"}, "right": "minecraft:overworld/factor"}});
        assert_eq!(super::name_depth(&mut json), 1);
        assert_eq!(json["density"]["left"], super::DEPTH);
    }

    #[test]
    fn terrain_readers_point_at_the_terrain_copies() {
        let renames = vec![("minecraft:overworld/erosion".to_owned(), super::terrain_copy("minecraft:overworld/erosion"))];
        let mut json = serde_json::json!({"type": "minecraft:spline", "spline": {"coordinate": "minecraft:overworld/erosion",
            "points": [{"value": {"coordinate": "minecraft:overworld/continents"}}]}});
        assert_eq!(super::rename_refs(&mut json, &renames), 1);
        assert_eq!(json["spline"]["coordinate"], "ringworld:terrain/erosion");
        assert_eq!(json["spline"]["points"][0]["value"]["coordinate"], "minecraft:overworld/continents");
    }

    use super::*;
    use crate::ring::settings::RingWorldGenerationSettings;

    fn settings() -> RingWorldSettings {
        RingWorldSettings::for_new_world(
            256,
            16_384,
            0,
            213,
            RingWallStyle::DEFAULT,
            RingWorldGenerationSettings::DEFAULT,
        )
        .unwrap()
    }

    #[test]
    fn the_press_is_strongest_at_the_walls_and_gone_mid_band() {
        let s = Shape::of(&settings());
        let face = s.min_z + s.thickness;
        assert_eq!(s.fade_weight(face), 1.0);
        assert_eq!(s.fade_weight(s.max_z - s.thickness), 1.0);
        assert_eq!(s.fade_weight(face + FADE_WIDTH), 0.0);
        assert_eq!(s.fade_weight(0), 0.0);
        assert!(s.fade_weight(face + FADE_WIDTH / 2) > 0.0);
        // Only above the base, and only inside.
        assert_eq!(s.fade(Region::Interior, face, FADE_BASE), 0.0);
        assert!(s.fade(Region::Interior, face, 200) < -10.0);
        assert_eq!(s.fade(Region::Rim, s.min_z, 200), 0.0);
        assert!(s.fade(Region::Interior, face, 319) >= s.fade_min());
        // Above the top (far sampling's coarse cells) it stays in range.
        assert!(s.fade(Region::Interior, face, 400) >= s.fade_min());
        assert!(s.fade_depth(Region::Interior, face, 400) >= s.fade_min() * FADE_BLOCKS_PER_UNIT / FADE_DEPTH_BLOCKS_PER_UNIT);
    }

    #[test]
    fn far_columns_follow_the_open_ring() {
        set_far_ring(None);
        assert_eq!(far_column(0, 500), Far::Keep);
        set_far_ring(Some(&settings()));
        assert_eq!(far_column(0, 500), Far::Void);
        assert_eq!(far_column(0, 0), Far::Keep);
        assert_eq!(far_column(0, -106), Far::Trim { top: 149 });
        let runs = far_wall_runs(0, -128);
        assert!(!runs.is_empty() && runs[0].0 == -64 && runs.iter().all(|r| r.1 <= 149));
        assert!(far_wall_runs(0, 0).is_empty());
        assert!(matches!(far_column(0, -128), Far::Wall { top: 149, .. }));
        set_far_ring(None);
    }
}

#[cfg(test)]
mod loop_tests {
    use super::*;

    fn medium() -> RingGeometry {
        RingGeometry::new(256, 16_384).unwrap()
    }

    #[test]
    fn noise_repeats_exactly_once_a_lap() {
        let noise = RingNoise::new(medium(), noise_mapping::CURRENT);
        for x in [-1, 0, 5_000, 16_383] {
            for z in [-128, 0, 127] {
                assert_eq!(noise.map(x, z), noise.map(x + 16_384, z));
            }
        }
        // Half a lap away reads the opposite side of the circle, not the same place.
        assert_ne!(noise.map(0, 0), noise.map(8_192, 0));
        assert_eq!(noise.seed_chunk(1_024, 3), [0, 3]);
        assert_eq!(noise.seed_chunk(-1, 3), [1_023, 3]);
    }

    #[test]
    fn the_warp_closes_the_ring_at_the_surface() {
        let g = medium();
        let (radius, eye) = warp_of(&g, 64.0).unwrap();
        // One lap of X is one full turn of the bend.
        assert!((16_384.0 / radius - std::f32::consts::TAU).abs() < 1e-5);
        // A camera on the reference surface is one radius below the axis.
        assert!((eye - radius).abs() < 1e-3);
        // Higher up, nearer the axis.
        let (_, high) = warp_of(&g, 164.0).unwrap();
        assert!((eye - high - 100.0).abs() < 1e-3);
        assert!(warp_of(&g, g.physical_center_y()).is_none());
    }
}

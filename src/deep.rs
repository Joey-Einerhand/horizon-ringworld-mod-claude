//! The land over a deep cave biome (Deep Dark) goes deep enough for it.
//!
//! The game puts Deep Dark where the depth climate is about 1.1: only far under high mountains. An ancient
//! city starts at Y -27, and there the depth passes 1.05 only where the land stands above Y 107 or so.
//! Peaks on a ring are often lower, so a ring could have its Deep Dark as a thin sheet at the very bottom,
//! or hardly at all, and no place for a city. `ringworld:deep` is a lower bound on the depth: under the
//! core of a segment with such a cave it is the cave's own depth from Y -24 down, and falls off above that
//! and along the ring. What is above Y 0 never notices.

use crate::belt::{Belt, Entry};
use mod_api::{DensityFunction, DensityFunctionType, serde_json};
use std::sync::Arc;

pub const DEEP: &str = "deep";
/// From this Y down a core's depth is the cave's.
const FULL_Y: i32 = -24;
/// Blocks, up or along the ring, over which the bound falls by 1.
const FALL: f32 = 32.0;
/// Where the bound says nothing.
const NONE: f32 = -8.0;
/// A cave whose entry starts at this depth or below needs the bound; the others lie nearer the surface.
const DEEP_FROM: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Core {
    centre: i32,
    half: i32,
    depth: f32,
}

/// `depth` (a density's JSON) bounded from below under the deep caves of `belt`.
pub fn wrap(belt: &Belt, table: &[Entry], depth: serde_json::Value) -> serde_json::Value {
    let cores: Vec<serde_json::Value> = belt
        .segments
        .iter()
        .filter_map(|s| {
            let cave = s.cave.as_ref()?;
            let entry = table.iter().find(|e| &e.biome == cave && e.depth[0] >= DEEP_FROM)?;
            Some(serde_json::json!([s.centre(), s.core_half(), (entry.depth[0] + entry.depth[1]) / 2.0]))
        })
        .collect();
    if cores.is_empty() {
        return depth;
    }
    let bound = serde_json::json!({
        "type": format!("{}:{DEEP}", crate::MOD_ID), "circumference": belt.circumference, "cores": cores,
    });
    serde_json::json!({ "type": "minecraft:max", "left": depth, "right": bound })
}

pub struct DeepType;

impl DensityFunctionType for DeepType {
    fn decode(&self, json: &str) -> Result<Arc<dyn DensityFunction>, String> {
        let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let circumference = v["circumference"].as_i64().filter(|c| *c > 0).ok_or("circumference must be positive")? as i32;
        let mut cores = Vec::new();
        for c in v["cores"].as_array().ok_or("cores must be a list")? {
            let n = |k: usize| c[k].as_f64().ok_or("a core is its centre, half its length and a depth");
            cores.push(Core { centre: n(0)? as i32, half: n(1)? as i32, depth: n(2)? as f32 });
        }
        Ok(Arc::new(Deep { circumference, cores }))
    }
}

struct Deep {
    circumference: i32,
    cores: Vec<Core>,
}

impl Deep {
    /// The bound at `x` below [`FULL_Y`].
    fn along(&self, x: i32) -> f32 {
        let bound = |c: &Core| {
            let d = (x - c.centre).rem_euclid(self.circumference);
            let past = d.min(self.circumference - d) - c.half;
            c.depth - past.max(0) as f32 / FALL
        };
        self.cores.iter().map(bound).fold(NONE, f32::max)
    }

    fn at(along: f32, y: i32) -> f32 {
        (along - (y - FULL_Y).max(0) as f32 / FALL).max(NONE)
    }
}

impl DensityFunction for Deep {
    fn range(&self) -> [f32; 2] {
        [NONE, self.cores.iter().map(|c| c.depth).fold(NONE, f32::max)]
    }

    fn sample(&self, [x, y, _]: [i32; 3], _: i64) -> f32 {
        Self::at(self.along(x), y)
    }

    fn fill(&self, origin: [i32; 3], step: [i32; 3], count: [usize; 3], _: i64, out: &mut [f32]) {
        // y fastest, then x, then z; the value never depends on z.
        let layer = count[0] * count[1];
        if layer == 0 || count[2] == 0 {
            return;
        }
        for i in 0..count[0] {
            let along = self.along(origin[0].wrapping_add((i as i32).wrapping_mul(step[0])));
            for j in 0..count[1] {
                out[i * count[1] + j] = Self::at(along, origin[1].wrapping_add((j as i32).wrapping_mul(step[1])));
            }
        }
        for k in 1..count[2] {
            out.copy_within(0..layer, k * layer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deep() -> Deep {
        Deep { circumference: 8192, cores: vec![Core { centre: 20, half: 60, depth: 1.1 }] }
    }

    #[test]
    fn a_core_is_deep_below_and_untouched_above() {
        let d = deep();
        let at = |x, y| d.sample([x, y, 5], 0);
        assert_eq!(at(20, -27), 1.1);
        assert_eq!(at(20, -60), 1.1);
        // Across the seam, and laps on.
        assert_eq!(at(8192 - 40, -27), 1.1);
        assert_eq!(at(20 + 3 * 8192, -27), 1.1);
        // Below any land's own depth from Y 24 up, and away from the core.
        assert!(at(20, 24) < -0.3 && at(20, 64) < -1.0);
        assert!(at(200, -27) < -2.0 && at(4000, -27) == NONE);
    }

    #[test]
    fn fill_gives_what_sample_gives() {
        let d = deep();
        let (origin, step, count) = ([-100, -64, -8], [16, 8, 4], [12usize, 14usize, 3usize]);
        let mut out = vec![f32::NAN; 12 * 14 * 3];
        d.fill(origin, step, count, 0, &mut out);
        let mut index = 0;
        for k in 0..3 {
            for i in 0..12 {
                for j in 0..14 {
                    let p = [origin[0] + i * 16, origin[1] + j * 8, origin[2] + k * 4];
                    assert_eq!(out[index], d.sample(p, 0), "{p:?}");
                    index += 1;
                }
            }
        }
    }

    #[test]
    fn only_deep_caves_ask_for_it() {
        let entry = |biome: &str, depth: [f32; 2]| Entry { biome: biome.into(), ranges: [[-1.0, 1.0]; 5], depth, offset: 0.0 };
        let table = [entry("a:deep", [1.1, 1.1]), entry("a:cave", [0.2, 0.9]), entry("a:land", [0.0, 0.0])];
        let mut belt = Belt::plan(&table, &crate::create::options::RingOptions::default(), 8192, 1);
        let vanilla = serde_json::json!("minecraft:overworld/depth");
        let mut wrapped = |cave: &str| {
            belt.segments[0].cave = Some(cave.to_owned());
            wrap(&belt, &table, vanilla.clone())
        };
        assert_eq!(wrapped("a:cave"), vanilla);
        let deep = wrapped("a:deep");
        assert_eq!(deep["type"], "minecraft:max");
        assert!(DeepType.decode(&deep["right"].to_string()).is_ok());
    }
}

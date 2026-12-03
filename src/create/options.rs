//! The Ringworld options a new world is made with: chosen on the options screen (Create New World →
//! Customize), kept in the Overworld's dimension stem as properties text until the world is made,
//! then saved with the world and fixed.

use crate::ring::config::{RingWorldConfig, parse_properties};
use crate::ring::{report, settings};
use std::collections::BTreeMap;

/// A biome's or structure's box: placed at least once, left to chance, or never.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tri {
    Always,
    Chance,
    Never,
}

impl Tri {
    pub fn next(self) -> Tri {
        match self {
            Tri::Always => Tri::Chance,
            Tri::Chance => Tri::Never,
            Tri::Never => Tri::Always,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Tri::Always => "Always (guaranteed at least once)",
            Tri::Chance => "By chance (vanilla generation decides)",
            Tri::Never => "Never",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Tri::Always => "always",
            Tri::Chance => "chance",
            Tri::Never => "never",
        }
    }
    fn from_key(k: &str) -> Option<Tri> {
        [Tri::Always, Tri::Chance, Tri::Never].into_iter().find(|t| t.key() == k)
    }
}

/// Cave biomes and the surface biome each lies under: a guaranteed cave guarantees its land.
pub const CAVE_LAND: [(&str, &str); 3] = [
    ("minecraft:deep_dark", "minecraft:jagged_peaks"),
    ("minecraft:dripstone_caves", "minecraft:windswept_hills"),
    ("minecraft:lush_caves", "minecraft:jungle"),
];

/// A biome's default: always.
pub fn default_biome(_id: &str) -> Tri {
    Tri::Always
}

/// A structure's default: always, except villages: only the plains village.
pub fn default_structure(id: &str) -> Tri {
    let path = id.rsplit(':').next().unwrap_or(id);
    if path.starts_with("village_") && path != "village_plains" {
        Tri::Never
    } else {
        Tri::Always
    }
}

/// The preset editor's screen id.
pub const SCREEN: &str = "ringworld:options";

pub const DEFAULT_CIRCUMFERENCE: i32 = settings::DEFAULT_CIRCUMFERENCE;
pub const DEFAULT_WIDTH: i32 = settings::DEFAULT_WIDTH;
pub const DEFAULT_WALL_HEIGHT: i32 = settings::DEFAULT_WALL_HEIGHT;

/// Custom sizes: the circumference in steps of 256, the width in steps of 16.
pub const CIRCUMFERENCE_RANGE: (i32, i32, i32) = (2048, 65536, 256);
pub const WIDTH_RANGE: (i32, i32, i32) = (128, 1024, 16);
/// Blocks from the world's bottom (Y −64): a top at Y 64 … 312 (376 keeps the clouds 8 above the wall,
/// under Y 320).
pub const WALL_HEIGHT_RANGE: (i32, i32, i32) = (128, 376, 1);
/// The world's bottom: the wall's top is at this plus its height, minus one.
pub const WORLD_BOTTOM: i32 = -64;

/// A walking player's speed, blocks a second.
pub const WALK_SPEED: f64 = 4.317;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Default,
    Large,
    Custom,
}

impl Size {
    pub const ALL: [Size; 4] = [Size::Small, Size::Default, Size::Large, Size::Custom];

    /// Circumference and width; Small is half of Default each way, Large double.
    pub fn dims(self) -> Option<(i32, i32)> {
        match self {
            Size::Small => Some((DEFAULT_CIRCUMFERENCE / 2, DEFAULT_WIDTH / 2)),
            Size::Default => Some((DEFAULT_CIRCUMFERENCE, DEFAULT_WIDTH)),
            Size::Large => Some((DEFAULT_CIRCUMFERENCE * 2, DEFAULT_WIDTH * 2)),
            Size::Custom => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Size::Small => "Small",
            Size::Default => "Default",
            Size::Large => "Large",
            Size::Custom => "Custom",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Default => "default",
            Size::Large => "large",
            Size::Custom => "custom",
        }
    }

    fn from_key(key: &str) -> Option<Size> {
        Size::ALL.into_iter().find(|s| s.key() == key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RingOptions {
    pub size: Size,
    pub circumference: i32,
    pub width: i32,
    pub wall_height: i32,
    /// None: Random.
    pub spawn_biome: Option<String>,
    pub ring_river: bool,
    /// Biomes set away from their default.
    pub biomes: BTreeMap<String, Tri>,
    /// Structures set away from their default.
    pub structures: BTreeMap<String, Tri>,
}

impl Default for RingOptions {
    fn default() -> Self {
        Self {
            size: Size::Default,
            circumference: DEFAULT_CIRCUMFERENCE,
            width: DEFAULT_WIDTH,
            wall_height: DEFAULT_WALL_HEIGHT,
            spawn_biome: None,
            ring_river: false,
            biomes: BTreeMap::new(),
            structures: BTreeMap::new(),
        }
    }
}

impl RingOptions {
    pub fn set_size(&mut self, size: Size) {
        self.size = size;
        if let Some((c, w)) = size.dims() {
            self.circumference = c;
            self.width = w;
        }
        self.width = self.width.min(max_width_for(self.circumference));
    }

    pub fn set_circumference(&mut self, c: i32) {
        self.circumference = snap(c, CIRCUMFERENCE_RANGE);
        self.width = self.width.min(max_width_for(self.circumference));
    }

    pub fn set_width(&mut self, w: i32) {
        self.width = snap(w, WIDTH_RANGE).min(max_width_for(self.circumference));
    }

    /// A biome's setting as chosen.
    pub fn biome(&self, id: &str) -> Tri {
        self.biomes.get(id).copied().unwrap_or_else(|| default_biome(id))
    }

    /// The cave biome that forces this biome to always, if one does.
    pub fn forced_by(&self, id: &str) -> Option<&'static str> {
        CAVE_LAND
            .iter()
            .find(|(cave, land)| *land == id && self.biome(cave) == Tri::Always)
            .map(|(cave, _)| *cave)
    }

    /// A biome's setting as the world gets it (a guaranteed cave forces its land).
    pub fn effective_biome(&self, id: &str) -> Tri {
        if self.forced_by(id).is_some() { Tri::Always } else { self.biome(id) }
    }

    pub fn set_biome(&mut self, id: &str, t: Tri) {
        if t == default_biome(id) {
            self.biomes.remove(id);
        } else {
            self.biomes.insert(id.to_owned(), t);
        }
    }

    pub fn structure(&self, id: &str) -> Tri {
        self.structures.get(id).copied().unwrap_or_else(|| default_structure(id))
    }

    pub fn set_structure(&mut self, id: &str, t: Tri) {
        if t == default_structure(id) {
            self.structures.remove(id);
        } else {
            self.structures.insert(id.to_owned(), t);
        }
    }

    pub fn set_wall_height(&mut self, h: i32) {
        self.wall_height = snap(h, WALL_HEIGHT_RANGE);
    }

    /// The wall top's Y.
    pub fn wall_top_y(&self) -> i32 {
        WORLD_BOTTOM + self.wall_height - 1
    }

    pub fn radius(&self) -> f64 {
        f64::from(self.circumference) / std::f64::consts::TAU
    }

    /// Minutes for a walking lap.
    pub fn lap_minutes(&self) -> f64 {
        f64::from(self.circumference) / WALK_SPEED / 60.0
    }

    /// Why the generator would refuse these sizes, if it would.
    pub fn problem(&self) -> Option<String> {
        report::validate_new_world_layout(
            self.width,
            self.circumference,
            self.wall_height,
            wall_thickness(),
        )
        .err()
        .map(|e| e.to_string())
    }

    pub fn encode(&self) -> String {
        let mut out = String::new();
        let mut put = |k: &str, v: String| out.push_str(&format!("{k}={v}\n"));
        put("size", self.size.key().to_owned());
        put("circumferenceBlocks", self.circumference.to_string());
        put("widthBlocks", self.width.to_string());
        put("wallHeightBlocks", self.wall_height.to_string());
        put(
            "spawnBiome",
            self.spawn_biome.clone().unwrap_or_else(|| "random".to_owned()).replace(':', "\\:"),
        );
        put("ringRiver", self.ring_river.to_string());
        for (id, t) in &self.biomes {
            put(&format!("biome.{}", id.replace(':', r"\:")), t.key().to_owned());
        }
        for (id, t) in &self.structures {
            put(&format!("structure.{}", id.replace(':', r"\:")), t.key().to_owned());
        }
        out
    }

    /// Lenient: a missing or bad key keeps its default.
    pub fn decode(text: &str) -> Self {
        let map = parse_properties(text);
        let int = |k: &str| map.get(k).and_then(|v| v.trim().parse::<i32>().ok());
        let mut o = RingOptions::default();
        if let Some(size) = map.get("size").and_then(|v| Size::from_key(v.trim())) {
            o.size = size;
        }
        match o.size.dims() {
            Some((c, w)) => {
                o.circumference = c;
                o.width = w;
            }
            None => {
                o.set_circumference(int("circumferenceBlocks").unwrap_or(DEFAULT_CIRCUMFERENCE));
                o.set_width(int("widthBlocks").unwrap_or(DEFAULT_WIDTH));
            }
        }
        if let Some(h) = int("wallHeightBlocks") {
            o.set_wall_height(h);
        }
        o.spawn_biome = map
            .get("spawnBiome")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty() && v != "random");
        o.ring_river = map.get("ringRiver").is_some_and(|v| v.trim() == "true");
        for (k, v) in &map {
            let Some(t) = Tri::from_key(v.trim()) else { continue };
            if let Some(id) = k.strip_prefix("biome.") {
                o.set_biome(id, t);
            } else if let Some(id) = k.strip_prefix("structure.") {
                o.set_structure(id, t);
            }
        }
        o
    }
}

/// The rim walls' thickness (fixed: the wall stays as it is).
pub fn wall_thickness() -> i32 {
    RingWorldConfig::default().wall_style.thickness_blocks()
}

/// The widest band the circumference allows (the terrain noise needs room inside the ring).
pub fn max_width_for(circumference: i32) -> i32 {
    let (lo, hi, step) = WIDTH_RANGE;
    let mut w = hi;
    while w > lo
        && report::validate_new_world_layout(w, circumference, DEFAULT_WALL_HEIGHT, wall_thickness())
            .is_err()
    {
        w -= step;
    }
    w
}

pub fn snap(v: i32, (lo, hi, step): (i32, i32, i32)) -> i32 {
    let v = v.clamp(lo, hi);
    (lo + ((v - lo) as f32 / step as f32).round() as i32 * step).min(hi)
}

/// A biome id as a name: `minecraft:snowy_taiga` → "Snowy Taiga".
pub fn pretty(id: &str) -> String {
    let path = id.rsplit(':').next().unwrap_or(id);
    path.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_built_from_default() {
        assert_eq!(Size::Default.dims(), Some((16384, 256)));
        assert_eq!(Size::Small.dims(), Some((8192, 128)));
        assert_eq!(Size::Large.dims(), Some((32768, 512)));
        assert_eq!(DEFAULT_WALL_HEIGHT, 213);
    }

    #[test]
    fn every_preset_is_a_valid_ring() {
        for size in [Size::Small, Size::Default, Size::Large] {
            let mut o = RingOptions::default();
            o.set_size(size);
            assert_eq!(o.problem(), None, "{size:?}");
        }
    }

    #[test]
    fn round_trips_and_defaults() {
        let mut o = RingOptions::default();
        o.set_size(Size::Custom);
        o.set_circumference(20000);
        o.set_width(300);
        o.set_wall_height(250);
        o.spawn_biome = Some("minecraft:plains".into());
        o.ring_river = true;
        assert_eq!(RingOptions::decode(&o.encode()), o);
        assert_eq!(RingOptions::decode(""), RingOptions::default());
        assert_eq!(o.circumference % 16, 0);
        assert_eq!(o.width % 16, 0);
    }

    #[test]
    fn width_is_held_inside_what_the_circumference_allows() {
        let mut o = RingOptions::default();
        o.set_size(Size::Custom);
        o.set_circumference(2048);
        o.set_width(1024);
        assert!(o.width < 1024);
        assert_eq!(o.problem(), None);
    }

    #[test]
    fn defaults_and_caves() {
        let mut o = RingOptions::default();
        assert_eq!(o.structure("minecraft:village_plains"), Tri::Always);
        assert_eq!(o.structure("minecraft:village_desert"), Tri::Never);
        assert_eq!(o.structure("minecraft:igloo"), Tri::Always);
        assert_eq!(o.forced_by("minecraft:jungle"), Some("minecraft:lush_caves"));
        o.set_biome("minecraft:jungle", Tri::Never);
        assert_eq!(o.effective_biome("minecraft:jungle"), Tri::Always);
        o.set_biome("minecraft:lush_caves", Tri::Chance);
        assert_eq!(o.effective_biome("minecraft:jungle"), Tri::Never);
        o.set_structure("minecraft:village_desert", Tri::Chance);
        let back = RingOptions::decode(&o.encode());
        assert_eq!(back, o);
        o.set_structure("minecraft:village_desert", Tri::Never);
        assert!(o.structures.is_empty());
    }

    #[test]
    fn names_read_well() {
        assert_eq!(pretty("minecraft:snowy_taiga"), "Snowy Taiga");
    }
}

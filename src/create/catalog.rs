//! What the options screen offers: the game's Overworld biomes and structures, grouped, and which
//! biomes each structure can stand in. Read once on the title screen (the `ring-default-preset`
//! mixin hands over the biome registry and the game's data folder).

use mod_api::serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug, Default)]
pub struct Catalog {
    /// Overworld biome ids, by name.
    pub biomes: Vec<String>,
    /// Overworld structure ids, by name.
    pub structures: Vec<String>,
    /// The biomes each structure can generate in.
    pub structure_biomes: BTreeMap<String, BTreeSet<String>>,
    /// The game's structures that stand in no Overworld biome.
    elsewhere: BTreeSet<String>,
    /// The structures its data puts under the ground.
    buried: BTreeSet<String>,
    /// The group of each biome no list here names, told from the game's data.
    groups: BTreeMap<String, &'static str>,
}

static CATALOG: Mutex<Option<Catalog>> = Mutex::new(None);

/// Biomes that are not the Overworld's, for when the game's biome table can't be read.
const NOT_OVERWORLD_BIOMES: [&str; 11] = [
    "minecraft:nether_wastes",
    "minecraft:soul_sand_valley",
    "minecraft:crimson_forest",
    "minecraft:warped_forest",
    "minecraft:basalt_deltas",
    "minecraft:the_end",
    "minecraft:end_highlands",
    "minecraft:end_midlands",
    "minecraft:small_end_islands",
    "minecraft:end_barrens",
    "minecraft:the_void",
];

/// Structures of the Nether and the End, for when nothing was read yet.
const NOT_OVERWORLD_STRUCTURES: [&str; 5] = [
    "minecraft:bastion_remnant",
    "minecraft:end_city",
    "minecraft:fortress",
    "minecraft:nether_fossil",
    "minecraft:ruined_portal_nether",
];

pub fn known() -> bool {
    CATALOG.lock().unwrap().is_some()
}

pub fn get() -> Catalog {
    CATALOG.lock().unwrap().clone().unwrap_or_default()
}

/// Called once from the title screen: the biome registry's names and the game's data folder.
pub fn set(biome_names: Vec<String>, resources: &Path) {
    let mut guard = CATALOG.lock().unwrap();
    if guard.is_some() {
        return;
    }
    *guard = Some(read(resources, biome_names));
}

/// The Overworld's biomes and structures from the game's data folder. The biomes are those of the
/// biome table, which the belt is planned from; `names` stands in when it can't be read.
pub fn read(resources: &Path, names: Vec<String>) -> Catalog {
    let table = overworld_table(resources);
    let mut out = Catalog::default();
    let placed: BTreeSet<String> = table.iter().map(|e| e.biome.clone()).collect();
    out.biomes = if placed.is_empty() {
        names.into_iter().filter(|n| !NOT_OVERWORLD_BIOMES.contains(&n.as_str())).collect()
    } else {
        placed.iter().cloned().collect()
    };
    out.biomes.sort_by_key(|n| super::options::pretty(n));

    let data = resources.join("data");
    let mountains: BTreeSet<String> = ["#minecraft:is_mountain", "#minecraft:is_hill"]
        .iter()
        .flat_map(|tag| biome_list(&data, &Value::from(*tag), 0))
        .collect();
    let oceans = biome_list(&data, &Value::from("#minecraft:is_ocean"), 0);
    for id in out.biomes.iter().filter(|id| named_biome_group(id).is_none()) {
        let mut entries = table.iter().filter(|e| e.biome == *id).peekable();
        let group = if entries.peek().is_some() && !entries.any(|e| e.surface()) {
            "Cave"
        } else if oceans.contains(id) {
            "Ocean"
        } else if mountains.contains(id) {
            "Mountains"
        } else {
            climate_group(&data, id)
        };
        out.groups.insert(id.clone(), group);
    }

    for (ns, path) in json_files(&data, "worldgen/structure") {
        let id = format!("{ns}:{path}");
        let file = data.join(&ns).join("worldgen/structure").join(format!("{path}.json"));
        let json = read_json(&file).unwrap_or_default();
        let biomes = biome_list(&data, &json["biomes"], 0);
        let overworld = if biomes.is_empty() || placed.is_empty() {
            !NOT_OVERWORLD_STRUCTURES.contains(&id.as_str())
        } else {
            !biomes.is_disjoint(&placed)
        };
        if !overworld {
            out.elsewhere.insert(id);
            continue;
        }
        let within = |key: &str, of: &[&str]| {
            json[key].as_str().is_some_and(|v| of.contains(&v.rsplit(':').next().unwrap_or(v)))
        };
        if within("step", &["underground_structures", "underground_decoration"])
            || within("terrain_adaptation", &["bury", "encapsulate"])
        {
            out.buried.insert(id.clone());
        }
        out.structure_biomes.insert(id, biomes);
    }
    out.structures = out.structure_biomes.keys().cloned().collect();
    out.structures.sort_by_key(|n| super::options::pretty(n));
    out
}

/// The group of a biome by its own climate.
fn climate_group(data: &Path, id: &str) -> &'static str {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let file = data.join(ns).join("worldgen/biome").join(format!("{path}.json"));
    let Some(json) = read_json(&file) else { return "Other" };
    match json["temperature"].as_f64() {
        None => "Other",
        Some(t) if t < 0.3 => "Cold",
        Some(_) if json["has_precipitation"].as_bool() == Some(false) => "Dry",
        Some(t) if t > 0.9 => "Warm",
        Some(_) => "Temperate",
    }
}

/// Whether the game's structure `id` stands in another dimension.
pub fn elsewhere(id: &str) -> bool {
    NOT_OVERWORLD_STRUCTURES.contains(&id)
        || CATALOG.lock().unwrap().as_ref().is_some_and(|c| c.elsewhere.contains(id))
}

/// Whether structure `id` lies under the ground: those of this list, and any other the game's data
/// says so of.
pub fn buried(id: &str) -> bool {
    BURIED.contains(&id) || CATALOG.lock().unwrap().as_ref().is_some_and(|c| c.buried.contains(id))
}
const BURIED: [&str; 7] = [
    "minecraft:ancient_city",
    "minecraft:buried_treasure",
    "minecraft:mineshaft",
    "minecraft:mineshaft_mesa",
    "minecraft:stronghold",
    "minecraft:trail_ruins",
    "minecraft:trial_chambers",
];

fn overworld_table(resources: &Path) -> Vec<crate::belt::Entry> {
    std::fs::read_to_string(resources.join("biome-parameters").join("overworld.json"))
        .ok()
        .and_then(|text| crate::belt::parse_table(&text).ok())
        .unwrap_or_default()
}

/// Without the title screen (a dedicated server): the Overworld biomes from the game's biome
/// table (`biome-parameters/overworld.json`), the same ones the belt is planned from.
pub fn set_from_table(resources: &Path) {
    if !overworld_table(resources).is_empty() {
        set(Vec::new(), resources);
    }
}

/// The game's Overworld structures and the biomes each can generate in, from its data folder.
pub fn read_structures(resources: &Path) -> BTreeMap<String, BTreeSet<String>> {
    read(resources, Vec::new()).structure_biomes
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    mod_api::serde_json::from_slice(&bytes).ok()
}

/// `(namespace, path)` of every `.json` under `data/<ns>/<kind>/`.
fn json_files(data: &Path, kind: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(namespaces) = std::fs::read_dir(data) else { return out };
    for ns in namespaces.flatten() {
        let ns_name = ns.file_name().to_string_lossy().into_owned();
        let root: PathBuf = ns.path().join(kind);
        walk(&root, &root, &mut |rel| out.push((ns_name.clone(), rel)));
    }
    out
}

fn walk(root: &Path, dir: &Path, found: &mut dyn FnMut(String)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(root, &p, found);
        } else if p.extension().is_some_and(|x| x == "json")
            && let Ok(rel) = p.with_extension("").strip_prefix(root)
        {
            found(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// A `biomes` field: an id, a `#tag`, or a list of ids and tags.
fn biome_list(data: &Path, value: &Value, depth: u32) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if depth > 8 {
        return out;
    }
    match value {
        Value::String(s) => match s.strip_prefix('#') {
            Some(tag) => {
                let (ns, path) = tag.split_once(':').unwrap_or(("minecraft", tag));
                let file = data.join(ns).join("tags/worldgen/biome").join(format!("{path}.json"));
                if let Some(json) = read_json(&file) {
                    out.extend(biome_list(data, &json["values"], depth + 1));
                }
            }
            None => {
                out.insert(if s.contains(':') { s.clone() } else { format!("minecraft:{s}") });
            }
        },
        Value::Array(items) => {
            for item in items {
                let item = item.get("id").unwrap_or(item);
                out.extend(biome_list(data, item, depth + 1));
            }
        }
        _ => {}
    }
    out
}

/// The biome groups the screen lists, in order.
pub const BIOME_GROUPS: [&str; 8] =
    ["Cold", "Temperate", "Warm", "Dry", "Mountains", "Ocean", "Cave", "Other"];

impl Catalog {
    /// A biome's group: as listed below, else as the game's data tells.
    pub fn biome_group(&self, id: &str) -> &'static str {
        named_biome_group(id).or_else(|| self.groups.get(id).copied()).unwrap_or("Other")
    }

    pub fn structure_group(&self, id: &str) -> &'static str {
        match named_structure_group(id) {
            Some(group) => group,
            None if self.buried.contains(id) => "Underground",
            None => "Surface",
        }
    }
}

fn named_biome_group(id: &str) -> Option<&'static str> {
    let path = id.rsplit(':').next().unwrap_or(id);
    Some(match path {
        "snowy_plains" | "ice_spikes" | "snowy_taiga" | "snowy_beach" | "frozen_river" | "taiga"
        | "old_growth_pine_taiga" | "old_growth_spruce_taiga" => "Cold",
        "plains" | "sunflower_plains" | "forest" | "flower_forest" | "birch_forest"
        | "old_growth_birch_forest" | "dark_forest" | "pale_garden" | "swamp" | "meadow"
        | "cherry_grove" | "dappled_forest" | "river" | "beach" | "stony_shore"
        | "mushroom_fields" => "Temperate",
        "jungle" | "sparse_jungle" | "bamboo_jungle" | "mangrove_swamp" | "savanna"
        | "savanna_plateau" | "windswept_savanna" => "Warm",
        "desert" | "badlands" | "eroded_badlands" | "wooded_badlands" => "Dry",
        "grove" | "snowy_slopes" | "frozen_peaks" | "jagged_peaks" | "stony_peaks"
        | "windswept_hills" | "windswept_gravelly_hills" | "windswept_forest" => "Mountains",
        p if p.contains("ocean") => "Ocean",
        "deep_dark" | "dripstone_caves" | "lush_caves" | "sulfur_caves" => "Cave",
        _ => return None,
    })
}

/// The structure groups the screen lists, in order.
pub const STRUCTURE_GROUPS: [&str; 6] =
    ["Villages", "Surface", "Abandoned camps", "Ruined portals", "Ocean", "Underground"];

fn named_structure_group(id: &str) -> Option<&'static str> {
    let path = id.rsplit(':').next().unwrap_or(id);
    Some(if path.starts_with("village_") {
        "Villages"
    } else if path.starts_with("abandoned_camp") {
        "Abandoned camps"
    } else if path.starts_with("ruined_portal") {
        "Ruined portals"
    } else if path.starts_with("ocean_ruin")
        || path.starts_with("shipwreck")
        || path == "monument"
        || path == "buried_treasure"
    {
        "Ocean"
    } else if matches!(
        path,
        "mineshaft" | "mineshaft_mesa" | "stronghold" | "ancient_city" | "trial_chambers" | "trail_ruins"
    ) {
        "Underground"
    } else {
        return None;
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::create::options::{RingOptions, Tri};

    /// The game's data folder, when `RINGWORLD_BIOME_PARAMETERS` points at its biome table.
    pub fn game_data() -> Option<PathBuf> {
        let table = std::env::var("RINGWORLD_BIOME_PARAMETERS").ok()?;
        Some(Path::new(&table).parent()?.parent()?.to_owned())
    }

    /// A game whose Overworld has things this mod has never heard of.
    fn new_game() -> PathBuf {
        let root = std::env::temp_dir().join(format!("ringworld-new-game-{}", std::process::id()));
        let put = |path: &str, text: &str| {
            let file = root.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        let entry = |biome: &str, t: [f32; 2], h: [f32; 2], depth: &str| {
            format!(
                r#"{{"biome":"minecraft:{biome}","parameters":{{"temperature":{t:?},"humidity":{h:?},
                "continentalness":[-1.0,1.0],"erosion":[-1.0,1.0],"weirdness":[-1.0,1.0],"offset":0.0,"depth":{depth}}}}}"#
            )
        };
        let table = [
            entry("plains", [-1.0, 0.0], [-1.0, 1.0], "0.0"),
            entry("glass_dunes", [0.0, 1.0], [-1.0, 1.0], "0.0"),
            entry("honey_caves", [-1.0, 1.0], [0.7, 1.0], "[0.2,0.9]"),
        ];
        put("biome-parameters/overworld.json", &format!(r#"{{"biomes":[{}]}}"#, table.join(",")));
        let biome = |rain: bool, t: f32| format!(r#"{{"has_precipitation":{rain},"temperature":{t}}}"#);
        put("data/minecraft/worldgen/biome/glass_dunes.json", &biome(false, 2.0));
        put("data/minecraft/worldgen/biome/honey_caves.json", &biome(true, 0.8));
        put("data/minecraft/tags/worldgen/biome/has_structure/kiln.json", r#"{"values":["minecraft:glass_dunes"]}"#);
        let structure = |biomes: &str, step: &str| format!(r#"{{"biomes":"{biomes}","step":"{step}"}}"#);
        let kiln = structure("#minecraft:has_structure/kiln", "surface_structures");
        put("data/minecraft/worldgen/structure/kiln.json", &kiln);
        put("data/minecraft/worldgen/structure/hive.json", &structure("minecraft:honey_caves", "underground_structures"));
        put("data/minecraft/worldgen/structure/spire.json", &structure("minecraft:new_nether", "surface_structures"));
        root
    }

    #[test]
    fn biomes_and_structures_it_never_heard_of_are_offered_and_placed() {
        let root = new_game();
        let c = read(&root, vec!["minecraft:new_nether".into()]);
        assert_eq!(c.biomes, ["minecraft:glass_dunes", "minecraft:honey_caves", "minecraft:plains"]);
        assert_eq!(c.structures, ["minecraft:hive", "minecraft:kiln"]);
        assert!(c.elsewhere.contains("minecraft:spire"));
        assert_eq!(c.biome_group("minecraft:glass_dunes"), "Dry");
        assert_eq!(c.biome_group("minecraft:honey_caves"), "Cave");
        assert_eq!(c.structure_group("minecraft:hive"), "Underground");
        assert_eq!(c.structure_group("minecraft:kiln"), "Surface");

        // On by default, each with its stretch of the ring; the cave under one of them.
        let opts = RingOptions::default();
        assert!(c.biomes.iter().all(|b| opts.biome(b) == Tri::Always));
        let belt = crate::belt::Belt::plan(&overworld_table(&root), &opts, 16384, 5);
        assert!(belt.segment_of("minecraft:glass_dunes").is_some());
        assert!(belt.segments.iter().any(|s| s.cave.as_deref() == Some("minecraft:honey_caves")));
        let plan = crate::planner::plan(&belt, &c.structure_biomes, &opts, [-120, 119], 5, None);
        assert!(plan.homeless.is_empty() && plan.planned.len() == 2, "{plan:?}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_games_data_says_what_the_lists_say() {
        let Some(resources) = game_data() else { return };
        let c = read(&resources, Vec::new());
        assert_eq!(c.biome_group("minecraft:ice_caves"), "Cave");
        assert!(c.biomes.iter().all(|b| c.biome_group(b) != "Other"));
        assert_eq!(c.buried.iter().map(String::as_str).collect::<Vec<_>>(), BURIED);
        assert_eq!(c.elsewhere.iter().map(String::as_str).collect::<Vec<_>>(), NOT_OVERWORLD_STRUCTURES);
    }
}

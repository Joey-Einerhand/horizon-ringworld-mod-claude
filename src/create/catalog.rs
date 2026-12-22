//! What the options screen offers: the game's Overworld biomes and structures, grouped, and which
//! biomes each structure can stand in. Read once on the title screen (the `ring-default-preset`
//! mixin hands over the biome registry and the game's data folder).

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
}

static CATALOG: Mutex<Option<Catalog>> = Mutex::new(None);

/// Biomes that are not the Overworld's.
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

/// Structures of the Nether and the End.
pub(crate) const NOT_OVERWORLD_STRUCTURES: [&str; 5] = [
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
    let mut biomes: Vec<String> = biome_names
        .into_iter()
        .filter(|n| !NOT_OVERWORLD_BIOMES.contains(&n.as_str()))
        .collect();
    biomes.sort_by_key(|n| super::options::pretty(n));
    let structure_biomes = read_structures(resources);
    let mut structures: Vec<String> = structure_biomes.keys().cloned().collect();
    structures.sort_by_key(|n| super::options::pretty(n));
    *guard = Some(Catalog { biomes, structures, structure_biomes });
}

/// Without the title screen (a dedicated server): the Overworld biomes from the game's biome
/// table (`biome-parameters/overworld.json`), the same ones the belt is planned from.
pub fn set_from_table(resources: &Path) {
    let path = resources.join("biome-parameters").join("overworld.json");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let Ok(table) = crate::belt::parse_table(&text) else { return };
    let names: BTreeSet<String> = table.into_iter().map(|e| e.biome).collect();
    set(names.into_iter().collect(), resources);
}

/// The game's Overworld structures and the biomes each can generate in, from its data folder.
pub fn read_structures(resources: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let data = resources.join("data");
    let mut out = BTreeMap::new();
    for (ns, path) in json_files(&data, "worldgen/structure") {
        let id = format!("{ns}:{path}");
        if NOT_OVERWORLD_STRUCTURES.contains(&id.as_str()) {
            continue;
        }
        let file = data.join(&ns).join("worldgen/structure").join(format!("{path}.json"));
        let set = read_json(&file)
            .map(|json| biome_list(&data, &json["biomes"], 0))
            .unwrap_or_default();
        out.insert(id, set);
    }
    out
}

fn read_json(path: &Path) -> Option<mod_api::serde_json::Value> {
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
fn biome_list(data: &Path, value: &mod_api::serde_json::Value, depth: u32) -> BTreeSet<String> {
    use mod_api::serde_json::Value;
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

pub fn biome_group(id: &str) -> &'static str {
    let path = id.rsplit(':').next().unwrap_or(id);
    match path {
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
        _ => "Other",
    }
}

/// The structure groups the screen lists, in order.
pub const STRUCTURE_GROUPS: [&str; 6] =
    ["Villages", "Surface", "Abandoned camps", "Ruined portals", "Ocean", "Underground"];

pub fn structure_group(id: &str) -> &'static str {
    let path = id.rsplit(':').next().unwrap_or(id);
    if path.starts_with("village_") {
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
        "Surface"
    }
}

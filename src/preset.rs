//! The Ringworld world type: which new worlds become rings, and the options chosen for them.
//!
//! A world made from the `ringworld:ringworld` world preset (Create New World lists it first and
//! starts on it) is a ring; any other type is vanilla. Horizon records the preset in the world's
//! `world_gen_settings` and the `ring-final-density` mixin passes it here before the generator is
//! built. A dedicated server records no data-pack preset, so there `level-type=ringworld:ringworld` in
//! `server.properties` makes the new world a ring.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The world preset's id.
pub const ID: &str = "ringworld:ringworld";
/// The Overworld stem's key the options screen keeps the chosen options under (properties text).
pub const OPTIONS_KEY: &str = "ringworld:options";

struct Choice {
    world: PathBuf,
    preset: Option<String>,
    options: Option<String>,
}

static CHOICE: Mutex<Option<Choice>> = Mutex::new(None);

/// Called by the `ring-final-density` mixin each time a world's worldgen data is put together.
pub fn set_choice(world: &Path, preset: Option<String>, options: Option<String>) {
    *CHOICE.lock().unwrap() = Some(Choice {
        world: world.to_owned(),
        preset,
        options,
    });
}

/// Whether the new world in `world` (or, with `None`, the world last put together) was made as a
/// ring, and the options text chosen for it.
pub fn new_world(world: Option<&Path>) -> Option<Option<String>> {
    let choice = CHOICE.lock().unwrap();
    let choice = choice.as_ref().filter(|c| world.is_none_or(|w| same(w, &c.world)));
    match choice.and_then(|c| c.preset.as_deref()) {
        Some(preset) => (preset == ID).then(|| choice.and_then(|c| c.options.clone())),
        // No data-pack preset recorded: a vanilla type, or a dedicated server's level-type.
        None => server_level_type().is_some_and(|t| t == ID).then_some(None),
    }
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// `level-type` from the `server.properties` in the working directory (a dedicated server's).
fn server_level_type() -> Option<String> {
    let text = std::fs::read_to_string("server.properties").ok()?;
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "level-type").then(|| value.trim().replace(r"\:", ":"))
    })
}

/// The new world's options: the options screen's, or (a dedicated server, which has no screen) the
/// sizes in `config/ringworld.properties`.
pub fn options_for(
    config: &crate::ring::config::Config,
    options: Option<&str>,
) -> crate::create::options::RingOptions {
    use crate::create::options::{RingOptions, Size};
    match options {
        Some(text) => RingOptions::decode(text),
        None => RingOptions {
            size: Size::Custom,
            circumference: config.circumference,
            width: config.width,
            wall_height: config.wall_height,
            ..RingOptions::default()
        },
    }
}

/// Where a ring world keeps the options it was made with, its sizes among them.
pub const OPTIONS_FILE: &str = "options.properties";
/// Where worlds made before `OPTIONS_FILE` kept their sizes.
pub const LEGACY_FILE: &str = "settings.properties";

/// The ring a world's saved files describe, with `seed` its world seed: from its `OPTIONS_FILE`
/// text, else its `LEGACY_FILE` text. `None`: neither, so not a ring.
pub fn saved_ring(
    options: Option<&str>,
    legacy: Option<&str>,
    seed: i64,
) -> Option<Result<crate::ring::Ring, crate::ring::RingError>> {
    use crate::ring::{Ring, RingError};
    if let Some(text) = options {
        let o = crate::create::options::RingOptions::decode(text);
        return Some(Ring::new(o.circumference, o.width, o.wall_height, seed));
    }
    let map = crate::ring::properties::parse(legacy?);
    let int = |key: &str| {
        map.get(key)
            .and_then(|v| v.parse::<i32>().ok())
            .ok_or_else(|| RingError::new(format!("{LEGACY_FILE}: no {key}")))
    };
    Some((|| Ring::new(int("circumference")?, int("width")?, int("wallHeight")?, seed))())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_rings() {
        let o = crate::create::options::RingOptions::default().encode();
        let r = saved_ring(Some(&o), None, 5).unwrap().unwrap();
        assert_eq!((r.circumference, r.width, r.wall_height, r.seed), (16384, 256, 213, 5));
        let legacy = "format=2
width=192
circumference=8192
seed=1
wallHeight=160
";
        let r = saved_ring(None, Some(legacy), 5).unwrap().unwrap();
        assert_eq!((r.circumference, r.width, r.wall_height), (8192, 192, 160));
        assert!(saved_ring(None, Some("width=192
"), 5).unwrap().is_err());
        assert!(saved_ring(None, None, 5).is_none());
    }
}

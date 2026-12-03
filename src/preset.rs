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
    config: &crate::ring::config::RingWorldConfig,
    options: Option<&str>,
) -> crate::create::options::RingOptions {
    use crate::create::options::{RingOptions, Size};
    match options {
        Some(text) => RingOptions::decode(text),
        None => RingOptions {
            size: Size::Custom,
            circumference: config.circumference_blocks,
            width: config.width_blocks,
            wall_height: config.wall_height_blocks,
            ..RingOptions::default()
        },
    }
}

/// Where a ring world keeps the options it was made with (beside `settings.properties`).
pub const OPTIONS_FILE: &str = "options.properties";

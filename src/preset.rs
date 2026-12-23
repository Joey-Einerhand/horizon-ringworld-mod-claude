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
/// Where rings made before 2026-12-03 kept their sizes. They are no longer supported ([`refusal`]).
const OLD_FILE: &str = "settings.properties";

/// The ring a world's `OPTIONS_FILE` text describes, with `seed` its world seed.
pub fn saved_ring(options: &str, seed: i64) -> Result<crate::ring::Ring, crate::ring::RingError> {
    let o = crate::create::options::RingOptions::decode(options);
    crate::ring::Ring::new(o.circumference, o.width, o.wall_height, seed)
}

/// Why the world in `world_root` must not open: it is a ring in the format from before
/// 2026-12-03, and would open (and be saved) as a vanilla world. Asked by the `ring-refuse-old`
/// mixins before the game writes anything to the world.
pub fn refusal(world_root: &Path) -> Option<String> {
    let dir = world_root.join("horizon-mod-data").join(crate::MOD_ID);
    (dir.join(OLD_FILE).is_file() && !dir.join(OPTIONS_FILE).is_file()).then(|| {
        let world = world_root.file_name().unwrap_or_default().to_string_lossy();
        format!(
            "Failed to load world \"{world}\": it was made with an early version of Ringworld (before 3 \
             December 2026) that is no longer supported. Nothing in the world was changed."
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_rings() {
        let o = crate::create::options::RingOptions::default().encode();
        let r = saved_ring(&o, 5).unwrap();
        assert_eq!((r.circumference, r.width, r.wall_height, r.seed), (16384, 256, 213, 5));
    }

    #[test]
    fn only_rings_in_the_old_format_are_refused() {
        let world = std::env::temp_dir().join(format!("ringworld-old-{}", std::process::id()));
        let dir = world.join("horizon-mod-data").join(crate::MOD_ID);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(refusal(&world), None, "a vanilla world");
        std::fs::write(dir.join(OLD_FILE), "circumference=8192").unwrap();
        assert!(refusal(&world).unwrap().contains("no longer supported"));
        std::fs::write(dir.join(OPTIONS_FILE), "").unwrap();
        assert_eq!(refusal(&world), None, "a ring in today's format");
        std::fs::remove_dir_all(&world).unwrap();
    }
}

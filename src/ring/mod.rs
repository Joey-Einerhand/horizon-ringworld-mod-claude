//! The ring's pure model: geometry, settings, rim styles, sky, layout validation and the terrain-noise
//! mapping. Nothing here touches the game, so all of it is unit tested with `cargo test`.
//!
//! Most files are ported from RingWorld by Delaser and stay under MPL-2.0 (see each file's header and
//! `NOTICE`); this file is the mod's own (AGPL-3.0).

pub mod config;
pub mod geometry;
pub mod monument;
pub mod noise_mapping;
pub mod persist;
pub mod report;
pub mod rim;
pub mod settings;
pub mod sky;
pub mod wall_pattern;
pub mod wall_style;

pub use geometry::{DAabb, DVec3, RingGeometry};

/// A refused ring layout, setting or saved value, with the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RingError(String);

impl RingError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for RingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RingError {}

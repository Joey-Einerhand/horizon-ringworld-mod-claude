//! The ring itself, apart from the game: its measures (`layout`), where its terrain noise reads
//! (`noise_map`), its walls (`wall`), the plating under the land (`hull`), the config file (`config`),
//! the properties text its files are written in (`properties`), which lap of it each player sees
//! (`view`), what is built outside it (`builds`) and far terrain on any lap (`laps`). Nothing here touches the game, so all of it is unit tested.

pub mod builds;
pub mod config;
pub mod hull;
pub mod laps;
pub mod layout;
pub mod noise_map;
pub mod properties;
pub mod view;
pub mod wall;

pub use layout::Ring;

/// A refused ring layout or saved value, with the reason.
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

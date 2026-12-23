//! `config/ringworld.properties`: the sizes a new ring gets where nobody picks them on the options
//! screen (a dedicated server's `level-type=ringworld:ringworld`), and server-wide switches.

use super::{RingError, layout, properties};

pub const FILE_NAME: &str = "ringworld.properties";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub circumference: i32,
    pub width: i32,
    pub wall_height: i32,
    /// Whether an Atlas record is used up when merged into someone's Atlas.
    pub atlas_records_single_use: bool,
    /// Whether a player's atlas marks where they last died.
    pub death_markers: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            circumference: layout::DEFAULT_CIRCUMFERENCE,
            width: layout::DEFAULT_WIDTH,
            wall_height: layout::DEFAULT_WALL_HEIGHT,
            atlas_records_single_use: false,
            death_markers: true,
        }
    }
}

impl Config {
    /// The file's settings; a missing key keeps its default, other keys are ignored.
    pub fn parse(text: &str) -> Result<Self, RingError> {
        let map = properties::parse(text);
        let d = Self::default();
        let int = |key: &str, fallback: i32| match map.get(key) {
            None => Ok(fallback),
            Some(v) => v
                .parse::<i32>()
                .map_err(|_| RingError::new(format!("{key}: not a whole number: {v}"))),
        };
        let switch = |key: &str, fallback: bool| {
            map.get(key).map_or(fallback, |v| v.eq_ignore_ascii_case("true"))
        };
        let config = Self {
            circumference: int("circumferenceBlocks", d.circumference)?,
            width: int("widthBlocks", d.width)?,
            wall_height: int("wallHeightBlocks", d.wall_height)?,
            atlas_records_single_use: switch("atlasRecordsSingleUse", d.atlas_records_single_use),
            death_markers: switch("deathMarkers", d.death_markers),
        };
        layout::check(config.circumference, config.width, config.wall_height)?;
        Ok(config)
    }

    pub fn to_properties(&self) -> String {
        format!(
            "# The ring a new world gets when no options screen chose one (a dedicated server).\n\
             # Read when a world is made; existing worlds keep theirs.\n\
             circumferenceBlocks={}\nwidthBlocks={}\nwallHeightBlocks={}\n\n\
             # Whether an Atlas record is used up when someone merges it into their Atlas.\n\
             atlasRecordsSingleUse={}\n\n\
             # Whether a player's Atlas marks where they last died on the ring.\n\
             deathMarkers={}\n",
            self.circumference,
            self.width,
            self.wall_height,
            self.atlas_records_single_use,
            self.death_markers
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_checks() {
        let c = Config { circumference: 8192, width: 192, wall_height: 200, atlas_records_single_use: true, death_markers: false };
        assert_eq!(Config::parse(&c.to_properties()), Ok(c));
        assert_eq!(Config::parse("wallPreset=OLD\n"), Ok(Config::default()));
        assert!(Config::parse("widthBlocks=abc").is_err());
        assert!(Config::parse("widthBlocks=100").is_err());
    }
}

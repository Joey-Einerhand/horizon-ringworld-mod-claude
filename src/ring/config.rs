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
}

impl Default for Config {
    fn default() -> Self {
        Self {
            circumference: layout::DEFAULT_CIRCUMFERENCE,
            width: layout::DEFAULT_WIDTH,
            wall_height: layout::DEFAULT_WALL_HEIGHT,
            atlas_records_single_use: false,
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
        let config = Self {
            circumference: int("circumferenceBlocks", d.circumference)?,
            width: int("widthBlocks", d.width)?,
            wall_height: int("wallHeightBlocks", d.wall_height)?,
            atlas_records_single_use: map
                .get("atlasRecordsSingleUse")
                .map_or(d.atlas_records_single_use, |v| v.eq_ignore_ascii_case("true")),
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
             atlasRecordsSingleUse={}\n",
            self.circumference, self.width, self.wall_height, self.atlas_records_single_use
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_checks() {
        let c = Config { circumference: 8192, width: 192, wall_height: 200, atlas_records_single_use: true };
        assert_eq!(Config::parse(&c.to_properties()), Ok(c));
        assert_eq!(Config::parse("wallPreset=OLD\n"), Ok(Config::default()));
        assert!(Config::parse("widthBlocks=abc").is_err());
        assert!(Config::parse("widthBlocks=100").is_err());
    }
}

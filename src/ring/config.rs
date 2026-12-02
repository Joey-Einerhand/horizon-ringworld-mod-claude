// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingWorldConfig.java.

//! `config/ringworld.properties`: the bootstrap settings a new world is created with. A world that
//! already has saved settings keeps those for good.
//!
//! The file is a Java `.properties` file with RingWorld's keys, so a RingWorld config carries over.
//! Reading and writing the file is the caller's; this module turns its text into settings and back.

use super::{
    RingError, RingGeometry, monument, report,
    settings::{self, RingAtlasFidelity, RingWorldGenerationSettings, RingWorldLayout},
    sky::{Backdrop, LightSource, RingSkyProfile},
    wall_style::{Palette, Pattern, Preset, RingWallStyle},
};
use std::collections::BTreeMap;

pub const FILE_NAME: &str = "ringworld.properties";

/// The bootstrap settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingWorldConfig {
    pub width_blocks: i32,
    pub circumference_blocks: i32,
    pub wall_height_blocks: i32,
    pub wall_style: RingWallStyle,
    pub sky_profile: RingSkyProfile,
    pub generation: RingWorldGenerationSettings,
    pub test_mode: bool,
    pub test_view_distance_chunks: i32,
    pub pregenerate_terrain_atlas: bool,
    pub request_ocean_monument: bool,
    /// Atlas Records are used up when another player merges them.
    pub atlas_records_single_use: bool,
    /// Horizon-Ringworld only (`enabledForNewWorlds`): make every new world a ring. RingWorld asks on its
    /// Create World screen instead; until that screen exists here, this key is the opt-in. Off by default,
    /// so installing the mod never turns a world into a ring by surprise. Existing worlds are never changed.
    pub enabled_for_new_worlds: bool,
}

impl Default for RingWorldConfig {
    fn default() -> Self {
        Self {
            width_blocks: settings::DEFAULT_WIDTH,
            circumference_blocks: settings::DEFAULT_CIRCUMFERENCE,
            wall_height_blocks: settings::DEFAULT_WALL_HEIGHT,
            wall_style: RingWallStyle::DEFAULT,
            sky_profile: RingSkyProfile::DEFAULT,
            generation: RingWorldGenerationSettings::DEFAULT,
            test_mode: false,
            test_view_distance_chunks: 28,
            pregenerate_terrain_atlas: true,
            request_ocean_monument: false,
            atlas_records_single_use: false,
            enabled_for_new_worlds: false,
        }
    }
}

impl RingWorldConfig {
    /// The settings in a properties file's text; a missing key takes its default.
    pub fn parse(text: &str) -> Result<Self, RingError> {
        let p = parse_properties(text);
        let int = |key: &str, fallback: i32| -> Result<i32, RingError> {
            match p.get(key) {
                None => Ok(fallback),
                Some(v) => v
                    .trim()
                    .parse()
                    .map_err(|_| RingError::new(format!("{key} must be an integer"))),
            }
        };
        // Java's Boolean.parseBoolean: "true" in any case, anything else false.
        let boolean = |key: &str, fallback: bool| {
            p.get(key)
                .map_or(fallback, |v| v.eq_ignore_ascii_case("true"))
        };

        let width = int("widthBlocks", settings::DEFAULT_WIDTH)?;
        let circumference = int("circumferenceBlocks", settings::DEFAULT_CIRCUMFERENCE)?;
        let wall_height = int("wallHeightBlocks", settings::DEFAULT_WALL_HEIGHT)?;

        let wall_style = if p.contains_key("wallThicknessBlocks") {
            let d = RingWallStyle::DEFAULT;
            RingWallStyle::new(
                int("wallThicknessBlocks", d.thickness_blocks())?,
                Palette::from_id(int("wallPalette", d.palette().id())?)?,
                Pattern::from_id(int("wallPattern", d.pattern().id())?)?,
                int("wallDecayPercent", d.decay_percent())?,
                int("wallStyleFormat", RingWallStyle::FORMAT_VERSION)?,
            )?
        } else if let Some(name) = p.get("wallPreset") {
            Preset::from_name(name.trim())
                .ok_or_else(|| RingError::new("wallPreset must name a supported rim preset"))?
                .style()
        } else {
            RingWallStyle::DEFAULT
        };

        let sky_profile = if p.contains_key("skyBackdrop") || p.contains_key("sunStyle") {
            let upper = |key: &str, fallback: &str| {
                p.get(key)
                    .map_or(fallback, |v| v.as_str())
                    .trim()
                    .to_ascii_uppercase()
            };
            let refused = || {
                RingError::new(
                    "skyBackdrop must be ATMOSPHERE, NIGHT, or VOID and sunStyle must be SMALL, LARGE, or NONE",
                )
            };
            RingSkyProfile {
                backdrop: Backdrop::from_name(&upper("skyBackdrop", "ATMOSPHERE"))
                    .ok_or_else(refused)?,
                light_source: LightSource::from_name(&upper("sunStyle", "SMALL"))
                    .ok_or_else(refused)?,
            }
        } else {
            RingSkyProfile::from_legacy_preset(
                p.get("skyPreset")
                    .map_or("MINECRAFT_ATMOSPHERE", |v| v.as_str()),
            )?
        };

        let refused_generation = || {
            RingError::new("atlasFidelity or worldLayout names an unsupported generation preset")
        };
        let upper = |key: &str, fallback: &str| {
            p.get(key)
                .map_or(fallback, |v| v.as_str())
                .trim()
                .to_ascii_uppercase()
        };
        let generation = RingWorldGenerationSettings {
            atlas_fidelity: RingAtlasFidelity::from_name(&upper("atlasFidelity", "BALANCED"))
                .ok_or_else(refused_generation)?,
            layout: RingWorldLayout::from_name(&upper("worldLayout", "VANILLA"))
                .ok_or_else(refused_generation)?,
            continuous_river: boolean("continuousRingRiver", false),
            more_structures: boolean("moreStructures", false),
        };

        let test_view_distance = int("testViewDistanceChunks", 28)?;
        // A saved world ignores this layout, so only the structural rules apply here; a new world is
        // checked against the stricter `validate_new_world` when it is created.
        RingGeometry::new(width, circumference)?;
        if wall_height < 32 {
            return Err(RingError::new("wallHeightBlocks must be at least 32"));
        }
        if !(2..=32).contains(&test_view_distance) {
            return Err(RingError::new(
                "testViewDistanceChunks must be between 2 and 32",
            ));
        }
        Ok(Self {
            width_blocks: width,
            circumference_blocks: circumference,
            wall_height_blocks: wall_height,
            wall_style,
            sky_profile,
            generation,
            test_mode: boolean("testMode", false),
            test_view_distance_chunks: test_view_distance,
            pregenerate_terrain_atlas: boolean("pregenerateTerrainAtlas", true),
            request_ocean_monument: boolean("requestOceanMonument", false),
            atlas_records_single_use: boolean("atlasRecordsSingleUse", false),
            enabled_for_new_worlds: boolean("enabledForNewWorlds", false),
        })
    }

    /// The file's text for these settings, every key written.
    pub fn to_properties(&self, comment: &str) -> String {
        let s = self.wall_style;
        let g = self.generation;
        let entries: [(&str, String); 21] = [
            (
                "enabledForNewWorlds",
                self.enabled_for_new_worlds.to_string(),
            ),
            ("widthBlocks", self.width_blocks.to_string()),
            ("circumferenceBlocks", self.circumference_blocks.to_string()),
            ("wallHeightBlocks", self.wall_height_blocks.to_string()),
            ("wallPreset", Preset::matching(&s).name().to_owned()),
            ("wallThicknessBlocks", s.thickness_blocks().to_string()),
            ("wallPalette", s.palette().id().to_string()),
            ("wallPattern", s.pattern().id().to_string()),
            ("wallDecayPercent", s.decay_percent().to_string()),
            ("wallStyleFormat", s.format_version().to_string()),
            ("skyBackdrop", self.sky_profile.backdrop.name().to_owned()),
            ("sunStyle", self.sky_profile.light_source.name().to_owned()),
            ("atlasFidelity", g.atlas_fidelity.name().to_owned()),
            ("worldLayout", g.layout.name().to_owned()),
            ("continuousRingRiver", g.continuous_river.to_string()),
            ("moreStructures", g.more_structures.to_string()),
            ("testMode", self.test_mode.to_string()),
            (
                "testViewDistanceChunks",
                self.test_view_distance_chunks.to_string(),
            ),
            (
                "pregenerateTerrainAtlas",
                self.pregenerate_terrain_atlas.to_string(),
            ),
            (
                "requestOceanMonument",
                self.request_ocean_monument.to_string(),
            ),
            (
                "atlasRecordsSingleUse",
                self.atlas_records_single_use.to_string(),
            ),
        ];
        let mut out = format!("#{comment}\n");
        for (key, value) in &entries {
            out.push_str(key);
            out.push('=');
            out.push_str(value);
            out.push('\n');
        }
        out
    }

    /// Whether this layout may create a new world, with its validation report.
    pub fn validate_new_world(&self) -> Result<report::DimensionReport, RingError> {
        report::validate_new_world_layout(
            self.width_blocks,
            self.circumference_blocks,
            self.wall_height_blocks,
            self.wall_style.thickness_blocks(),
        )
    }

    /// The monument request a new world actually gets: only where the band leaves room for one.
    pub fn effective_ocean_monument_request(&self) -> Result<bool, RingError> {
        let geometry = RingGeometry::new(self.width_blocks, self.circumference_blocks)?;
        Ok(self.request_ocean_monument && monument::has_candidate_space(&geometry))
    }
}

/// A Java `.properties` file's keys and values: `key=value`, `key:value` or `key value`, `#` and `!`
/// comment lines, a trailing `\` continuing a line, and the `\t \n \r \f \\ \uXXXX` escapes.
pub fn parse_properties(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut logical = String::new();
    for raw in text.lines() {
        let line = raw.trim_start();
        if logical.is_empty() && (line.is_empty() || line.starts_with('#') || line.starts_with('!'))
        {
            continue;
        }
        let trailing = line.chars().rev().take_while(|c| *c == '\\').count();
        if trailing % 2 == 1 {
            logical.push_str(&line[..line.len() - 1]);
            continue;
        }
        logical.push_str(line);
        let (key, value) = split_entry(&logical);
        map.insert(unescape(&key), unescape(&value));
        logical.clear();
    }
    if !logical.is_empty() {
        let (key, value) = split_entry(&logical);
        map.insert(unescape(&key), unescape(&value));
    }
    map
}

fn split_entry(line: &str) -> (String, String) {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut key = String::new();
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            key.push(c);
            key.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '=' || c == ':' || c.is_whitespace() {
            break;
        }
        key.push(c);
        i += 1;
    }
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    if i < chars.len() && (chars[i] == '=' || chars[i] == ':') {
        i += 1;
    }
    while i < chars.len() && chars[i].is_whitespace() {
        i += 1;
    }
    (key, chars[i..].iter().collect())
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('f') => out.push('\u{c}'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_file_gives_ringworlds_defaults() {
        let c = RingWorldConfig::parse("").unwrap();
        assert_eq!(c, RingWorldConfig::default());
        assert_eq!(c.wall_style, RingWallStyle::DEFAULT);
        assert!(c.validate_new_world().is_ok());
    }

    #[test]
    fn written_settings_read_back_the_same() {
        let c = RingWorldConfig {
            width_blocks: 512,
            circumference_blocks: 32_768,
            wall_style: Preset::NetherFortress.style(),
            sky_profile: RingSkyProfile {
                backdrop: Backdrop::Void,
                light_source: LightSource::None,
            },
            generation: RingWorldGenerationSettings {
                continuous_river: true,
                ..RingWorldGenerationSettings::DEFAULT
            },
            request_ocean_monument: true,
            ..RingWorldConfig::default()
        };
        let text = c.to_properties("RingWorld bootstrap settings.");
        assert!(text.contains("wallPreset=NETHER_FORTRESS\n"), "{text}");
        assert_eq!(RingWorldConfig::parse(&text).unwrap(), c);
    }

    #[test]
    fn a_ringworld_file_with_a_preset_and_legacy_sky_reads() {
        let text = "#RingWorld\n# a comment\nwidthBlocks = 256\ncircumferenceBlocks:16384\n\
                    wallPreset=OVERGROWN_RUIN\nskyPreset=distant_star\nmoreStructures=TRUE\n";
        let c = RingWorldConfig::parse(text).unwrap();
        assert_eq!(c.wall_style, Preset::OvergrownRuin.style());
        assert_eq!(
            c.sky_profile,
            RingSkyProfile {
                backdrop: Backdrop::Night,
                light_source: LightSource::Large
            }
        );
        assert!(c.generation.more_structures);
    }

    #[test]
    fn bad_values_are_refused_with_the_key() {
        let err = RingWorldConfig::parse("widthBlocks=wide").unwrap_err();
        assert_eq!(err.message(), "widthBlocks must be an integer");
        assert!(RingWorldConfig::parse("wallHeightBlocks=16").is_err());
        assert!(RingWorldConfig::parse("testViewDistanceChunks=40").is_err());
        assert!(RingWorldConfig::parse("skyBackdrop=PURPLE").is_err());
        assert!(RingWorldConfig::parse("wallPreset=CASTLE").is_err());
        assert!(RingWorldConfig::parse("wallThicknessBlocks=5\nwallPalette=42").is_err());
    }

    #[test]
    fn the_monument_request_needs_room() {
        let mut c = RingWorldConfig {
            request_ocean_monument: true,
            ..RingWorldConfig::default()
        };
        assert!(c.effective_ocean_monument_request().unwrap());
        c.width_blocks = 128;
        c.circumference_blocks = 2_048;
        assert!(!c.effective_ocean_monument_request().unwrap());
    }

    #[test]
    fn properties_syntax_matches_java() {
        let p = parse_properties(
            "a=1\nb : two words\nc three\n! bang\nd=multi\\\n   line\ne=\\u0041\\tB\n",
        );
        assert_eq!(p["a"], "1");
        assert_eq!(p["b"], "two words");
        assert_eq!(p["c"], "three");
        assert_eq!(p["d"], "multiline");
        assert_eq!(p["e"], "A\tB");
        assert!(!p.contains_key("!"));
    }
}

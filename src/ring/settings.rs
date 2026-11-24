// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingWorldSettings.java, RingWorldGenerationSettings.java,
// RingWorldLayout.java and RingAtlasFidelity.java.

//! A world's immutable ring settings, saved with it once it is created (format 5), and the optional
//! generation choices.

use super::{RingError, RingGeometry, noise_mapping, wall_style::RingWallStyle};

pub const FORMAT_VERSION: i32 = 5;
pub const DEFAULT_WIDTH: i32 = 256;
pub const DEFAULT_CIRCUMFERENCE: i32 = 16_384;
/// 213 blocks from the minimum build height: a top at Y = 149, well above vanilla hills. RingWorld's
/// default is 160 (Y = 96); Horizon-Ringworld's rims are monumental. 376 is the most a vanilla Overworld allows
/// (the clouds sit 8 above the wall, below Y = 320).
pub const DEFAULT_WALL_HEIGHT: i32 = 213;
/// The structural minimum; saved worlds may use it.
pub const MIN_WIDTH: i32 = 128;
/// New worlds below this circumference are not offered.
pub const MIN_NEW_WORLD_CIRCUMFERENCE: i32 = 2_048;
/// The structural minimum kept for saved legacy layouts.
pub const MIN_CIRCUMFERENCE: i32 = 1_024;

/// The ring's macro terrain layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RingWorldLayout {
    Vanilla,
    Archipelago,
}

impl RingWorldLayout {
    pub const ALL: [Self; 2] = [Self::Vanilla, Self::Archipelago];
    pub fn id(self) -> i32 {
        match self {
            Self::Vanilla => 0,
            Self::Archipelago => 1,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Archipelago => "Archipelago",
        }
    }
    /// RingWorld's Java enum name, as the config file writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Vanilla => "VANILLA",
            Self::Archipelago => "ARCHIPELAGO",
        }
    }
    pub fn from_id(id: i32) -> Result<Self, RingError> {
        Self::ALL
            .into_iter()
            .find(|v| v.id() == id)
            .ok_or_else(|| RingError::new(format!("unknown RingWorld layout {id}")))
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }
    pub fn next(self) -> Self {
        Self::ALL[(self.id() as usize + 1) % Self::ALL.len()]
    }
}

/// Saved atlas fidelity ids. Horizon-Ringworld samples the atlas at one block per cell; the
/// other values only decode old settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RingAtlasFidelity {
    Performance,
    Balanced,
    High,
    VeryHigh,
    Full,
}

impl RingAtlasFidelity {
    pub const ALL: [Self; 5] = [
        Self::Performance,
        Self::Balanced,
        Self::High,
        Self::VeryHigh,
        Self::Full,
    ];
    pub fn id(self) -> i32 {
        Self::ALL.iter().position(|v| *v == self).unwrap() as i32
    }
    pub fn from_id(id: i32) -> Result<Self, RingError> {
        usize::try_from(id)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
            .ok_or_else(|| RingError::new(format!("unknown RingWorld Atlas fidelity {id}")))
    }
    pub fn name(self) -> &'static str {
        ["PERFORMANCE", "BALANCED", "HIGH", "VERY_HIGH", "FULL"][self.id() as usize]
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }
    pub fn label(self) -> &'static str {
        ["Performance", "Balanced", "High", "Very high", "Full"][self.id() as usize]
    }
    /// (sample step, max texture columns, max texture rows, mesh step) in blocks.
    pub fn parameters(self) -> (i32, i32, i32, i32) {
        match self {
            Self::Performance => (16, 2_048, 512, 16),
            Self::Balanced => (8, 4_096, 1_024, 8),
            Self::High => (4, 8_192, 1_024, 4),
            Self::VeryHigh => (2, 16_384, 1_024, 4),
            Self::Full => (1, 32_768, 2_048, 1),
        }
    }
    pub fn for_sample_step(step: i32) -> Result<Self, RingError> {
        Self::ALL
            .into_iter()
            .find(|v| v.parameters().0 == step)
            .ok_or_else(|| {
                RingError::new(format!("unsupported RingWorld Atlas sample step {step}"))
            })
    }
}

/// The optional generation choices picked before the first load.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RingWorldGenerationSettings {
    pub atlas_fidelity: RingAtlasFidelity,
    pub layout: RingWorldLayout,
    pub continuous_river: bool,
    pub more_structures: bool,
}

impl RingWorldGenerationSettings {
    pub const FORMAT_VERSION: i32 = 1;
    pub const DEFAULT: Self = Self {
        atlas_fidelity: RingAtlasFidelity::Balanced,
        layout: RingWorldLayout::Vanilla,
        continuous_river: false,
        more_structures: false,
    };
}

/// A world's ring settings, immutable once saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RingWorldSettings {
    width_blocks: i32,
    circumference_blocks: i32,
    generator_seed: i64,
    wall_height_blocks: i32,
    surface_reference_y: i32,
    terrain_noise_mapping: i32,
    wall_style: RingWallStyle,
    generation: RingWorldGenerationSettings,
    format_version: i32,
}

impl RingWorldSettings {
    /// The settings a saved value of any format decodes to, with its fields checked against what that
    /// format allows. A field missing from an old save takes the default its format had.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        width_blocks: i32,
        circumference_blocks: i32,
        generator_seed: i64,
        wall_height_blocks: i32,
        surface_reference_y: i32,
        terrain_noise_mapping: i32,
        wall_style: RingWallStyle,
        generation: RingWorldGenerationSettings,
        format_version: i32,
    ) -> Result<Self, RingError> {
        RingGeometry::new(width_blocks, circumference_blocks)?;
        if wall_height_blocks < 32 {
            return Err(RingError::new("wall height must be at least 32 blocks"));
        }
        if surface_reference_y != RingGeometry::SURFACE_Y as i32 {
            return Err(RingError::new(format!(
                "RingWorld settings require surfaceReferenceY={}",
                RingGeometry::SURFACE_Y as i32
            )));
        }
        if !(1..=FORMAT_VERSION).contains(&format_version) {
            return Err(RingError::new(format!(
                "unsupported RingWorld settings format {format_version}"
            )));
        }
        let mapping = noise_mapping::require_supported(terrain_noise_mapping)?;
        if format_version < 3 && mapping != noise_mapping::LEGACY_AXIAL {
            return Err(RingError::new(
                "RingWorld settings before format 3 require legacy terrain-noise mapping",
            ));
        }
        if format_version < 4 && wall_style != RingWallStyle::LEGACY {
            return Err(RingError::new(
                "RingWorld settings before format 4 require the legacy wall style",
            ));
        }
        if format_version < 5 && generation != RingWorldGenerationSettings::DEFAULT {
            return Err(RingError::new(
                "RingWorld settings before format 5 require default generation settings",
            ));
        }
        Ok(Self {
            width_blocks,
            circumference_blocks,
            generator_seed,
            wall_height_blocks,
            surface_reference_y,
            terrain_noise_mapping: mapping,
            wall_style,
            generation,
            format_version,
        })
    }

    /// The settings a new world is created with.
    pub fn for_new_world(
        width_blocks: i32,
        circumference_blocks: i32,
        generator_seed: i64,
        wall_height_blocks: i32,
        wall_style: RingWallStyle,
        generation: RingWorldGenerationSettings,
    ) -> Result<Self, RingError> {
        Self::new(
            width_blocks,
            circumference_blocks,
            generator_seed,
            wall_height_blocks,
            RingGeometry::SURFACE_Y as i32,
            noise_mapping::CURRENT,
            wall_style,
            generation,
            FORMAT_VERSION,
        )
    }

    /// An older save's settings at the current format: every value kept as it was, legacy choices
    /// included, so the world generates as before.
    pub fn upgrade_to_current_format(self) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            ..self
        }
    }

    pub fn width_blocks(&self) -> i32 {
        self.width_blocks
    }
    pub fn circumference_blocks(&self) -> i32 {
        self.circumference_blocks
    }
    pub fn generator_seed(&self) -> i64 {
        self.generator_seed
    }
    pub fn wall_height_blocks(&self) -> i32 {
        self.wall_height_blocks
    }
    pub fn surface_reference_y(&self) -> i32 {
        self.surface_reference_y
    }
    pub fn terrain_noise_mapping(&self) -> i32 {
        self.terrain_noise_mapping
    }
    pub fn wall_style(&self) -> RingWallStyle {
        self.wall_style
    }
    pub fn generation(&self) -> RingWorldGenerationSettings {
        self.generation
    }
    pub fn format_version(&self) -> i32 {
        self.format_version
    }
    pub fn geometry(&self) -> RingGeometry {
        RingGeometry::new(self.width_blocks, self.circumference_blocks).expect("checked when made")
    }
}

/// The create-world presets: (label, circumference, width, wall height).
pub const PRESETS: [(&str, i32, i32, i32); 3] = [
    ("Small", 2_048, 128, DEFAULT_WALL_HEIGHT),
    ("Medium", 16_384, 256, DEFAULT_WALL_HEIGHT),
    ("Large", 32_768, 512, DEFAULT_WALL_HEIGHT),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::wall_style::{Palette, Pattern};

    fn legacy(format: i32) -> Result<RingWorldSettings, RingError> {
        RingWorldSettings::new(
            256,
            16_384,
            42,
            160,
            64,
            noise_mapping::for_settings_format(format),
            RingWallStyle::LEGACY,
            RingWorldGenerationSettings::DEFAULT,
            format,
        )
    }

    #[test]
    fn every_old_format_upgrades_keeping_its_values() {
        for format in 1..=FORMAT_VERSION {
            let old = legacy(format).unwrap();
            let up = old.upgrade_to_current_format();
            assert_eq!(up.format_version(), FORMAT_VERSION);
            assert_eq!(up.terrain_noise_mapping(), old.terrain_noise_mapping());
            assert_eq!(up.wall_style(), RingWallStyle::LEGACY);
            assert_eq!(up.generator_seed(), 42);
        }
        assert_eq!(
            legacy(2).unwrap().terrain_noise_mapping(),
            noise_mapping::LEGACY_AXIAL
        );
        assert_eq!(
            legacy(3).unwrap().terrain_noise_mapping(),
            noise_mapping::CURRENT
        );
    }

    #[test]
    fn a_format_refuses_what_it_could_not_have_saved() {
        let custom_wall = RingWallStyle::custom(6, Palette::Wood, Pattern::Masonry, 10).unwrap();
        let s = |mapping, wall, generation, format| {
            RingWorldSettings::new(256, 16_384, 0, 160, 64, mapping, wall, generation, format)
        };
        let default = RingWorldGenerationSettings::DEFAULT;
        let river = RingWorldGenerationSettings {
            continuous_river: true,
            ..default
        };
        assert!(s(noise_mapping::CURRENT, RingWallStyle::LEGACY, default, 2).is_err());
        assert!(s(noise_mapping::CURRENT, custom_wall, default, 3).is_err());
        assert!(s(noise_mapping::CURRENT, custom_wall, river, 4).is_err());
        assert!(s(noise_mapping::CURRENT, custom_wall, river, 5).is_ok());
        assert!(s(noise_mapping::CURRENT, custom_wall, river, 6).is_err());
        assert!(RingWorldSettings::new(256, 16_384, 0, 160, 63, 4, custom_wall, river, 5).is_err());
        assert!(RingWorldSettings::new(256, 16_384, 0, 31, 64, 4, custom_wall, river, 5).is_err());
    }

    #[test]
    fn new_worlds_get_the_current_format_and_mapping() {
        let s = RingWorldSettings::for_new_world(
            256,
            16_384,
            7,
            160,
            RingWallStyle::DEFAULT,
            RingWorldGenerationSettings::DEFAULT,
        )
        .unwrap();
        assert_eq!(
            (s.format_version(), s.terrain_noise_mapping()),
            (FORMAT_VERSION, noise_mapping::CURRENT)
        );
        assert_eq!(s.geometry().radius(), 16_384.0 / std::f64::consts::TAU);
    }

    #[test]
    fn enum_ids_and_names_round_trip() {
        for f in RingAtlasFidelity::ALL {
            assert_eq!(RingAtlasFidelity::from_id(f.id()).unwrap(), f);
            assert_eq!(RingAtlasFidelity::from_name(f.name()), Some(f));
        }
        assert_eq!(
            RingAtlasFidelity::for_sample_step(1).unwrap(),
            RingAtlasFidelity::Full
        );
        assert!(RingAtlasFidelity::from_id(5).is_err());
        assert_eq!(
            RingWorldLayout::from_id(1).unwrap(),
            RingWorldLayout::Archipelago
        );
        assert_eq!(
            RingWorldLayout::Archipelago.next(),
            RingWorldLayout::Vanilla
        );
    }
}

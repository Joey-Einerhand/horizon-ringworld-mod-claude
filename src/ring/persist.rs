//! The saved form of a world's ring settings: `<world>/horizon-mod-data/ringworld/settings.properties`,
//! the fields of RingWorld's settings codec (format 5) as `key=value` lines. A field an older save
//! lacks takes the default its format had, and decoding upgrades it to the current format.

use super::{
    RingError,
    config::parse_properties,
    noise_mapping,
    settings::{
        self, RingAtlasFidelity, RingWorldGenerationSettings, RingWorldLayout, RingWorldSettings,
    },
    wall_style::{Palette, Pattern, RingWallStyle},
};

/// The file inside the mod's world data folder.
pub const FILE: &str = "settings.properties";

/// The saved text of `s`.
pub fn encode(s: &RingWorldSettings) -> String {
    let w = s.wall_style();
    let g = s.generation();
    format!(
        "# Horizon-Ringworld world settings. Fixed once the world exists: do not edit.\n\
         format={}\nwidth={}\ncircumference={}\nseed={}\nwallHeight={}\nsurfaceReferenceY={}\n\
         terrainNoiseMapping={}\nwall.thickness={}\nwall.palette={}\nwall.pattern={}\nwall.decay={}\n\
         wall.format={}\ngeneration.atlas_fidelity={}\ngeneration.layout={}\ngeneration.continuous_river={}\n\
         generation.more_structures={}\ngeneration.format={}\n",
        s.format_version(),
        s.width_blocks(),
        s.circumference_blocks(),
        s.generator_seed(),
        s.wall_height_blocks(),
        s.surface_reference_y(),
        s.terrain_noise_mapping(),
        w.thickness_blocks(),
        w.palette().id(),
        w.pattern().id(),
        w.decay_percent(),
        w.format_version(),
        g.atlas_fidelity.id(),
        g.layout.id(),
        g.continuous_river,
        g.more_structures,
        RingWorldGenerationSettings::FORMAT_VERSION,
    )
}

/// The settings in a saved text, upgraded to the current format.
pub fn decode(text: &str) -> Result<RingWorldSettings, RingError> {
    let p = parse_properties(text);
    let required = |key: &str| {
        p.get(key)
            .ok_or_else(|| RingError::new(format!("saved ring settings lack {key}")))
    };
    let int = |key: &str| -> Result<i32, RingError> {
        required(key)?
            .trim()
            .parse()
            .map_err(|_| RingError::new(format!("saved ring setting {key} is not an integer")))
    };
    let optional_int = |key: &str, fallback: i32| {
        if p.contains_key(key) {
            int(key)
        } else {
            Ok(fallback)
        }
    };
    let boolean = |key: &str| -> Result<bool, RingError> {
        match required(key)?.trim() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(RingError::new(format!(
                "saved ring setting {key} is not true or false"
            ))),
        }
    };

    let format = int("format")?;
    let seed: i64 = required("seed")?
        .trim()
        .parse()
        .map_err(|_| RingError::new("saved ring setting seed is not an integer"))?;
    let wall_style = if p.contains_key("wall.thickness") {
        RingWallStyle::new(
            int("wall.thickness")?,
            Palette::from_id(int("wall.palette")?)?,
            Pattern::from_id(int("wall.pattern")?)?,
            int("wall.decay")?,
            int("wall.format")?,
        )?
    } else {
        RingWallStyle::LEGACY
    };
    let generation = if p.contains_key("generation.format") {
        if int("generation.format")? != RingWorldGenerationSettings::FORMAT_VERSION {
            return Err(RingError::new(
                "unsupported RingWorld generation-settings format",
            ));
        }
        RingWorldGenerationSettings {
            atlas_fidelity: RingAtlasFidelity::from_id(int("generation.atlas_fidelity")?)?,
            layout: RingWorldLayout::from_id(int("generation.layout")?)?,
            continuous_river: boolean("generation.continuous_river")?,
            more_structures: boolean("generation.more_structures")?,
        }
    } else {
        RingWorldGenerationSettings::DEFAULT
    };
    let saved = RingWorldSettings::new(
        int("width")?,
        int("circumference")?,
        seed,
        int("wallHeight")?,
        optional_int("surfaceReferenceY", 64)?,
        optional_int("terrainNoiseMapping", noise_mapping::LEGACY_AXIAL)?,
        wall_style,
        generation,
        format,
    )?;
    Ok(if saved.format_version() == settings::FORMAT_VERSION {
        saved
    } else {
        saved.upgrade_to_current_format()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::wall_style::Preset;

    #[test]
    fn saved_settings_read_back_the_same() {
        let s = RingWorldSettings::for_new_world(
            512,
            32_768,
            -1_234_567_890_123,
            200,
            Preset::ObsidianBastion.style(),
            RingWorldGenerationSettings {
                more_structures: true,
                ..RingWorldGenerationSettings::DEFAULT
            },
        )
        .unwrap();
        assert_eq!(decode(&encode(&s)).unwrap(), s);
    }

    #[test]
    fn an_old_save_takes_its_formats_defaults_and_upgrades() {
        let s =
            decode("format=2\nwidth=256\ncircumference=16384\nseed=5\nwallHeight=160\n").unwrap();
        assert_eq!(s.format_version(), settings::FORMAT_VERSION);
        assert_eq!(s.terrain_noise_mapping(), noise_mapping::LEGACY_AXIAL);
        assert_eq!(s.wall_style(), RingWallStyle::LEGACY);
        assert_eq!(s.generation(), RingWorldGenerationSettings::DEFAULT);
    }

    #[test]
    fn broken_saves_are_refused_not_guessed() {
        assert!(decode("").is_err());
        assert!(decode("format=5\nwidth=256\ncircumference=16384\nwallHeight=160\n").is_err());
        assert!(
            decode("format=9\nwidth=256\ncircumference=16384\nseed=1\nwallHeight=160\n").is_err()
        );
        let text = encode(
            &RingWorldSettings::for_new_world(
                256,
                16_384,
                1,
                160,
                RingWallStyle::DEFAULT,
                RingWorldGenerationSettings::DEFAULT,
            )
            .unwrap(),
        );
        assert!(
            decode(&text.replace(
                "generation.more_structures=false",
                "generation.more_structures=maybe"
            ))
            .is_err()
        );
    }
}

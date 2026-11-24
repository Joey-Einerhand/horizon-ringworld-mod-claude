// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingSkyProfile.java and RingSkyCycle.java.

//! The ring's sky: a backdrop, a fixed sun whose brightness and colour follow vanilla's day clock,
//! and stars fixed in inertial space.

use super::{RingError, RingGeometry};

/// The sky behind the ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Backdrop {
    Atmosphere,
    Night,
    Void,
}

/// The visible light source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LightSource {
    Small,
    Large,
    None,
}

impl Backdrop {
    pub const ALL: [Self; 3] = [Self::Atmosphere, Self::Night, Self::Void];
    pub fn id(self) -> i32 {
        Self::ALL.iter().position(|v| *v == self).unwrap() as i32
    }
    pub fn from_id(id: i32) -> Result<Self, RingError> {
        usize::try_from(id)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
            .ok_or_else(|| RingError::new(format!("unknown sky backdrop {id}")))
    }
    pub fn name(self) -> &'static str {
        ["ATMOSPHERE", "NIGHT", "VOID"][self.id() as usize]
    }
    pub fn label(self) -> &'static str {
        ["Atmosphere", "Night", "Void"][self.id() as usize]
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }
    pub fn next(self) -> Self {
        Self::ALL[(self.id() as usize + 1) % 3]
    }
}

impl LightSource {
    pub const ALL: [Self; 3] = [Self::Small, Self::Large, Self::None];
    pub fn id(self) -> i32 {
        Self::ALL.iter().position(|v| *v == self).unwrap() as i32
    }
    pub fn from_id(id: i32) -> Result<Self, RingError> {
        usize::try_from(id)
            .ok()
            .and_then(|i| Self::ALL.get(i).copied())
            .ok_or_else(|| RingError::new(format!("unknown sky light source {id}")))
    }
    pub fn name(self) -> &'static str {
        ["SMALL", "LARGE", "NONE"][self.id() as usize]
    }
    pub fn label(self) -> &'static str {
        ["Small", "Large", "None"][self.id() as usize]
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }
    /// The sun quad's half width.
    pub fn half_width(self) -> f32 {
        [3.0, 15.0, 0.0][self.id() as usize]
    }
    pub fn next(self) -> Self {
        Self::ALL[(self.id() as usize + 1) % 3]
    }
}

/// The server-owned look of the sky.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RingSkyProfile {
    pub backdrop: Backdrop,
    pub light_source: LightSource,
}

impl RingSkyProfile {
    pub const FORMAT_VERSION: i32 = 1;
    pub const DEFAULT: Self = Self {
        backdrop: Backdrop::Atmosphere,
        light_source: LightSource::Small,
    };

    /// RingWorld's five combined presets from before sky and sun became separate settings.
    pub fn from_legacy_preset(name: &str) -> Result<Self, RingError> {
        let (backdrop, light_source) = match name.trim().to_ascii_uppercase().as_str() {
            "MINECRAFT_ATMOSPHERE" => (Backdrop::Atmosphere, LightSource::Small),
            "SPACE_HABITAT" => (Backdrop::Night, LightSource::Small),
            "DISTANT_STAR" => (Backdrop::Night, LightSource::Large),
            "NIGHT_HABITAT" => (Backdrop::Night, LightSource::None),
            "MINIMAL_VOID" => (Backdrop::Void, LightSource::None),
            _ => return Err(RingError::new("skyPreset must name a supported sky preset")),
        };
        Ok(Self {
            backdrop,
            light_source,
        })
    }
}

pub const DAY_LENGTH_TICKS: i64 = 24_000;
pub const FIXED_SUN_ANGLE_RADIANS: f32 = 0.0;
/// One tenth of vanilla's padded 30-unit sun quad.
pub const SUN_HALF_WIDTH: f32 = 3.0;
/// The share of vanilla's padded sun quad the bright disc fills.
pub const SUN_VISIBLE_TEXTURE_SCALE: f32 = 0.2625;
pub const SUN_RENDER_DISTANCE: f32 = 100.0;

/// The angular radius of the visible disc, about 0.45°.
pub fn sun_angular_half_width_degrees() -> f32 {
    ((SUN_HALF_WIDTH * SUN_VISIBLE_TEXTURE_SCALE) / 100.0)
        .atan()
        .to_degrees()
}

/// The rotation that keeps one inertially fixed star field in the player's tangent frame: moving
/// around the ring turns local up, so the sky turns the other way.
pub fn star_field_angle_radians(geometry: &RingGeometry, camera_x: f64) -> f32 {
    -geometry.angle_at(camera_x) as f32
}

/// The sun's apparent brightness and colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunVisual {
    pub brightness: f32,
    pub red: f32,
    pub green: f32,
    pub blue: f32,
}

const DAWN: SunVisual = SunVisual {
    brightness: 0.35,
    red: 1.00,
    green: 0.58,
    blue: 0.30,
};
const NOON: SunVisual = SunVisual {
    brightness: 1.00,
    red: 1.00,
    green: 1.00,
    blue: 0.94,
};
const DUSK: SunVisual = SunVisual {
    brightness: 0.35,
    red: 1.00,
    green: 0.52,
    blue: 0.26,
};
const MIDNIGHT: SunVisual = SunVisual {
    brightness: 0.04,
    red: 0.38,
    green: 0.52,
    blue: 1.00,
};

/// The sun at vanilla `time_of_day`: dawn, noon, dusk and midnight keyframes, smoothstepped over
/// each 6000-tick quarter.
pub fn sun_visual(time_of_day: f64) -> SunVisual {
    let day = DAY_LENGTH_TICKS as f64;
    let mut phase = time_of_day % day;
    if phase < 0.0 {
        phase += day;
    }
    let (from, to, start) = match phase {
        p if p < 6_000.0 => (DAWN, NOON, 0.0),
        p if p < 12_000.0 => (NOON, DUSK, 6_000.0),
        p if p < 18_000.0 => (DUSK, MIDNIGHT, 12_000.0),
        _ => (MIDNIGHT, DAWN, 18_000.0),
    };
    let p = ((phase - start) / 6_000.0) as f32;
    let t = p * p * (3.0 - 2.0 * p);
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    SunVisual {
        brightness: lerp(from.brightness, to.brightness),
        red: lerp(from.red, to.red),
        green: lerp(from.green, to.green),
        blue: lerp(from.blue, to.blue),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframes_land_on_their_quarter_hours() {
        assert_eq!(sun_visual(0.0), DAWN);
        assert_eq!(sun_visual(6_000.0), NOON);
        assert_eq!(sun_visual(12_000.0), DUSK);
        assert_eq!(sun_visual(18_000.0), MIDNIGHT);
        assert_eq!(sun_visual(24_000.0 + 6_000.0), NOON);
        assert_eq!(sun_visual(-6_000.0), MIDNIGHT);
        // Halfway between dawn and noon, smoothstep is exactly half.
        let mid = sun_visual(3_000.0);
        assert!((mid.brightness - (0.35 + 1.0) / 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_sun_disc_is_about_half_a_degree_wide() {
        assert!((sun_angular_half_width_degrees() - 0.451).abs() < 0.001);
    }

    #[test]
    fn legacy_presets_and_ids_decode() {
        assert_eq!(
            RingSkyProfile::from_legacy_preset("distant_star").unwrap(),
            RingSkyProfile {
                backdrop: Backdrop::Night,
                light_source: LightSource::Large
            }
        );
        assert!(RingSkyProfile::from_legacy_preset("SUNNY").is_err());
        assert_eq!(LightSource::from_id(1).unwrap().half_width(), 15.0);
        assert!(Backdrop::from_id(3).is_err());
    }

    #[test]
    fn stars_turn_against_the_walk() {
        let g = RingGeometry::new(256, 16_384).unwrap();
        let quarter = star_field_angle_radians(&g, 4_096.0);
        assert!((quarter + std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }
}

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingWallStyle.java.

//! The appearance of both rim walls: thickness, palette, pattern and decay.

use super::RingError;

/// How the two finite rim walls look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RingWallStyle {
    thickness_blocks: i32,
    palette: Palette,
    pattern: Pattern,
    decay_percent: i32,
    format_version: i32,
}

impl RingWallStyle {
    pub const FORMAT_VERSION: i32 = 1;
    pub const MIN_THICKNESS: i32 = 1;
    pub const MAX_THICKNESS: i32 = 32;

    /// The exact look of worlds made before rims were configurable.
    pub const LEGACY: Self = Self::unchecked(5, Palette::Weathered, Pattern::Clustered, 0);
    /// What new worlds get. Horizon-Ringworld makes the rim monumental: 16 blocks thick, against RingWorld's 5.
    pub const DEFAULT: Self = Self::unchecked(22, Palette::Industrial, Pattern::Engineered, 25);

    const fn unchecked(thickness: i32, palette: Palette, pattern: Pattern, decay: i32) -> Self {
        Self {
            thickness_blocks: thickness,
            palette,
            pattern,
            decay_percent: decay,
            format_version: Self::FORMAT_VERSION,
        }
    }

    pub fn new(
        thickness_blocks: i32,
        palette: Palette,
        pattern: Pattern,
        decay_percent: i32,
        format_version: i32,
    ) -> Result<Self, RingError> {
        if !(Self::MIN_THICKNESS..=Self::MAX_THICKNESS).contains(&thickness_blocks) {
            return Err(RingError::new(format!(
                "rim thickness must be between {} and {} blocks",
                Self::MIN_THICKNESS,
                Self::MAX_THICKNESS
            )));
        }
        if !(0..=100).contains(&decay_percent) {
            return Err(RingError::new(
                "rim decay must be between 0 and 100 percent",
            ));
        }
        if format_version != Self::FORMAT_VERSION {
            return Err(RingError::new(format!(
                "unsupported rim style format {format_version}"
            )));
        }
        Ok(Self::unchecked(
            thickness_blocks,
            palette,
            pattern,
            decay_percent,
        ))
    }

    pub fn custom(
        thickness: i32,
        palette: Palette,
        pattern: Pattern,
        decay: i32,
    ) -> Result<Self, RingError> {
        Self::new(thickness, palette, pattern, decay, Self::FORMAT_VERSION)
    }

    pub fn thickness_blocks(&self) -> i32 {
        self.thickness_blocks
    }
    pub fn palette(&self) -> Palette {
        self.palette
    }
    pub fn pattern(&self) -> Pattern {
        self.pattern
    }
    pub fn decay_percent(&self) -> i32 {
        self.decay_percent
    }
    pub fn format_version(&self) -> i32 {
        self.format_version
    }

    pub fn concise_label(&self) -> String {
        format!(
            "{} · {} · {}%",
            self.palette.label(),
            self.pattern.label(),
            self.decay_percent
        )
    }
}

macro_rules! id_enum {
    ($(#[$doc:meta])* $name:ident, $what:literal { $($variant:ident = $id:literal, $label:literal $(, $extra:literal)?;)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),* }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];
            /// The id saved worlds and the config file use.
            pub fn id(self) -> i32 { match self { $(Self::$variant => $id),* } }
            pub fn label(self) -> &'static str { match self { $(Self::$variant => $label),* } }
            pub fn from_id(id: i32) -> Result<Self, RingError> {
                Self::ALL.iter().copied().find(|v| v.id() == id)
                    .ok_or_else(|| RingError::new(format!(concat!("unknown ", $what, " {}"), id)))
            }
        }
    };
}

id_enum!(
    /// The rim's block palette.
    Palette, "rim palette" {
        Weathered = 0, "Weathered stone";
        Ancient = 1, "Ancient masonry";
        Natural = 2, "Natural rock";
        Alloy = 3, "Ring alloy";
        Industrial = 4, "RingWorld";
        Overgrown = 5, "Overgrown ruin";
        Monolith = 6, "Clean monolith";
        Nether = 7, "Nether fortress";
        Obsidian = 8, "Obsidian bastion";
        Wood = 9, "Timber rampart";
    }
);

impl Palette {
    /// What the palette is made of, for the create-world screen.
    pub fn materials(self) -> &'static str {
        match self {
            Self::Weathered => "Cobble, mossy cobble, stone, andesite",
            Self::Ancient => "Stone brick, cracked, mossy, cobble",
            Self::Natural => "Stone, tuff, andesite, cobble, moss",
            Self::Alloy => "Smooth stone, diorite, calcite, prismarine",
            Self::Industrial => "Deepslate, basalt, tuff, 0.1% lanterns",
            Self::Overgrown => "Stone brick, mossy, cracked, moss",
            Self::Monolith => "Smooth stone, calcite, polished andesite",
            Self::Nether => "Nether brick, red brick, blackstone, magma",
            Self::Obsidian => "Obsidian, crying, blackstone",
            Self::Wood => "Oak, spruce, dark oak, stripped timber",
        }
    }
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|v| *v == self).unwrap();
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

id_enum!(
    /// How the rim's blocks are arranged.
    Pattern, "rim pattern" {
        Clustered = 0, "Clustered";
        Masonry = 1, "Masonry";
        Strata = 2, "Strata";
        Panels = 3, "Panels & ribs";
        Gradient = 4, "Gradient";
        Hybrid = 5, "Hybrid";
        Engineered = 6, "RingWorld Structure";
    }
);

impl Pattern {
    /// The patterns offered for new worlds; the others still decode for old saves.
    pub const SELECTABLE: [Self; 3] = [Self::Engineered, Self::Masonry, Self::Gradient];

    pub fn next(self) -> Self {
        match Self::SELECTABLE.iter().position(|v| *v == self) {
            Some(i) => Self::SELECTABLE[(i + 1) % Self::SELECTABLE.len()],
            None => Self::Engineered,
        }
    }
}

/// The rim presets of the create-world screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Preset {
    WeatheredFortification,
    AncientMasonry,
    NaturalEscarpment,
    RingAlloy,
    IndustrialSuperstructure,
    OvergrownRuin,
    CleanMonolith,
    NetherFortress,
    ObsidianBastion,
    TimberRampart,
}

impl Preset {
    pub const ALL: [Self; 10] = [
        Self::WeatheredFortification,
        Self::AncientMasonry,
        Self::NaturalEscarpment,
        Self::RingAlloy,
        Self::IndustrialSuperstructure,
        Self::OvergrownRuin,
        Self::CleanMonolith,
        Self::NetherFortress,
        Self::ObsidianBastion,
        Self::TimberRampart,
    ];

    /// The name the config file's `wallPreset` key uses (RingWorld's Java enum name).
    pub fn name(self) -> &'static str {
        match self {
            Self::WeatheredFortification => "WEATHERED_FORTIFICATION",
            Self::AncientMasonry => "ANCIENT_MASONRY",
            Self::NaturalEscarpment => "NATURAL_ESCARPMENT",
            Self::RingAlloy => "RING_ALLOY",
            Self::IndustrialSuperstructure => "INDUSTRIAL_SUPERSTRUCTURE",
            Self::OvergrownRuin => "OVERGROWN_RUIN",
            Self::CleanMonolith => "CLEAN_MONOLITH",
            Self::NetherFortress => "NETHER_FORTRESS",
            Self::ObsidianBastion => "OBSIDIAN_BASTION",
            Self::TimberRampart => "TIMBER_RAMPART",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::WeatheredFortification => "Weathered",
            Self::AncientMasonry => "Ancient",
            Self::NaturalEscarpment => "Escarpment",
            Self::RingAlloy => "Ring alloy",
            Self::IndustrialSuperstructure => "RingWorld",
            Self::OvergrownRuin => "Overgrown",
            Self::CleanMonolith => "Monolith",
            Self::NetherFortress => "Nether",
            Self::ObsidianBastion => "Obsidian",
            Self::TimberRampart => "Wood",
        }
    }

    pub fn style(self) -> RingWallStyle {
        use {Palette as Pa, Pattern as Pt};
        let (thickness, palette, pattern, decay) = match self {
            Self::WeatheredFortification => (5, Pa::Weathered, Pt::Masonry, 25),
            Self::AncientMasonry => (6, Pa::Ancient, Pt::Masonry, 40),
            Self::NaturalEscarpment => (8, Pa::Natural, Pt::Gradient, 15),
            Self::RingAlloy => (5, Pa::Alloy, Pt::Engineered, 5),
            Self::IndustrialSuperstructure => (7, Pa::Industrial, Pt::Engineered, 10),
            Self::OvergrownRuin => (6, Pa::Overgrown, Pt::Masonry, 70),
            Self::CleanMonolith => (4, Pa::Monolith, Pt::Engineered, 0),
            Self::NetherFortress => (7, Pa::Nether, Pt::Masonry, 25),
            Self::ObsidianBastion => (5, Pa::Obsidian, Pt::Engineered, 8),
            Self::TimberRampart => (4, Pa::Wood, Pt::Engineered, 20),
        };
        RingWallStyle::unchecked(thickness, palette, pattern, decay)
    }

    pub fn descriptor(self) -> String {
        let s = self.style();
        format!(
            "{} thick · {} · {}% decay",
            s.thickness_blocks(),
            s.pattern().label(),
            s.decay_percent()
        )
    }

    pub fn materials(self) -> &'static str {
        self.style().palette().materials()
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|v| *v == self).unwrap();
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    /// The preset with exactly this style, if any.
    pub fn find(style: &RingWallStyle) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.style() == *style)
    }

    /// The preset with exactly this style, or the default industrial one.
    pub fn matching(style: &RingWallStyle) -> Self {
        Self::find(style).unwrap_or(Self::IndustrialSuperstructure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thickness_decay_and_format_are_bounded() {
        assert!(RingWallStyle::custom(0, Palette::Wood, Pattern::Masonry, 10).is_err());
        assert!(RingWallStyle::custom(33, Palette::Wood, Pattern::Masonry, 10).is_err());
        assert!(RingWallStyle::custom(5, Palette::Wood, Pattern::Masonry, 101).is_err());
        assert!(RingWallStyle::new(5, Palette::Wood, Pattern::Masonry, 10, 2).is_err());
        assert!(RingWallStyle::custom(32, Palette::Wood, Pattern::Masonry, 100).is_ok());
    }

    #[test]
    fn ids_round_trip_and_unknown_ids_are_refused() {
        for p in Palette::ALL {
            assert_eq!(Palette::from_id(p.id()).unwrap(), *p);
        }
        for p in Pattern::ALL {
            assert_eq!(Pattern::from_id(p.id()).unwrap(), *p);
        }
        assert!(Palette::from_id(10).is_err());
        assert!(Pattern::from_id(-1).is_err());
    }

    #[test]
    fn presets_match_ringworlds_table() {
        let ringworld = Preset::IndustrialSuperstructure.style();
        assert_eq!(
            (
                ringworld.thickness_blocks(),
                ringworld.palette(),
                ringworld.pattern(),
                ringworld.decay_percent()
            ),
            (7, Palette::Industrial, Pattern::Engineered, 10)
        );
        assert_eq!(
            Preset::OvergrownRuin.descriptor(),
            "6 thick · Masonry · 70% decay"
        );
        // The default style is not a preset: it falls back to the industrial one.
        assert_eq!(Preset::find(&RingWallStyle::DEFAULT), None);
        assert_eq!(
            Preset::matching(&RingWallStyle::DEFAULT),
            Preset::IndustrialSuperstructure
        );
        assert_eq!(
            Preset::from_name("TIMBER_RAMPART"),
            Some(Preset::TimberRampart)
        );
    }

    #[test]
    fn only_selectable_patterns_cycle() {
        assert_eq!(Pattern::Engineered.next(), Pattern::Masonry);
        assert_eq!(Pattern::Gradient.next(), Pattern::Engineered);
        assert_eq!(Pattern::Strata.next(), Pattern::Engineered);
        assert_eq!(Palette::Wood.next(), Palette::Weathered);
    }
}

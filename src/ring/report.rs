// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingDimensionReport.java and RingDimensionCostEstimate.java.

//! Whether a prospective ring is safe as a whole playable Overworld, and what it costs: the
//! create-world screen's live maths and the new-world gate.

use super::{RingError, RingGeometry, noise_mapping};

/// Vanilla 26.3's Overworld build range.
pub const VANILLA_OVERWORLD_BOTTOM_Y: i32 = -64;
pub const VANILLA_OVERWORLD_TOP_Y_EXCLUSIVE: i32 = 320;
pub const MIN_WALL_HEIGHT_BLOCKS: i32 = 32;
pub const MIN_RADIAL_CLEARANCE_BLOCKS: i32 = 64;
pub const CLOUD_CLEARANCE_BLOCKS: i32 = 8;
pub const MIN_PLAYABLE_INTERIOR_BLOCKS: i32 = 64;
/// Vanilla walking speed without sprinting, effects or slowing terrain.
pub const NORMAL_WALKING_SPEED_BLOCKS_PER_SECOND: f64 = 4.317;
/// The technical limit of the integer noise cache and the float shader phase.
pub const MAX_AXIS_BLOCKS: i32 = 1_048_576;
pub const WARN_CANONICAL_CHUNKS: i64 = 500_000;
pub const WARN_ATLAS_CELLS: i64 = 4_000_000;
/// Fits the Large preset (32,768 × 512) at one sample per block.
pub const MAX_ATLAS_CELLS: i64 = 16_777_216;
pub const WARN_PREGENERATION_SECONDS: i64 = 30 * 60;
pub const WARN_GENERATED_WORLD_BYTES: i64 = 512 * 1024 * 1024;

/// The atlas samples one cell per block.
pub const ATLAS_SAMPLE_STEP_BLOCKS: i32 = 1;
pub const ATLAS_TILE_SIZE: i64 = 16;
pub const ATLAS_ESTIMATED_BYTES_PER_CELL: i64 = 12;

/// The operational cost of one layout, scaled from RingWorld's measured reference run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CostEstimate {
    pub pregeneration_seconds: i64,
    pub generated_world_bytes: i64,
    pub atlas_wire_bytes: i64,
    pub minimum_atlas_transfer_ticks: i64,
}

impl CostEstimate {
    pub const REFERENCE_CANONICAL_CHUNKS: i64 = 16_384;
    pub const REFERENCE_PREGENERATION_SECONDS: i64 = 817;
    pub const REFERENCE_GENERATED_WORLD_BYTES: i64 = 177_523_917;
    pub const ATLAS_TILES_PER_TICK: i64 = 8;

    pub fn estimate(geometry: &RingGeometry, atlas_sample_step: i32) -> Result<Self, RingError> {
        check_step(atlas_sample_step)?;
        let step = i64::from(atlas_sample_step);
        let chunks =
            i64::from(geometry.circumference_chunks()) * i64::from(geometry.width_chunks());
        let columns = divide_ceil(i64::from(geometry.circumference_blocks()), step);
        let rows = divide_ceil(i64::from(geometry.width_blocks()), step);
        let tiles = divide_ceil(columns, ATLAS_TILE_SIZE) * divide_ceil(rows, ATLAS_TILE_SIZE);
        let scale =
            |reference: i64| divide_ceil(chunks * reference, Self::REFERENCE_CANONICAL_CHUNKS);
        Ok(Self {
            pregeneration_seconds: scale(Self::REFERENCE_PREGENERATION_SECONDS),
            generated_world_bytes: scale(Self::REFERENCE_GENERATED_WORLD_BYTES),
            atlas_wire_bytes: columns * rows * ATLAS_ESTIMATED_BYTES_PER_CELL + tiles * 2,
            minimum_atlas_transfer_ticks: divide_ceil(tiles, Self::ATLAS_TILES_PER_TICK),
        })
    }
}

/// One layout's validation and cost.
#[derive(Clone, Debug, PartialEq)]
pub struct DimensionReport {
    pub geometry: RingGeometry,
    pub rim_thickness_blocks: i32,
    pub playable_interior_blocks: i32,
    pub playable_interior_area_blocks: i64,
    pub world_bottom_y: i32,
    pub world_top_y_exclusive: i32,
    pub wall_height_blocks: i32,
    pub wall_top_y_exclusive: i32,
    pub cloud_base_y: i32,
    pub radial_clearance_at_highest_plane: f64,
    pub opposite_angular_width_degrees: f64,
    pub canonical_chunk_count: i64,
    pub atlas_columns: i32,
    pub atlas_rows: i32,
    pub atlas_cell_count: i64,
    pub estimated_atlas_bytes: i64,
    pub estimated_noise_coordinate_bytes: i64,
    pub cost: CostEstimate,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl DimensionReport {
    /// The report for vanilla's Overworld height.
    pub fn for_vanilla_overworld(
        geometry: RingGeometry,
        wall_height_blocks: i32,
        rim_thickness_blocks: i32,
    ) -> Result<Self, RingError> {
        Self::evaluate(
            geometry,
            wall_height_blocks,
            VANILLA_OVERWORLD_BOTTOM_Y,
            VANILLA_OVERWORLD_TOP_Y_EXCLUSIVE,
            rim_thickness_blocks,
            ATLAS_SAMPLE_STEP_BLOCKS,
        )
    }

    /// `Err` for arguments no layout can have; a layout's own problems go in `errors`.
    pub fn evaluate(
        geometry: RingGeometry,
        wall_height_blocks: i32,
        world_bottom_y: i32,
        world_top_y_exclusive: i32,
        rim_thickness_blocks: i32,
        atlas_sample_step: i32,
    ) -> Result<Self, RingError> {
        if world_top_y_exclusive <= world_bottom_y {
            return Err(RingError::new("world top must be above world bottom"));
        }
        if rim_thickness_blocks <= 0 {
            return Err(RingError::new("rim thickness must be positive"));
        }
        check_step(atlas_sample_step)?;
        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        let (wall_top, cloud_base) = match world_bottom_y
            .checked_add(wall_height_blocks)
            .and_then(|top| Some((top, top.checked_add(CLOUD_CLEARANCE_BLOCKS)?)))
        {
            Some(v) => v,
            None => {
                errors.push(
                    "wall/cloud height arithmetic exceeds the integer coordinate range".to_owned(),
                );
                (i32::MAX, i32::MAX)
            }
        };
        if wall_height_blocks < MIN_WALL_HEIGHT_BLOCKS {
            errors.push(format!(
                "wall height must be at least {MIN_WALL_HEIGHT_BLOCKS} blocks"
            ));
        }
        if wall_top > world_top_y_exclusive {
            errors.push(format!(
                "wall top Y={wall_top} exceeds Overworld top Y={world_top_y_exclusive}"
            ));
        }
        if cloud_base > world_top_y_exclusive {
            errors.push(format!(
                "cloud base Y={cloud_base} exceeds Overworld top Y={world_top_y_exclusive}"
            ));
        }

        let interior = geometry.width_blocks() - rim_thickness_blocks * 2;
        let interior_area = i64::from(geometry.circumference_blocks()) * i64::from(interior);
        if interior < MIN_PLAYABLE_INTERIOR_BLOCKS {
            errors.push(format!(
                "width leaves only {interior} interior blocks after both {rim_thickness_blocks}-block rims"
            ));
        }

        let highest = world_top_y_exclusive.max(cloud_base);
        let clearance = geometry.physical_radius_at(f64::from(highest));
        if clearance < f64::from(MIN_RADIAL_CLEARANCE_BLOCKS) {
            let required = minimum_circumference_blocks(
                highest,
                RingGeometry::SURFACE_Y,
                f64::from(MIN_RADIAL_CLEARANCE_BLOCKS),
            )?;
            errors.push(format!(
                "circumference leaves only {clearance:.2} radial blocks at Y={highest}; at least \
                 {MIN_RADIAL_CLEARANCE_BLOCKS} are required (minimum aligned circumference {required})"
            ));
        }

        let noise_radius = noise_mapping::minimum_sampled_radius(&geometry);
        if noise_radius < noise_mapping::MINIMUM_NOISE_RADIUS_BLOCKS {
            errors.push(format!(
                "periodic terrain-noise band reaches radius {noise_radius:.2} blocks after its query margin; \
                 at least {:.2} blocks are required",
                noise_mapping::MINIMUM_NOISE_RADIUS_BLOCKS
            ));
        }
        if geometry.width_blocks() > MAX_AXIS_BLOCKS {
            errors.push(format!(
                "width exceeds the current {MAX_AXIS_BLOCKS}-block technical limit"
            ));
        }
        if geometry.circumference_blocks() > MAX_AXIS_BLOCKS {
            errors.push(format!(
                "circumference exceeds the current {MAX_AXIS_BLOCKS}-block technical limit"
            ));
        }

        let chunks =
            i64::from(geometry.circumference_chunks()) * i64::from(geometry.width_chunks());
        let step = i64::from(atlas_sample_step);
        let atlas_columns = divide_ceil(i64::from(geometry.circumference_blocks()), step);
        let atlas_rows = divide_ceil(i64::from(geometry.width_blocks()), step);
        let atlas_cells = atlas_columns * atlas_rows;
        let atlas_bytes = atlas_cells * ATLAS_ESTIMATED_BYTES_PER_CELL;
        let cost = CostEstimate::estimate(&geometry, atlas_sample_step)?;
        if atlas_cells > MAX_ATLAS_CELLS {
            errors.push(atlas_limit_message(atlas_cells));
        } else if atlas_cells > WARN_ATLAS_CELLS {
            warnings.push(format!(
                "terrain atlas requires {atlas_cells} cells (approximately {atlas_bytes} raw bytes)"
            ));
        }
        if chunks > WARN_CANONICAL_CHUNKS {
            warnings.push(format!(
                "complete-ring pregeneration requires {chunks} canonical chunks"
            ));
        }
        if cost.pregeneration_seconds > WARN_PREGENERATION_SECONDS
            || cost.generated_world_bytes > WARN_GENERATED_WORLD_BYTES
        {
            warnings.push(format!(
                "measured-reference full generation is about {} and {:.1} GiB of generated world data",
                format_duration(cost.pregeneration_seconds),
                cost.generated_world_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
            ));
        }
        let angular_width = geometry.opposite_angular_width_degrees(0.0);
        if angular_width < 2.5 {
            warnings.push(format!("opposite ring width is only {angular_width:.2} degrees and may look unusually narrow"));
        } else if angular_width > 120.0 {
            warnings.push(format!(
                "opposite ring width is {angular_width:.2} degrees and may dominate the sky"
            ));
        }

        Ok(Self {
            geometry,
            rim_thickness_blocks,
            playable_interior_blocks: interior,
            playable_interior_area_blocks: interior_area,
            world_bottom_y,
            world_top_y_exclusive,
            wall_height_blocks,
            wall_top_y_exclusive: wall_top,
            cloud_base_y: cloud_base,
            radial_clearance_at_highest_plane: clearance,
            opposite_angular_width_degrees: angular_width,
            canonical_chunk_count: chunks,
            atlas_columns: atlas_columns as i32,
            atlas_rows: atlas_rows as i32,
            atlas_cell_count: atlas_cells,
            estimated_atlas_bytes: atlas_bytes,
            estimated_noise_coordinate_bytes: i64::from(geometry.circumference_blocks()) * 16,
            cost,
            errors,
            warnings,
        })
    }

    /// One walking lap at vanilla's normal speed.
    pub fn normal_walking_lap_seconds(&self) -> f64 {
        f64::from(self.geometry.circumference_blocks()) / NORMAL_WALKING_SPEED_BLOCKS_PER_SECOND
    }
    pub fn diameter_blocks(&self) -> f64 {
        self.geometry.diameter()
    }
    pub fn has_high_generation_cost(&self) -> bool {
        self.canonical_chunk_count > WARN_CANONICAL_CHUNKS
            || self.atlas_cell_count > WARN_ATLAS_CELLS
            || self.cost.pregeneration_seconds > WARN_PREGENERATION_SECONDS
            || self.cost.generated_world_bytes > WARN_GENERATED_WORLD_BYTES
    }
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
    pub fn require_valid(&self) -> Result<(), RingError> {
        if self.is_valid() {
            Ok(())
        } else {
            Err(RingError::new(format!(
                "Invalid RingWorld dimensions: {}",
                self.errors.join("; ")
            )))
        }
    }
}

pub fn atlas_limit_message(cells: i64) -> String {
    format!(
        "Ring Larger than Max Atlas Size: terrain atlas requires {cells} cells; current limit is \
         {MAX_ATLAS_CELLS}. Reduce Around or Across until the ring fits within this limit."
    )
}

/// The smallest 16-aligned circumference whose radius keeps `clearance` blocks above `highest_y`.
pub fn minimum_circumference_blocks(
    highest_y: i32,
    surface_y: f64,
    clearance: f64,
) -> Result<i32, RingError> {
    // NaN fails both checks.
    if clearance.is_nan() || clearance < 0.0 || !clearance.is_finite() {
        return Err(RingError::new(
            "radial clearance must be finite and non-negative",
        ));
    }
    let radius = f64::from(highest_y) - surface_y + clearance;
    if radius.is_nan() || radius <= 0.0 || !radius.is_finite() {
        return Err(RingError::new(
            "required physical radius must be finite and positive",
        ));
    }
    let blocks = (std::f64::consts::TAU * radius).ceil();
    if blocks > f64::from(i32::MAX) - 15.0 {
        return Err(RingError::new(
            "minimum circumference exceeds integer coordinates",
        ));
    }
    Ok(((blocks as i64 + 15) / 16 * 16) as i32)
}

/// The admission check for a new world's layout: RingWorld's `validateNewWorldLayout`.
pub fn validate_new_world_layout(
    width_blocks: i32,
    circumference_blocks: i32,
    wall_height_blocks: i32,
    rim_thickness_blocks: i32,
) -> Result<DimensionReport, RingError> {
    let geometry = RingGeometry::new(width_blocks, circumference_blocks)?;
    if circumference_blocks < super::settings::MIN_NEW_WORLD_CIRCUMFERENCE {
        return Err(RingError::new(format!(
            "circumferenceBlocks must be at least {} for a new RingWorld",
            super::settings::MIN_NEW_WORLD_CIRCUMFERENCE
        )));
    }
    let report =
        DimensionReport::for_vanilla_overworld(geometry, wall_height_blocks, rim_thickness_blocks)?;
    report.require_valid()?;
    Ok(report)
}

fn check_step(step: i32) -> Result<(), RingError> {
    if step <= 0 || 16 % step != 0 {
        return Err(RingError::new("atlas sample step must divide one chunk"));
    }
    Ok(())
}

fn divide_ceil(value: i64, divisor: i64) -> i64 {
    (value + divisor - 1).div_euclid(divisor)
}

fn format_duration(seconds: i64) -> String {
    let (hours, minutes) = (seconds / 3_600, seconds % 3_600 / 60);
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::settings::PRESETS;

    #[test]
    fn all_three_presets_are_valid_new_worlds() {
        for (label, circumference, width, wall) in PRESETS {
            let report = validate_new_world_layout(width, circumference, wall, 22)
                .unwrap_or_else(|e| panic!("{label}: {e}"));
            assert_eq!(report.wall_top_y_exclusive, 149, "{label}");
            assert_eq!(report.cloud_base_y, 157, "{label}");
        }
    }

    #[test]
    fn the_medium_ring_matches_ringworlds_numbers() {
        let report = validate_new_world_layout(256, 16_384, 160, 5).unwrap();
        assert_eq!(report.canonical_chunk_count, 16_384);
        assert_eq!(report.atlas_cell_count, 4_194_304);
        assert_eq!(report.playable_interior_blocks, 246);
        // 63.3 minutes to walk around.
        assert!((report.normal_walking_lap_seconds() / 60.0 - 63.25).abs() < 0.01);
        // Exactly the reference run: 817 s.
        assert_eq!(report.cost.pregeneration_seconds, 817);
        // Large hits the atlas cap exactly, which is allowed.
        let large = validate_new_world_layout(512, 32_768, 160, 5).unwrap();
        assert_eq!(large.atlas_cell_count, MAX_ATLAS_CELLS);
    }

    #[test]
    fn layouts_that_cannot_work_are_refused() {
        // Below the new-world circumference.
        assert!(validate_new_world_layout(128, 1_024, 160, 5).is_err());
        // A wall above the build height.
        assert!(validate_new_world_layout(256, 16_384, 384, 5).is_err());
        // Rims eat the band: 64 interior blocks are allowed, 62 are not.
        assert!(validate_new_world_layout(128, 16_384, 160, 32).is_ok());
        assert!(validate_new_world_layout(128, 16_384, 160, 33).is_err());
        // Past the atlas cap.
        let err = validate_new_world_layout(1_024, 32_768, 160, 5).unwrap_err();
        assert!(err.message().contains("Max Atlas Size"), "{err}");
    }

    #[test]
    fn minimum_circumference_rounds_up_to_whole_chunks() {
        // highest 320, surface 64, clearance 64: radius 320 → 2010.6 → 2016.
        assert_eq!(
            minimum_circumference_blocks(320, 64.0, 64.0).unwrap(),
            2_016
        );
        assert!(minimum_circumference_blocks(0, 64.0, 0.0).is_err());
    }
}

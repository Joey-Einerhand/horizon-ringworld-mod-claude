// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingTerrainNoiseMapping.java.

//! The versioned embedding of ring columns into the terrain-noise plane. New worlds read every
//! X/Z noise at a point on a circle of radius `R + z`, so terrain joins where X wraps.

use super::{RingError, RingGeometry};
use std::f64::consts::TAU;

/// The historical mapping of RingWorld's public alphas; existing worlds only.
pub const LEGACY_AXIAL: i32 = 1;
/// The orthogonal annular embedding.
pub const ANNULAR: i32 = 2;
/// Annular density plus periodic surface-system and carver identities.
pub const ANNULAR_COMPLETE: i32 = 3;
/// The complete annular mapping including vanilla's direct `BlendedNoise` sampler.
pub const ANNULAR_COMPLETE_V2: i32 = 4;
pub const CURRENT: i32 = ANNULAR_COMPLETE_V2;

/// A conservative allowance for structure and column queries beside the band.
pub const QUERY_MARGIN_BLOCKS: i32 = 64;
/// Avoids the severe compression as the annular radius approaches zero.
pub const MINIMUM_NOISE_RADIUS_BLOCKS: f64 = 32.0;

pub fn for_settings_format(settings_format: i32) -> i32 {
    if settings_format >= 3 {
        CURRENT
    } else {
        LEGACY_AXIAL
    }
}

pub fn require_supported(mapping: i32) -> Result<i32, RingError> {
    match mapping {
        LEGACY_AXIAL | ANNULAR | ANNULAR_COMPLETE | ANNULAR_COMPLETE_V2 => Ok(mapping),
        _ => Err(RingError::new(format!(
            "unsupported RingWorld terrain-noise mapping {mapping}"
        ))),
    }
}

/// The stable name for logs and the debug screen.
pub fn diagnostic_name(mapping: i32) -> Result<&'static str, RingError> {
    Ok(match require_supported(mapping)? {
        LEGACY_AXIAL => "legacy-axial",
        ANNULAR => "annular-v1",
        ANNULAR_COMPLETE => "annular-complete",
        _ => "annular-complete-v2",
    })
}

/// The smallest noise-plane radius the band (plus its query margin) samples.
pub fn minimum_sampled_radius(geometry: &RingGeometry) -> f64 {
    geometry.radius() + f64::from(geometry.min_width_z()) - f64::from(QUERY_MARGIN_BLOCKS)
}

/// A new world's ring must keep its sampled radius above the minimum.
pub fn require_safe_new_world_geometry(geometry: &RingGeometry) -> Result<(), RingError> {
    let minimum = minimum_sampled_radius(geometry);
    if minimum < MINIMUM_NOISE_RADIUS_BLOCKS {
        return Err(RingError::new(format!(
            "circumference is too small for the selected width's periodic terrain-noise band; \
             minimum sampled radius={minimum:.2}, required={MINIMUM_NOISE_RADIUS_BLOCKS:.2}"
        )));
    }
    Ok(())
}

/// The chunk X a carver started in `source_chunk_x` is seeded by: canonical for the complete
/// mappings, so one cave is the same seen through either seam chart.
pub fn carver_seed_chunk_x(
    geometry: &RingGeometry,
    mapping: i32,
    source_chunk_x: i32,
) -> Result<i32, RingError> {
    require_supported(mapping)?;
    Ok(if mapping >= ANNULAR_COMPLETE {
        source_chunk_x.rem_euclid(geometry.circumference_chunks())
    } else {
        source_chunk_x
    })
}

/// The noise-plane point a column reads under the annular mappings.
pub fn continuous_annular(geometry: &RingGeometry, source_x: f64, source_z: f64) -> [f64; 2] {
    let canonical_x = geometry.wrap_x(source_x);
    let angle = TAU * canonical_x / f64::from(geometry.circumference_blocks());
    let radius = geometry.radius() + source_z;
    [radius * angle.sin(), radius * angle.cos()]
}

/// [`continuous_annular`] at whole block columns, as Horizon's density functions read them (they
/// sample at integer positions). Rounded to the nearest block.
pub fn annular_block_column(geometry: &RingGeometry, x: i32, z: i32) -> [i32; 2] {
    let [nx, nz] = continuous_annular(geometry, f64::from(x), f64::from(z));
    [nx.round() as i32, nz.round() as i32]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn medium() -> RingGeometry {
        RingGeometry::new(256, 16_384).unwrap()
    }

    #[test]
    fn the_mapping_is_periodic_in_x() {
        let g = medium();
        for x in [0, 1, 777, 16_383] {
            for z in [-128, 0, 127] {
                assert_eq!(
                    annular_block_column(&g, x, z),
                    annular_block_column(&g, x + 16_384, z)
                );
                assert_eq!(
                    annular_block_column(&g, x, z),
                    annular_block_column(&g, x - 16_384, z)
                );
            }
        }
    }

    #[test]
    fn neighbouring_columns_stay_neighbours_across_the_seam() {
        let g = medium();
        let [ax, az] = continuous_annular(&g, 16_383.0, 0.0);
        let [bx, bz] = continuous_annular(&g, 0.0, 0.0);
        let step = ((ax - bx).powi(2) + (az - bz).powi(2)).sqrt();
        assert!((step - 1.0).abs() < 1e-3, "{step}");
        // Z moves radially by the same amount.
        let [cx, cz] = continuous_annular(&g, 0.0, 10.0);
        assert!((cz - bz - 10.0).abs() < 1e-9 && cx.abs() < 1e-9);
    }

    #[test]
    fn carvers_seed_from_the_canonical_chunk() {
        let g = medium();
        assert_eq!(carver_seed_chunk_x(&g, CURRENT, -1).unwrap(), 1_023);
        assert_eq!(carver_seed_chunk_x(&g, CURRENT, 1_024).unwrap(), 0);
        assert_eq!(carver_seed_chunk_x(&g, ANNULAR, -1).unwrap(), -1);
        assert!(carver_seed_chunk_x(&g, 9, 0).is_err());
    }

    #[test]
    fn a_small_ring_is_too_tight_for_the_noise_band() {
        // R(1,024) ≈ 163; with a 256-wide band and the margin, the sampled radius drops below 32.
        let tight = RingGeometry::new(256, 1_024).unwrap();
        assert!(require_safe_new_world_geometry(&tight).is_err());
        assert!(require_safe_new_world_geometry(&medium()).is_ok());
        assert_eq!(diagnostic_name(CURRENT).unwrap(), "annular-complete-v2");
        assert_eq!(for_settings_format(2), LEGACY_AXIAL);
    }
}

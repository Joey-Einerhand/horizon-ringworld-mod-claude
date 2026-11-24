// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingGeometry.java.

//! Pure coordinate maths of the ring. Canonical X is the periodic circumference, canonical Z the
//! finite width, and canonical Y points towards the ring's centre (local up). Gameplay gravity stays
//! vanilla −Y; the physical cylinder only exists for rendering.

use super::{RingError, settings};
use std::f64::consts::{PI, TAU};

/// A position or direction in f64.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DVec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl DVec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
    pub fn length_squared(self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }
    pub fn normalize(self) -> Self {
        let length = self.length_squared().sqrt();
        Self::new(self.x / length, self.y / length, self.z / length)
    }
}

/// An axis-aligned box in f64.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DAabb {
    pub min: DVec3,
    pub max: DVec3,
}

/// The ring's dimensions: a band `width_blocks` wide around a circumference of `circumference_blocks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RingGeometry {
    width_blocks: i32,
    circumference_blocks: i32,
}

impl RingGeometry {
    /// The intrinsic surface elevation every settings format uses.
    pub const SURFACE_Y: f64 = 64.0;

    /// Both dimensions must be multiples of 16, at least `MIN_WIDTH` and `MIN_CIRCUMFERENCE`.
    pub fn new(width_blocks: i32, circumference_blocks: i32) -> Result<Self, RingError> {
        if width_blocks < settings::MIN_WIDTH || width_blocks % 16 != 0 {
            return Err(RingError::new("width must be a positive 16-block multiple"));
        }
        if circumference_blocks < settings::MIN_CIRCUMFERENCE || circumference_blocks % 16 != 0 {
            return Err(RingError::new(
                "circumference must be a safe 16-block multiple",
            ));
        }
        Ok(Self {
            width_blocks,
            circumference_blocks,
        })
    }

    pub fn width_blocks(&self) -> i32 {
        self.width_blocks
    }
    pub fn circumference_blocks(&self) -> i32 {
        self.circumference_blocks
    }
    fn c(&self) -> f64 {
        f64::from(self.circumference_blocks)
    }

    pub fn radius(&self) -> f64 {
        self.c() / (2.0 * PI)
    }
    /// The physical diameter of the band at the reference surface.
    pub fn diameter(&self) -> f64 {
        self.radius() * 2.0
    }
    pub fn surface_reference_y(&self) -> f64 {
        Self::SURFACE_Y
    }
    pub fn circumference_chunks(&self) -> i32 {
        self.circumference_blocks / 16
    }
    pub fn width_chunks(&self) -> i32 {
        self.max_chunk_z() - self.min_chunk_z() + 1
    }
    /// The intrinsic Y of the ring's physical centre.
    pub fn physical_center_y(&self) -> f64 {
        self.radius() + self.surface_reference_y()
    }
    /// The physical cylinder radius of an intrinsic horizontal plane.
    pub fn physical_radius_at(&self, intrinsic_y: f64) -> f64 {
        self.physical_center_y() - intrinsic_y
    }
    /// The distance through the centre to the opposite reference surface.
    pub fn opposite_reference_surface_distance(&self, observer_y: f64) -> f64 {
        self.physical_radius_at(observer_y) + self.radius()
    }
    /// A conservative distance to the opposite reference surface at the farther band edge.
    pub fn maximum_reference_surface_distance(&self, observer_y: f64, observer_z: f64) -> f64 {
        let width_delta = (observer_z - f64::from(self.min_width_z()))
            .abs()
            .max((observer_z - (f64::from(self.max_width_z()) + 1.0)).abs());
        self.opposite_reference_surface_distance(observer_y)
            .hypot(width_delta)
    }

    pub fn angle_at(&self, canonical_x: f64) -> f64 {
        TAU * self.wrap_x(canonical_x) / self.c()
    }
    /// `canonical_x` folded into `[0, C)`.
    pub fn wrap_x(&self, canonical_x: f64) -> f64 {
        let result = canonical_x % self.c();
        if result < 0.0 {
            result + self.c()
        } else {
            result
        }
    }
    pub fn wrap_block_x(&self, canonical_x: i32) -> i32 {
        canonical_x.rem_euclid(self.circumference_blocks)
    }
    /// The periodic copy of `canonical_x` nearest `reference_x`.
    pub fn nearest_image_x(&self, canonical_x: f64, reference_x: f64) -> f64 {
        let wrapped = self.wrap_x(canonical_x);
        // Java's Math.rint rounds half to even.
        let image = ((reference_x - wrapped) / self.c()).round_ties_even();
        wrapped + image * self.c()
    }
    /// The next presentation-chart seam strictly ahead while travelling in +X.
    pub fn next_positive_seam_x(&self, presentation_x: f64) -> Result<f64, RingError> {
        if !presentation_x.is_finite() {
            return Err(RingError::new("presentation X must be finite"));
        }
        Ok(((presentation_x / self.c()).floor() + 1.0) * self.c())
    }
    /// Whether a position has left the server's canonical storage range.
    pub fn needs_canonical_wrap(&self, x: f64) -> bool {
        x < 0.0 || x >= self.c()
    }
    /// Inside the band, rims excluded.
    pub fn is_inside_width(&self, canonical_z: f64) -> bool {
        canonical_z >= f64::from(self.min_width_z()) + 1.0
            && canonical_z <= f64::from(self.max_width_z()) - 1.0
    }
    /// The band is centred on Z = 0, vanilla's usual spawn.
    pub fn min_width_z(&self) -> i32 {
        -self.width_blocks / 2
    }
    pub fn max_width_z(&self) -> i32 {
        self.min_width_z() + self.width_blocks - 1
    }
    pub fn min_chunk_z(&self) -> i32 {
        self.min_width_z().div_euclid(16)
    }
    pub fn max_chunk_z(&self) -> i32 {
        self.max_width_z().div_euclid(16)
    }
    /// Chunk rows outside the band.
    pub fn is_exterior_chunk_z(&self, chunk_z: i32) -> bool {
        chunk_z < self.min_chunk_z() || chunk_z > self.max_chunk_z()
    }

    /// The position in physical ring space: X is the lateral width; Y and Z form the ring.
    pub fn to_physical(&self, x: f64, y: f64, z: f64) -> DVec3 {
        let angle = self.angle_at(x);
        let radial = self.physical_radius_at(y);
        DVec3::new(z, radial * angle.cos(), radial * angle.sin())
    }

    /// Ring-space coordinates in the camera's local Minecraft axes.
    pub fn to_camera_local(&self, position: DVec3, camera: DVec3) -> DVec3 {
        let delta = self.tangent_frame_angle(camera.x, position.x);
        let position_radius = self.physical_radius_at(position.y);
        let camera_radius = self.physical_radius_at(camera.y);
        DVec3::new(
            position_radius * delta.sin(),
            camera_radius - position_radius * delta.cos(),
            position.z - camera.z,
        )
    }

    /// The ring's physical centre in the camera's local axes.
    pub fn ring_center_in_camera_frame(&self, camera: DVec3) -> DVec3 {
        self.to_camera_local(DVec3::new(camera.x, self.physical_center_y(), 0.0), camera)
    }

    /// The unit direction from the camera to the ring's centre.
    pub fn direction_to_ring_center(&self, camera: DVec3) -> DVec3 {
        let center = self.ring_center_in_camera_frame(camera);
        if center.length_squared() < 1.0e-12 {
            DVec3::new(0.0, 1.0, 0.0)
        } else {
            center.normalize()
        }
    }

    /// Conservative camera-local bounds of a canonical box once bent onto the ring: the box's
    /// endpoints plus every sine/cosine extremum between them.
    pub fn to_camera_local_bounds(&self, bounds: DAabb, camera: DVec3) -> DAabb {
        let start = self.tangent_frame_angle(camera.x, bounds.min.x);
        let end = start + TAU * (bounds.max.x - bounds.min.x) / self.c();
        let (min_angle, max_angle) = (start.min(end), start.max(end));
        let camera_radius = self.physical_radius_at(camera.y);
        let quarter = PI / 2.0;
        // Java's (int) cast truncates towards zero; ceil/floor already give whole numbers.
        let first = (min_angle / quarter).ceil() as i32;
        let last = (max_angle / quarter).floor() as i32;
        let samples = 2 + (last - first + 1).max(0);
        let (mut lo_x, mut lo_y) = (f64::INFINITY, f64::INFINITY);
        let (mut hi_x, mut hi_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for sample in 0..samples {
            let angle = match sample {
                0 => start,
                1 => end,
                _ => f64::from(first + sample - 2) * quarter,
            };
            for y in [bounds.min.y, bounds.max.y] {
                let radius = self.physical_radius_at(y);
                let local_x = radius * angle.sin();
                let local_y = camera_radius - radius * angle.cos();
                lo_x = lo_x.min(local_x);
                hi_x = hi_x.max(local_x);
                lo_y = lo_y.min(local_y);
                hi_y = hi_y.max(local_y);
            }
        }
        DAabb {
            min: DVec3::new(lo_x, lo_y, bounds.min.z - camera.z),
            max: DVec3::new(hi_x, hi_y, bounds.max.z - camera.z),
        }
    }

    /// The rotation about the camera's local Z that turns its upright frame into the tangent frame
    /// at `position_x`, by the shortest periodic delta.
    pub fn tangent_frame_angle(&self, camera_x: f64, position_x: f64) -> f64 {
        TAU * self.shortest_circumference_delta(camera_x, position_x) / self.c()
    }

    /// The physical outward direction, for renderers. Gameplay gravity stays vanilla −Y.
    pub fn gravity_at(&self, canonical_x: f64) -> DVec3 {
        let angle = self.angle_at(canonical_x);
        DVec3::new(0.0, angle.cos(), angle.sin())
    }

    /// The shortest signed X distance from `from_x` to `to_x` around the ring.
    pub fn shortest_circumference_delta(&self, from_x: f64, to_x: f64) -> f64 {
        let mut delta = self.wrap_x(to_x) - self.wrap_x(from_x);
        if delta > self.c() / 2.0 {
            delta -= self.c();
        }
        if delta < -self.c() / 2.0 {
            delta += self.c();
        }
        delta
    }

    /// An axis-aligned reach test whose X uses the nearest periodic image.
    #[allow(clippy::too_many_arguments)]
    pub fn is_within_periodic_box(
        &self,
        source: DVec3,
        target: DVec3,
        max_x: f64,
        max_y: f64,
        max_z: f64,
    ) -> bool {
        self.shortest_circumference_delta(source.x, target.x).abs() <= max_x
            && (source.y - target.y).abs() <= max_y
            && (source.z - target.z).abs() <= max_z
    }

    /// The angular width of the opposite band seen from width coordinate `camera_z`.
    pub fn opposite_angular_width_radians(&self, camera_z: f64) -> f64 {
        let distance = self.radius() * 2.0;
        let lower = (f64::from(self.min_width_z()) - camera_z).atan2(distance);
        let upper = (f64::from(self.max_width_z()) + 1.0 - camera_z).atan2(distance);
        upper - lower
    }
    pub fn opposite_angular_width_degrees(&self, camera_z: f64) -> f64 {
        self.opposite_angular_width_radians(camera_z).to_degrees()
    }

    /// The camera pitch to look from one intrinsic pose towards another once both are on the
    /// cylinder. Negative pitch looks up.
    pub fn pitch_degrees_to_intrinsic(
        &self,
        observer_y: f64,
        target_y: f64,
        circumference_delta: f64,
        width_delta: f64,
    ) -> f64 {
        let delta = self.shortest_circumference_delta(0.0, circumference_delta);
        let angle = TAU * delta / self.c();
        let observer_radius = self.physical_radius_at(observer_y);
        let target_radius = self.physical_radius_at(target_y);
        let tangent = target_radius * angle.sin();
        let vertical = observer_radius - target_radius * angle.cos();
        let horizontal = tangent.hypot(width_delta);
        -vertical.atan2(horizontal).to_degrees()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn medium() -> RingGeometry {
        RingGeometry::new(256, 16_384).unwrap()
    }
    fn close(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn dimensions_must_be_aligned_and_large_enough() {
        assert!(RingGeometry::new(256, 16_384).is_ok());
        assert!(RingGeometry::new(250, 16_384).is_err());
        assert!(RingGeometry::new(112, 16_384).is_err());
        assert!(RingGeometry::new(256, 1_008).is_err());
        assert!(RingGeometry::new(256, 16_390).is_err());
    }

    #[test]
    fn radius_and_band_match_ringworlds_numbers() {
        let g = medium();
        assert!(close(g.radius(), 2_607.594, 1e-3), "{}", g.radius());
        assert!(close(
            RingGeometry::new(128, 2_048).unwrap().radius(),
            325.949,
            1e-3
        ));
        assert_eq!((g.min_width_z(), g.max_width_z()), (-128, 127));
        assert_eq!(
            (g.min_chunk_z(), g.max_chunk_z(), g.width_chunks()),
            (-8, 7, 16)
        );
        assert_eq!(g.circumference_chunks(), 1_024);
        assert!(g.is_exterior_chunk_z(-9) && g.is_exterior_chunk_z(8) && !g.is_exterior_chunk_z(0));
        assert!(
            g.is_inside_width(-127.0) && !g.is_inside_width(-128.0) && !g.is_inside_width(127.0)
        );
    }

    #[test]
    fn x_wraps_and_finds_the_nearest_image() {
        let g = medium();
        assert_eq!(g.wrap_x(-1.0), 16_383.0);
        assert_eq!(g.wrap_x(16_384.0 + 5.5), 5.5);
        assert_eq!(g.wrap_block_x(-1), 16_383);
        assert_eq!(g.nearest_image_x(10.0, 16_380.0), 16_394.0);
        assert_eq!(g.nearest_image_x(16_380.0, 10.0), -4.0);
        assert_eq!(g.shortest_circumference_delta(16_380.0, 4.0), 8.0);
        assert_eq!(g.shortest_circumference_delta(4.0, 16_380.0), -8.0);
        assert!(
            g.needs_canonical_wrap(-0.5)
                && g.needs_canonical_wrap(16_384.0)
                && !g.needs_canonical_wrap(0.0)
        );
        assert_eq!(g.next_positive_seam_x(100.0).unwrap(), 16_384.0);
        assert_eq!(g.next_positive_seam_x(-1.0).unwrap(), 0.0);
        assert!(g.next_positive_seam_x(f64::NAN).is_err());
    }

    #[test]
    fn the_far_side_of_the_ring_is_overhead() {
        let g = medium();
        let camera = DVec3::new(0.0, RingGeometry::SURFACE_Y, 0.0);
        // Half a lap away at the same height: straight up by the diameter.
        let opposite = g.to_camera_local(DVec3::new(8_192.0, RingGeometry::SURFACE_Y, 0.0), camera);
        assert!(
            close(opposite.y, g.diameter(), 1e-6) && close(opposite.x, 0.0, 1e-6),
            "{opposite:?}"
        );
        // The centre is half a diameter up.
        let up = g.direction_to_ring_center(camera);
        assert!(close(up.y, 1.0, 1e-9));
        assert!(close(
            g.ring_center_in_camera_frame(camera).y,
            g.radius(),
            1e-6
        ));
    }

    #[test]
    fn bent_bounds_hold_every_bent_point() {
        let g = medium();
        let camera = DVec3::new(100.0, 70.0, 3.0);
        let bounds = DAabb {
            min: DVec3::new(1_000.0, -64.0, -20.0),
            max: DVec3::new(9_500.0, 320.0, 40.0),
        };
        let bent = g.to_camera_local_bounds(bounds, camera);
        for i in 0..=200 {
            for y in [-64.0, 0.0, 128.0, 320.0] {
                let x = 1_000.0 + 8_500.0 * f64::from(i) / 200.0;
                let p = g.to_camera_local(DVec3::new(x, y, -20.0), camera);
                assert!(
                    p.x >= bent.min.x - 1e-6 && p.x <= bent.max.x + 1e-6,
                    "x {x} {y}"
                );
                assert!(
                    p.y >= bent.min.y - 1e-6 && p.y <= bent.max.y + 1e-6,
                    "y {x} {y}"
                );
            }
        }
        assert_eq!((bent.min.z, bent.max.z), (-23.0, 37.0));
    }

    #[test]
    fn looking_at_the_opposite_side_means_looking_straight_up() {
        let g = medium();
        let pitch = g.pitch_degrees_to_intrinsic(64.0, 64.0, 8_192.0, 0.0);
        assert!(close(pitch, -90.0, 1e-9), "{pitch}");
        // Something level and nearby is straight ahead.
        assert!(close(
            g.pitch_degrees_to_intrinsic(64.0, 64.0, 0.001, 0.0),
            0.0,
            1e-3
        ));
        let width = g.opposite_angular_width_degrees(0.0);
        assert!(
            close(
                width,
                (2.0 * (128.0f64).atan2(g.diameter())).to_degrees(),
                1e-2
            ),
            "{width}"
        );
    }

    #[test]
    fn periodic_reach_crosses_the_seam() {
        let g = medium();
        let a = DVec3::new(16_383.0, 64.0, 0.0);
        let b = DVec3::new(2.0, 65.0, 1.0);
        assert!(g.is_within_periodic_box(a, b, 4.0, 2.0, 2.0));
        assert!(!g.is_within_periodic_box(a, DVec3::new(8_000.0, 64.0, 0.0), 4.0, 2.0, 2.0));
    }
}

// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported from RingWorld by Delaser (https://github.com/Delaser/RingWorld),
// src/main/java/dev/ringworld/world/RingMonumentPlacement.java.

//! The bounded candidate order for an opt-in ocean monument. Biome validation is the caller's.

use super::RingGeometry;

pub const MAX_CANDIDATES: usize = 512;
/// Vanilla checks surrounding biomes in this radius.
pub const SURROUNDING_BIOME_RADIUS_BLOCKS: i32 = 29;
/// A conservative envelope for a whole monument and its terrain, the 29-block start offset included.
pub const FOOTPRINT_MARGIN_BLOCKS: i32 = 64;
const SEED_SALT: i64 = 0x4D4F_4E55_4D45_4E54;

/// A candidate start chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Candidate {
    pub chunk_x: i32,
    pub chunk_z: i32,
}

/// What [`find_candidate`] found and how far it looked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub candidate: Option<Candidate>,
    pub checked_candidates: usize,
    pub search_bound_reached: bool,
}

#[derive(Clone, Copy)]
struct Bounds {
    min_chunk_x: i32,
    max_chunk_x: i32,
    min_chunk_z: i32,
    max_chunk_z: i32,
}

impl Bounds {
    fn of(geometry: &RingGeometry) -> Self {
        let divide_ceil = |value: i32, divisor: i32| -(-value).div_euclid(divisor);
        Self {
            min_chunk_x: divide_ceil(FOOTPRINT_MARGIN_BLOCKS, 16),
            max_chunk_x: (geometry.circumference_blocks() - 1 - FOOTPRINT_MARGIN_BLOCKS - 15)
                .div_euclid(16),
            min_chunk_z: divide_ceil(geometry.min_width_z() + FOOTPRINT_MARGIN_BLOCKS, 16),
            max_chunk_z: (geometry.max_width_z() - FOOTPRINT_MARGIN_BLOCKS - 15).div_euclid(16),
        }
    }
    fn has_candidates(self) -> bool {
        self.max_chunk_x >= self.min_chunk_x && self.max_chunk_z >= self.min_chunk_z
    }
}

/// Whether the band has a canonical chunk that keeps a monument clear of both rims and the seam.
pub fn has_candidate_space(geometry: &RingGeometry) -> bool {
    Bounds::of(geometry).has_candidates()
}

pub fn is_conservatively_in_bounds(candidate: Candidate, geometry: &RingGeometry) -> bool {
    let b = Bounds::of(geometry);
    (b.min_chunk_x..=b.max_chunk_x).contains(&candidate.chunk_x)
        && (b.min_chunk_z..=b.max_chunk_z).contains(&candidate.chunk_z)
}

/// A bounded, seed-derived walk over the in-band chunks: the first one `valid` accepts.
pub fn find_candidate(
    world_seed: i64,
    geometry: &RingGeometry,
    mut valid: impl FnMut(Candidate) -> bool,
) -> SearchResult {
    let b = Bounds::of(geometry);
    let width = i64::from((b.max_chunk_x - b.min_chunk_x + 1).max(0));
    let height = i64::from((b.max_chunk_z - b.min_chunk_z + 1).max(0));
    let total = width * height;
    let checked = total.min(MAX_CANDIDATES as i64) as usize;
    if checked == 0 {
        return SearchResult {
            candidate: None,
            checked_candidates: 0,
            search_bound_reached: false,
        };
    }
    let start = mix64(world_seed ^ SEED_SALT).rem_euclid(total);
    let step = coprime_step(mix64(world_seed.wrapping_add(SEED_SALT)), total);
    let bound_reached = (checked as i64) < total;
    for index in 0..checked {
        let ordinal = start
            .wrapping_add(step.wrapping_mul(index as i64))
            .rem_euclid(total);
        let candidate = Candidate {
            chunk_x: b.min_chunk_x + (ordinal % width) as i32,
            chunk_z: b.min_chunk_z + (ordinal / width) as i32,
        };
        if valid(candidate) {
            return SearchResult {
                candidate: Some(candidate),
                checked_candidates: index + 1,
                search_bound_reached: bound_reached,
            };
        }
    }
    SearchResult {
        candidate: None,
        checked_candidates: checked,
        search_bound_reached: bound_reached,
    }
}

fn coprime_step(mixed: i64, modulo: i64) -> i64 {
    if modulo <= 1 {
        return 1;
    }
    let mut step = mixed.rem_euclid(modulo - 1) + 1;
    while gcd(step, modulo) != 1 {
        step = if step == modulo - 1 { 1 } else { step + 1 };
    }
    step
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Java's `mix64` (SplitMix64's finaliser), with Java's wrapping `long` arithmetic and `>>>`.
fn mix64(value: i64) -> i64 {
    let mut v = value as u64;
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (v ^ (v >> 31)) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_band_has_no_room_for_a_monument() {
        assert!(!has_candidate_space(
            &RingGeometry::new(128, 2_048).unwrap()
        ));
        assert!(has_candidate_space(
            &RingGeometry::new(256, 16_384).unwrap()
        ));
    }

    #[test]
    fn the_walk_is_deterministic_in_bounds_and_bounded() {
        let g = RingGeometry::new(256, 16_384).unwrap();
        let mut seen = Vec::new();
        let r = find_candidate(12345, &g, |c| {
            seen.push(c);
            false
        });
        assert_eq!(r.checked_candidates, MAX_CANDIDATES);
        assert!(r.search_bound_reached && r.candidate.is_none());
        assert!(seen.iter().all(|c| is_conservatively_in_bounds(*c, &g)));
        let distinct: std::collections::HashSet<_> = seen.iter().collect();
        assert_eq!(distinct.len(), seen.len(), "a coprime step never repeats");
        let again = find_candidate(12345, &g, |c| c == seen[10]);
        assert_eq!(
            (again.candidate, again.checked_candidates),
            (Some(seen[10]), 11)
        );
    }

    #[test]
    fn mix64_matches_splitmix_finaliser() {
        // SplitMix64's finaliser of 0 is 0; of 1 a well-known value.
        assert_eq!(mix64(0), 0);
        assert_eq!(mix64(1) as u64, 0x5692_161d_100b_05e5);
    }
}

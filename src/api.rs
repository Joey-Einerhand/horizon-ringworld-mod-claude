//! For companion mods: what this mod knows of the ring, and markers on the atlas. A mod that lists
//! `ringworld` under `[dependencies]` in its `horizon-mod.toml` calls these as
//! `ringworld::api::…`. Only this module is meant for other mods; the rest changes freely.
//!
//! X always wraps: any lap's X may be passed in, and what comes back is in `0..circumference`.
//! Functions with `client` in their name are for the client's thread, the others for the server's.

use crate::atlas::{found, icons::Style, link, map, markers, server};
use crate::state::{self, World};
use crate::structures::{self, Start, State};
use mod_api::{PlayerRef, ServerHost};

/// A ring's measures, in blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ring {
    pub circumference: i32,
    /// First and last Z of the band, its walls included.
    pub band: [i32; 2],
    /// First and last Z between the walls.
    pub interior: [i32; 2],
    /// The first Y above the walls.
    pub wall_top: i32,
}

impl Ring {
    pub fn wrap_x(&self, x: i32) -> i32 {
        x.rem_euclid(self.circumference)
    }

    /// The step along X from `from` to `to` the short way round.
    pub fn short_way(&self, from: f64, to: f64) -> f64 {
        structures::short_way(to - from, self.circumference)
    }

    /// The X naming the same place as `x` in the lap of someone at `from`.
    pub fn in_lap_of(&self, from: f64, x: i32) -> i32 {
        structures::in_lap_of(from, x, self.circumference)
    }
}

/// The open world's ring, where the world runs (single player, a LAN host, a server). `None`: the
/// Overworld isn't a ring, or no world is open.
pub fn ring() -> Option<Ring> {
    let World::Ring(r) = state::world() else { return None };
    Some(Ring {
        circumference: r.circumference,
        band: [r.min_z(), r.max_z()],
        interior: r.interior(),
        wall_top: r.wall_top(),
    })
}

/// The ring this client is on, as its server told it: a moment after joining.
pub fn client_ring() -> Option<Ring> {
    map::ring().map(|r| {
        let (min, max, wall) = (r.min_z as i32, r.max_z as i32, r.thickness as i32);
        Ring {
            circumference: r.circumference as i32,
            band: [min, max],
            interior: [min + wall, max - wall],
            wall_top: r.wall_top as i32,
        }
    })
}

/// A biome's stretch of the ring. Borders wander by some blocks; around `centre` the biome fills the
/// whole band.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub biome: String,
    /// A cave biome under the segment's middle, if any.
    pub cave: Option<String>,
    /// Its first X.
    pub start: i32,
    pub len: i32,
    /// Blocks each way from `centre` that are this biome for certain.
    pub sure: i32,
}

impl Segment {
    /// The X of its middle (before wrapping).
    pub fn centre(&self) -> i32 {
        self.start + self.len / 2
    }

    fn of(s: &crate::belt::Segment) -> Self {
        Self {
            biome: s.biome.clone(),
            cave: s.cave.clone(),
            start: s.start,
            len: s.len,
            sure: s.core_half(),
        }
    }
}

/// The ring's guaranteed biomes, in order round it. Empty when the world isn't a ring.
pub fn biome_segments() -> Vec<Segment> {
    if ring().is_none() {
        return Vec::new();
    }
    crate::belt::current().map_or_else(Vec::new, |(belt, _)| belt.segments.iter().map(Segment::of).collect())
}

/// A structure start the index knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Structure {
    pub id: String,
    /// The chunk it starts in.
    pub chunk: [i32; 2],
    /// X and Z of its middle.
    pub centre: [i32; 2],
    /// First and last block, once its chunks have been loaded.
    pub bounds: Option<[[i32; 3]; 2]>,
    /// The planner put it there, rather than chance.
    pub planned: bool,
    /// The game says it is there. False: planned, and not asked about yet.
    pub confirmed: bool,
}

impl Structure {
    fn of(s: Start) -> Self {
        Self {
            centre: s.centre(),
            confirmed: s.state == State::Present,
            id: s.id,
            chunk: s.chunk,
            bounds: s.bounds,
            planned: s.planned,
        }
    }
}

/// Whether structures `id` lie under the ground, out of sight.
pub fn is_buried(id: &str) -> bool {
    crate::create::catalog::buried(id)
}

/// The structures known within `radius` blocks of `pos`, nearest first: those planned, and those in
/// chunks the world has generated or that were surveyed.
pub fn structures_near(pos: [f64; 3], radius: f64) -> Vec<Structure> {
    structures::near(pos, radius).into_iter().map(Structure::of).collect()
}

/// Has the index ask the game which structures start within `radius` blocks of `pos`, loaded or not.
/// It takes some ticks: they are in `structures_near` once `survey_done`. A chunk is asked about once
/// a session, so asking again costs nothing. `radius` counts for at most 256.
pub fn survey(pos: [f64; 3], radius: f64) {
    if let Some(ring) = ring() {
        structures::survey(&ring.chunks_near(pos, radius.min(256.0)));
    }
}

/// Whether nothing asked for by `survey` is still waiting.
pub fn survey_done() -> bool {
    structures::survey_done()
}

impl Ring {
    /// The chunks in the band with a corner within `radius` blocks of `pos`, at their stored X.
    fn chunks_near(&self, pos: [f64; 3], radius: f64) -> Vec<[i32; 2]> {
        let to = |v: f64| (v / 16.0).floor() as i32;
        let around = self.circumference / 16;
        let mut out = std::collections::BTreeSet::new();
        for x in to(pos[0] - radius)..=to(pos[0] + radius) {
            for z in to(pos[2] - radius)..=to(pos[2] + radius) {
                let gap = |v: f64, c: i32| (f64::from(c * 16) - v).max(v - f64::from(c * 16 + 16)).max(0.0);
                let inside = z * 16 + 15 >= self.interior[0] && z * 16 <= self.interior[1];
                if inside && gap(pos[0], x).hypot(gap(pos[2], z)) <= radius {
                    out.insert([x.rem_euclid(around), z]);
                }
            }
        }
        out.into_iter().collect()
    }
}

/// Marks a structure of `structures_near` on the player's atlas (and their link group's), as when
/// they come near it: the same marker, so it is there once. True when it is new to them.
pub fn mark_structure(host: &mut dyn ServerHost, player: PlayerRef, structure: &Structure) -> bool {
    let World::Ring(ring) = state::world() else { return false };
    let Some(start) = structures::known(&structure.id, structure.chunk) else { return false };
    put(host, player, found::marker(&start, &ring))
}

/// A mod's own marker. Players can't rename or remove it.
#[derive(Clone, Copy, Debug)]
pub struct Marker<'a> {
    /// What it is told by: `yourmod:something`, one per place. Adding the same key again moves and
    /// renames the marker.
    pub key: &'a str,
    /// At most 32 characters are kept.
    pub name: &'a str,
    pub pos: [i32; 3],
    /// `dot`, `house`, `pickaxe`, `sword`, `chest`, `portal`, `crop`, `skull`, `star` or `flag`.
    pub icon: &'a str,
    /// A dye colour: `cyan`, `light_blue`…
    pub colour: &'a str,
}

/// Puts a marker on the player's atlas (and their link group's). True when it is new or changed.
pub fn add_marker(host: &mut dyn ServerHost, player: PlayerRef, marker: Marker<'_>) -> bool {
    let Some(ring) = ring() else { return false };
    put(host, player, own_marker(&ring, marker))
}

/// Takes a mod's marker off the player's atlas (and their link group's). True when it was there.
pub fn remove_marker(host: &mut dyn ServerHost, player: PlayerRef, key: &str) -> bool {
    let edit = markers::Edit::Remove(key_id(key));
    let changed = server::edit(host, player, &edit);
    link::spread(host, player, &edit);
    changed
}

fn put(host: &mut dyn ServerHost, player: PlayerRef, marker: markers::Marker) -> bool {
    let edit = markers::Edit::Put(marker);
    let changed = server::edit(host, player, &edit);
    if changed {
        link::spread(host, player, &edit);
    }
    changed
}

fn own_marker(ring: &Ring, m: Marker<'_>) -> markers::Marker {
    markers::Marker {
        id: key_id(m.key),
        name: markers::clean_name(m.name),
        pos: [ring.wrap_x(m.pos[0]), m.pos[1], m.pos[2]],
        auto: true,
        style: Style::parse(Some(m.icon), Some(m.colour)),
    }
}

/// The marker id of a key: negative, as every marker's that isn't a player's own.
fn key_id(key: &str) -> i64 {
    found::hashed_id(key.bytes())
}

/// The height of the ground (or water) at `x`, `z` as this client's atlas has it, in cells of 8
/// blocks. `None` until that part of the map arrived, or outside the band.
pub fn client_ground(x: f64, z: f64) -> Option<f64> {
    map::ground(x as f32, z as f32).map(f64::from)
}

/// Where a point drawn at `drawn` (from a camera at `camera`, without the bend) is in the world:
/// what a straight line of sight really passes through. The X may be on another lap. `None`: not on a
/// ring, or the camera is above the ring's axis.
pub fn client_unbend(camera: [f64; 3], drawn: [f64; 3]) -> Option<[f64; 3]> {
    let (radius, eye) = crate::generator::ring_warp(camera[1])?;
    let q = [0, 1, 2].map(|k| (drawn[k] - camera[k]) as f32);
    let p = crate::warp::unpoint(crate::warp::params(radius, eye), q);
    Some([0, 1, 2].map(|k| camera[k] + f64::from(p[k])))
}

/// Where the world's point `at` is drawn: `client_unbend`'s inverse.
pub fn client_bend(camera: [f64; 3], at: [f64; 3]) -> Option<[f64; 3]> {
    let (radius, eye) = crate::generator::ring_warp(camera[1])?;
    let p = [0, 1, 2].map(|k| (at[k] - camera[k]) as f32);
    let q = crate::warp::point(crate::warp::params(radius, eye), p);
    Some([0, 1, 2].map(|k| camera[k] + f64::from(q[k])))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RING: Ring = Ring { circumference: 8192, band: [-96, 95], interior: [-74, 73], wall_top: 149 };

    #[test]
    fn the_short_way_crosses_the_seam() {
        assert_eq!(RING.short_way(8190.0, 10.0), 12.0);
        assert_eq!(RING.short_way(10.0, 8190.0), -12.0);
        assert_eq!(RING.in_lap_of(8190.0, 10), 8202);
        assert_eq!(RING.wrap_x(-1), 8191);
    }

    #[test]
    fn a_survey_covers_its_circle_across_the_seam_and_not_the_walls() {
        let chunks = RING.chunks_near([4.0, 64.0, 0.0], 40.0);
        assert!(chunks.contains(&[0, 0]) && chunks.contains(&[510, 0]) && chunks.contains(&[2, 0]));
        assert!(!chunks.contains(&[3, 0]) && !chunks.contains(&[2, 2]));
        let wide = RING.chunks_near([4000.0, 64.0, 0.0], 256.0);
        assert!(wide.iter().all(|c| c[1] >= -5 && c[1] <= 4), "{wide:?}");
    }

    #[test]
    fn a_mods_marker_is_told_by_its_key_and_is_not_the_players() {
        let of = |key: &'static str, name| {
            own_marker(&RING, Marker { key, name, pos: [-5, 70, 3], icon: "portal", colour: "cyan" })
        };
        let (a, b) = (of("pads:1", "Desert"), of("pads:1", "Renamed"));
        assert_eq!(a.id, b.id);
        assert_ne!(a.id, of("pads:2", "Desert").id);
        assert!(a.id < 0 && a.auto);
        assert_eq!((a.pos, a.style.icon.name(), a.style.colour.name()), ([8187, 70, 3], "portal", "cyan"));
        // Added again under its key, it is moved and renamed, not doubled.
        let mut atlas = markers::Atlas::default();
        assert!(atlas.apply(&markers::Edit::Put(a.clone())));
        assert!(!atlas.apply(&markers::Edit::Put(a)));
        assert!(atlas.apply(&markers::Edit::Put(b)));
        assert_eq!(atlas.markers.len(), 1);
        assert_eq!(atlas.markers[0].name, "Renamed");
    }

    #[test]
    fn segments_tell_their_sure_middle() {
        let s = crate::belt::Segment {
            biome: "minecraft:desert".into(),
            cave: None,
            start: 8000,
            len: 400,
            point: [0.0; 5],
            spread: [0.0; 5],
        };
        let s = Segment::of(&s);
        assert_eq!(s.centre(), 8200);
        assert!(s.sure > 0 && s.sure <= 200);
    }
}

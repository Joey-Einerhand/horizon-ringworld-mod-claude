//! Each player's own view of the ring: the lap of the world nearest them.
//!
//! The Overworld is stored once, at `0 <= x < C` (the game's chunk alias), and players and mobs stay
//! wherever they walked. A client knows nothing of that: it sees an endless flat level. So every place
//! the server names to a player is moved by whole laps to the copy nearest that player
//! (`src/mixins/clientbound_rewriter.rs`, on the connection's network thread), and the chunks, blocks
//! and entities around them meet without a seam.
//!
//! The server measures plain X between players, so players near each other have to be on one lap there:
//! who comes near another from a different lap is moved to theirs, and who is near nobody to the first,
//! where the blocks are stored ([`folds`], `src/laps_native.rs`). Their client never hears of it. Its X
//! goes on as it was, and what it names is moved to the server's lap as it arrives ([`shift_near`]).

use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicBool, AtomicI32, Ordering},
};

/// Where one connection's player is, as its network thread needs it.
#[derive(Debug, Default)]
pub struct Viewer {
    /// The player's block X as their client counts it.
    x: AtomicI32,
    /// Whether the level they are in is the ring.
    on_ring: AtomicBool,
    /// Whether the client has been put somewhere since it entered the level.
    placed: AtomicBool,
    /// Moves not to tell the client of: see [`hush`].
    hushed: Mutex<Vec<Hushed>>,
}

/// A move to another lap in a vehicle, by where it takes the player on the server.
#[derive(Clone, Copy, Debug)]
struct Hushed {
    /// The vehicle, or `None` for the player in it.
    vehicle: Option<i32>,
    x: f64,
}

/// The viewer of each connected player, by UUID.
static VIEWERS: RwLock<BTreeMap<u128, Arc<Viewer>>> = RwLock::new(BTreeMap::new());

/// A viewer for a connection entering play, in place of an earlier connection's.
pub fn connect(uuid: u128) -> Arc<Viewer> {
    let viewer = Arc::new(Viewer::default());
    VIEWERS.write().unwrap_or_else(|e| e.into_inner()).insert(uuid, viewer.clone());
    viewer
}

/// The server has player `uuid` at `x` of the ring's level, on whatever lap. Not while their client is still
/// to hear of a teleport.
pub fn follow(uuid: u128, x: f64, circumference: i32) {
    if let Some(viewer) = VIEWERS.read().unwrap_or_else(|e| e.into_inner()).get(&uuid) {
        viewer.follow(x, circumference);
    }
}

/// Whether the client of player `uuid`, whom the server has at `x` of the ring's level, counts X on another lap.
pub fn other_lap(uuid: u128, x: f64, circumference: i32) -> bool {
    VIEWERS.read().unwrap_or_else(|e| e.into_inner()).get(&uuid).is_some_and(|viewer| {
        shift_near(x, f64::from(viewer.x.load(Ordering::Relaxed)), circumference) != 0
    })
}

/// The X the client of player `uuid` counts for the place where the server has them, `x` of the ring's level.
pub fn client_x(uuid: u128, x: f64, circumference: i32) -> f64 {
    let viewers = VIEWERS.read().unwrap_or_else(|e| e.into_inner());
    viewers.get(&uuid).map_or(x, |viewer| {
        x + f64::from(shift_near(x, f64::from(viewer.x.load(Ordering::Relaxed)), circumference))
    })
}

/// Player `uuid` is about to be moved to `x` of the ring's level with `vehicle`, by whole laps. The game tells their
/// client of both, as of any teleport, which would stop a boat under way; it stays where it is, so those two packets
/// are dropped.
pub fn hush(uuid: u128, vehicle: i32, x: f64) {
    if let Some(viewer) = VIEWERS.read().unwrap_or_else(|e| e.into_inner()).get(&uuid) {
        *viewer.hushed.lock().unwrap_or_else(|e| e.into_inner()) =
            [Some(vehicle), None].map(|vehicle| Hushed { vehicle, x }).to_vec();
    }
}

/// The world closed: nobody is connected to it any more.
pub fn clear() {
    VIEWERS.write().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The blocks (whole laps) that take `x` nearest `to`.
pub fn shift_near(x: f64, to: f64, circumference: i32) -> i32 {
    let c = f64::from(circumference);
    (((to - x) / c).round() * c) as i32
}

/// A teleport that ends this near where it began, laps aside, is the same place to the player: a correction, a
/// move to another player's lap, or `/tp` a lap on. Their client stays where it is. One further than this
/// puts them at the X it names.
fn same_place(circumference: i32) -> f64 {
    f64::from((circumference / 8).min(128))
}

impl Viewer {
    /// The player's client is told it is in a level now (login, respawn): the ring's or another.
    pub fn enter(&self, on_ring: bool) {
        self.placed.store(false, Ordering::Relaxed);
        self.on_ring.store(on_ring, Ordering::Relaxed);
    }
    fn follow(&self, x: f64, circumference: i32) {
        let own = self.x.load(Ordering::Relaxed);
        let x = x + f64::from(shift_near(x, f64::from(own), circumference));
        self.x.store(x.floor() as i32, Ordering::Relaxed);
    }
    /// The server puts the player at `x`: where their client is to be told it is.
    pub fn arrive(&self, x: f64, circumference: Option<i32>) -> f64 {
        let own = f64::from(self.x.load(Ordering::Relaxed));
        let placed = self.placed.swap(true, Ordering::Relaxed);
        let mut to = x;
        if let Some(c) = circumference.filter(|&c| c > 0 && placed && self.on_ring.load(Ordering::Relaxed)) {
            let near = x + f64::from(shift_near(x, own, c));
            if (near - own).abs() <= same_place(c) {
                to = near;
            }
        }
        self.x.store(to.floor() as i32, Ordering::Relaxed);
        to
    }
    /// Whether the client is not to hear that `vehicle` (`None`: the player) was put at `x`: once for each [`hush`].
    pub fn hushed(&self, vehicle: Option<i32>, x: f64) -> bool {
        // A rider sits a little off their vehicle's middle.
        let near = if vehicle.is_some() { 8.0 } else { 0.5 };
        let mut hushed = self.hushed.lock().unwrap_or_else(|e| e.into_inner());
        let found = hushed.iter().position(|h| h.vehicle == vehicle && (h.x - x).abs() <= near);
        found.map(|i| hushed.remove(i)).is_some()
    }
    /// How places are moved for this player now, on a ring `circumference` blocks round; `None`
    /// while they are elsewhere.
    pub fn lap(&self, circumference: i32) -> Option<Lap> {
        (circumference > 0 && self.on_ring.load(Ordering::Relaxed))
            .then(|| Lap { circumference, x: self.x.load(Ordering::Relaxed) })
    }
}

/// A player as [`folds`] sees them.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub uuid: u128,
    pub x: f64,
    /// They can't be moved now (asleep, fishing, a container open, a teleport under way): others come to them.
    pub fixed: bool,
}

/// How near two players come, the short way round, before they share a lap: past everything the server
/// measures between them (a mob's sight, the tracking of a player), and never so far that two ways round
/// the ring compete.
fn together(circumference: i32) -> f64 {
    f64::from((circumference / 4).min(320))
}

/// How far past the seam a player keeps counting on before they are back on the first lap: a step or two to and
/// fro over it moves nobody.
const PAST_THE_SEAM: f64 = 16.0;

/// The players to move to another lap, by their place in `players`, and by how many blocks (whole laps):
/// whoever comes near another counts X on that other's lap from then on, and who is near nobody on the first,
/// where the blocks are stored. Who can't move goes first, then the lower UUID, so the same players meeting
/// always settle the same way.
pub fn folds(players: &[Stand], circumference: i32) -> Vec<(usize, i32)> {
    let c = f64::from(circumference);
    let mut order: Vec<usize> = (0..players.len()).collect();
    order.sort_by_key(|&i| (!players[i].fixed, players[i].uuid));
    let mut placed: Vec<f64> = Vec::new();
    let mut moves = Vec::new();
    for i in order {
        let p = players[i];
        let nearest = placed
            .iter()
            .map(|&q| (shift_near(p.x, q, circumference), q))
            .map(|(s, q)| (s, (p.x + f64::from(s) - q).abs()))
            // Of two as near, the one whose lap they are on.
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.abs().cmp(&b.0.abs())));
        let shift = match nearest {
            Some((s, apart)) if !p.fixed && s != 0 && apart <= together(circumference).min(c / 2.0) => s,
            Some((_, apart)) if apart <= together(circumference) => 0,
            _ if p.fixed || (-PAST_THE_SEAM..c + PAST_THE_SEAM).contains(&p.x) => 0,
            _ => -(p.x.div_euclid(c) * c) as i32,
        };
        if shift != 0 {
            moves.push((i, shift));
        }
        placed.push(p.x + f64::from(shift));
    }
    moves
}

/// Moves places by whole laps to the copy nearest block X `x`.
#[derive(Clone, Copy, Debug)]
pub struct Lap {
    circumference: i32,
    x: i32,
}

impl Lap {
    /// The blocks (whole laps) that take block X `x` nearest the viewer.
    pub fn shift(self, x: i64) -> i64 {
        let c = i64::from(self.circumference);
        (i64::from(self.x) - x + c / 2).div_euclid(c) * c
    }
    pub fn block(self, x: &mut i32) {
        *x = (i64::from(*x) + self.shift(i64::from(*x))) as i32;
    }
    pub fn exact(self, x: &mut f64) {
        *x += self.shift(x.floor() as i64) as f64;
    }
    /// A chunk or section X: moved as its first block is.
    pub fn chunk(self, x: &mut i32) {
        *x = (i64::from(*x) + self.shift(i64::from(*x) * 16) / 16) as i32;
    }
    /// A sound's X, in eighths of a block.
    pub fn eighths(self, x: &mut i32) {
        *x = (i64::from(*x) + self.shift(i64::from(*x).div_euclid(8)) * 8) as i32;
    }
}

/// The blocks (whole laps) that take an entity at `x` to the lap of the player nearest it: 0 when it
/// is in some player's lap already, or nobody is there. Only an entity over half a lap from every
/// player moves, so nobody sees it go, and around a player everything is in one lap: reach, pickup,
/// targeting and paths need nothing of their own.
pub fn lap_of_players(x: f64, players: &[f64], circumference: i32) -> i32 {
    let c = f64::from(circumference);
    players
        .iter()
        .map(|px| {
            let s = ((px - x) / c).round() * c;
            (s, (x + s - px).abs())
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(s, _)| s as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: i32 = 16384;

    fn lap(x: i32) -> Lap {
        let viewer = Viewer::default();
        viewer.enter(true);
        viewer.arrive(f64::from(x), Some(C));
        viewer.lap(C).unwrap()
    }

    #[test]
    fn places_go_to_the_copy_nearest_the_player() {
        // A little past the seam, stored block 6 is the one at 16390.
        let mut x = 6;
        lap(16388).block(&mut x);
        assert_eq!(x, 16390);
        // And the other way round it.
        let mut x = 16380;
        lap(3).block(&mut x);
        assert_eq!(x, -4);
        // Many laps on, and near the stored copy nothing moves.
        let mut x = 6;
        lap(-5 * C + 1).block(&mut x);
        assert_eq!(x, -5 * C + 6);
        let mut x = 10;
        lap(3).block(&mut x);
        assert_eq!(x, 10);
    }

    #[test]
    fn a_place_on_the_server_is_found_on_the_clients_lap() {
        let uuid = 0xFA2;
        assert_eq!(client_x(uuid, 4000.5, 16384), 4000.5);
        connect(uuid).arrive(20384.5, None);
        assert_eq!(client_x(uuid, 4000.5, 16384), 20384.5);
        assert_eq!(client_x(uuid, 20380.5, 16384), 20380.5);
    }

    #[test]
    fn a_move_with_a_vehicle_is_hushed_once() {
        let uuid = 0x0B0A7;
        let viewer = connect(uuid);
        hush(uuid, 7, 16365.5);
        assert!(!viewer.hushed(Some(8), 16365.0), "another vehicle");
        assert!(!viewer.hushed(None, 100.0), "a teleport elsewhere");
        assert!(viewer.hushed(Some(7), 16365.0) && viewer.hushed(None, 16365.5));
        assert!(!viewer.hushed(Some(7), 16365.0) && !viewer.hushed(None, 16365.5));
    }

    #[test]
    fn chunks_sounds_and_exact_places_move_by_the_same_laps() {
        let (mut chunk, mut eighths, mut exact) = (1, 6 * 8 + 3, 6.25);
        lap(16400).chunk(&mut chunk);
        lap(16400).eighths(&mut eighths);
        lap(16400).exact(&mut exact);
        assert_eq!((chunk, eighths, exact), (1025, (C + 6) * 8 + 3, 16390.25));
        let mut below = -0.5;
        lap(3).exact(&mut below);
        assert_eq!(below, -0.5);
    }

    #[test]
    fn off_the_ring_nothing_moves() {
        let viewer = Viewer::default();
        viewer.arrive(16388.0, Some(C));
        assert!(viewer.lap(C).is_none());
        viewer.enter(true);
        assert!(viewer.lap(C).is_some());
        assert!(viewer.lap(0).is_none());
        // Nor in the Nether, where X is not a ring's.
        viewer.enter(false);
        viewer.arrive(3.0, Some(C));
        assert_eq!(viewer.arrive(16389.0, Some(C)), 16389.0);
    }

    #[test]
    fn a_new_connection_replaces_the_old_ones_viewer() {
        let old = connect(77);
        let new = connect(77);
        new.enter(true);
        follow(77, 500.0, C);
        assert!(!other_lap(77, 510.0, C));
        assert!(other_lap(77, 510.0 + f64::from(C), C));
        assert_eq!(new.lap(C).unwrap().shift(500), 0);
        assert!(old.lap(C).is_none());
    }

    #[test]
    fn a_client_keeps_its_x_when_the_server_changes_laps() {
        let v = Viewer::default();
        v.enter(true);
        // The first place in a level is taken as it is, on any lap.
        assert_eq!(v.arrive(f64::from(3 * C) + 5.5, Some(C)), f64::from(3 * C) + 5.5);
        // Moved to another player's lap, then corrected there: the same place.
        assert_eq!(v.arrive(5.5, Some(C)), f64::from(3 * C) + 5.5);
        v.follow(9.5, C);
        assert_eq!(v.lap(C).unwrap().x, 3 * C + 9);
        assert_eq!(v.arrive(-2.0, Some(C)), f64::from(3 * C) - 2.0);
        // A teleport somewhere else is where it says.
        assert_eq!(v.arrive(8200.0, Some(C)), 8200.0);
        // Walking over the seam goes on counting.
        v.arrive(16383.0, Some(C));
        v.follow(1.0, C);
        assert_eq!(v.lap(C).unwrap().x, C + 1);
        // Coming back into the level (a respawn, a portal) starts over.
        v.enter(true);
        assert_eq!(v.arrive(2.0, Some(C)), 2.0);
    }

    fn at(uuid: u128, x: f64) -> Stand {
        Stand { uuid, x, fixed: false }
    }

    #[test]
    fn players_who_meet_share_a_lap() {
        let c = f64::from(C);
        // Over the seam, and side by side laps apart: the higher UUID comes over.
        assert_eq!(folds(&[at(1, 3.0), at(2, c - 3.0)], C), [(1, -C)]);
        assert_eq!(folds(&[at(2, 5.0 * c + 1.0), at(1, -2.0)], C), [(0, -5 * C)]);
        // On one lap already, on either side of X 0, or far apart: nobody moves.
        assert_eq!(folds(&[at(1, 3.0), at(2, -3.0)], C), []);
        assert_eq!(folds(&[at(1, 3.0), at(2, 2000.0)], C), []);
        // Who can't move stays; two who can't both stay.
        let still = |uuid, x| Stand { uuid, x, fixed: true };
        assert_eq!(folds(&[at(1, 3.0), still(2, c + 3.0)], C), [(0, C)]);
        assert_eq!(folds(&[still(1, 3.0), still(2, c + 3.0)], C), []);
    }

    #[test]
    fn a_player_alone_comes_back_to_the_first_lap() {
        let c = f64::from(C);
        assert_eq!(folds(&[at(1, -3.0 * c + 5.0)], C), [(0, 3 * C)]);
        assert_eq!(folds(&[at(1, c + 40.0)], C), [(0, -C)]);
        assert_eq!(folds(&[at(1, -40.0)], C), [(0, C)]);
        // Not for a few steps over the seam, and not while they can't be moved.
        assert_eq!(folds(&[at(1, c + 10.0)], C), []);
        assert_eq!(folds(&[at(1, -10.0)], C), []);
        assert_eq!(folds(&[Stand { uuid: 1, x: c + 40.0, fixed: true }], C), []);
        // Who is near them comes along, and the two are left where they are after.
        assert_eq!(folds(&[at(1, c + 40.0), at(2, c - 5.0)], C), [(0, -C), (1, -C)]);
        assert_eq!(folds(&[at(1, 40.0), at(2, -5.0)], C), []);
    }

    #[test]
    fn a_crowd_settles_at_once_and_stays() {
        let c = f64::from(C);
        let mut players: Vec<Stand> =
            (0..12).map(|i| at(i, f64::from(i as i32 % 5 - 2) * c + 10.0 * i as f64)).collect();
        for (i, shift) in folds(&players, C) {
            players[i].x += f64::from(shift);
        }
        assert!(players.iter().all(|p| (p.x - players[0].x).abs() < 200.0));
        assert_eq!(folds(&players, C), []);
    }

    #[test]
    fn players_all_round_a_small_ring_come_to_rest() {
        // A chain that closes on itself can't be on one lap: someone is a lap from a neighbour, and stays so.
        let c = 1024;
        let mut players: Vec<Stand> = (0..8).map(|i| at(i, 128.0 * i as f64)).collect();
        for _ in 0..4 {
            for (i, shift) in folds(&players, c) {
                players[i].x += f64::from(shift);
            }
        }
        assert_eq!(folds(&players, c), []);
    }

    #[test]
    fn far_entities_join_the_nearest_players_lap() {
        assert_eq!(lap_of_players(16381.0, &[2.0], C), -C);
        assert_eq!(lap_of_players(10.0, &[2.0], C), 0);
        assert_eq!(lap_of_players(61.0, &[2.0, 124.0], 64), 64);
        assert_eq!(lap_of_players(61.0, &[], 64), 0);
    }
}

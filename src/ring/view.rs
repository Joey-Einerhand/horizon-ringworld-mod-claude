//! Each player's own view of the ring: the lap of the world nearest them.
//!
//! The Overworld is stored once, at `0 <= x < C` (the game's chunk alias), and players and mobs stay
//! wherever they walked. A client knows nothing of that: it sees an endless flat level. So every place
//! the server names to a player is moved by whole laps to the copy nearest that player
//! (`src/mixins/clientbound_rewriter.rs`, on the connection's network thread), and the chunks, blocks
//! and entities around them meet without a seam. The player's own position is theirs and never moves.

use std::collections::BTreeMap;
use std::sync::{
    Arc, RwLock,
    atomic::{AtomicBool, AtomicI32, Ordering},
};

/// Where one connection's player is, as its network thread needs it.
#[derive(Debug, Default)]
pub struct Viewer {
    /// The player's block X, in their own lap.
    x: AtomicI32,
    /// Whether the level they are in is the ring.
    on_ring: AtomicBool,
    /// The block X the server last had them at, a tick ago.
    before: AtomicI32,
}

/// The viewer of each connected player, by UUID.
static VIEWERS: RwLock<BTreeMap<u128, Arc<Viewer>>> = RwLock::new(BTreeMap::new());

/// A viewer for a connection entering play, in place of an earlier connection's.
pub fn connect(uuid: u128) -> Arc<Viewer> {
    let viewer = Arc::new(Viewer::default());
    VIEWERS.write().unwrap_or_else(|e| e.into_inner()).insert(uuid, viewer.clone());
    viewer
}

/// The server has player `uuid` at block X `x` of the ring's level. Whether that is another lap than a
/// tick ago: a teleport past half the ring, which may end right beside where it began. What stood near
/// them then is near them still, but shown to them a lap away.
pub fn moved(uuid: u128, x: i32, circumference: i32) -> bool {
    let viewers = VIEWERS.read().unwrap_or_else(|e| e.into_inner());
    let Some(viewer) = viewers.get(&uuid) else { return false };
    viewer.place(x);
    let before = viewer.before.swap(x, Ordering::Relaxed);
    x.abs_diff(before) > circumference.unsigned_abs() / 2
}

/// How far apart `a` and `b` are the short way round.
pub fn apart(a: f64, b: f64, circumference: i32) -> f64 {
    let c = f64::from(circumference);
    let d = (a - b).rem_euclid(c);
    d.min(c - d)
}

/// The world closed: nobody is connected to it any more.
pub fn clear() {
    VIEWERS.write().unwrap_or_else(|e| e.into_inner()).clear();
}

impl Viewer {
    /// The player's client is told it is in a level now (login, respawn): the ring's or another.
    pub fn enter(&self, on_ring: bool) {
        self.on_ring.store(on_ring, Ordering::Relaxed);
    }
    pub fn place(&self, x: i32) {
        self.x.store(x, Ordering::Relaxed);
    }
    /// How places are moved for this player now, on a ring `circumference` blocks round; `None`
    /// while they are elsewhere.
    pub fn lap(&self, circumference: i32) -> Option<Lap> {
        (circumference > 0 && self.on_ring.load(Ordering::Relaxed))
            .then(|| Lap { circumference, x: self.x.load(Ordering::Relaxed) })
    }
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
        viewer.place(x);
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
        viewer.place(16388);
        assert!(viewer.lap(C).is_none());
        viewer.enter(true);
        assert!(viewer.lap(C).is_some());
        assert!(viewer.lap(0).is_none());
    }

    #[test]
    fn a_new_connection_replaces_the_old_ones_viewer() {
        let old = connect(77);
        let new = connect(77);
        new.enter(true);
        moved(77, 500, C);
        assert_eq!(new.lap(C).unwrap().shift(500), 0);
        assert!(old.lap(C).is_none());
    }

    #[test]
    fn a_teleport_to_another_lap_is_told_from_a_walk() {
        connect(78);
        moved(78, 16380, C);
        assert!(!moved(78, 16390, C), "walking over the seam stays in the lap");
        assert!(moved(78, 20, C), "a lap back, a few blocks on");
        assert!(!moved(78, 25, C));
        assert_eq!(apart(16390.0, 20.0, C), 14.0);
        assert_eq!(apart(3.0, 16380.0, C), 7.0);
    }

    #[test]
    fn far_entities_join_the_nearest_players_lap() {
        assert_eq!(lap_of_players(16381.0, &[2.0], C), -C);
        assert_eq!(lap_of_players(10.0, &[2.0], C), 0);
        assert_eq!(lap_of_players(61.0, &[2.0, 124.0], 64), 64);
        assert_eq!(lap_of_players(61.0, &[], 64), 0);
    }
}

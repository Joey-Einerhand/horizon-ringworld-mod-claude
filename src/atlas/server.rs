//! The Atlas on the server: answers hellos, applies marker edits, and samples the map in a
//! background thread with the far-terrain sampler, sending tiles to the players who asked.

use super::map::{self, Cell, Grid};
use super::markers::{ATLAS, Atlas, Edit};
use super::net::{self, Incoming, Markers, RingInfo, StyledMarker, StyledMarkers, WireMarker};
use super::view::Ring;
use mod_api::{Holder, PlayerRef, ServerHost};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Tiles sent to each player a tick.
const TILES_PER_TICK: usize = 4;

struct ServerMap {
    /// Which map this is: a pass that outlives its world finds another one here, or none.
    id: u64,
    ring: Ring,
    grid: Grid,
    /// The sampling pass each tile was last sampled in (0: never).
    sampled: Vec<u64>,
    /// The latest pass asked for.
    pass: u64,
    running: bool,
    /// When the last pass ended.
    finished: Option<std::time::Instant>,
}

static MAP: Mutex<Option<ServerMap>> = Mutex::new(None);
static MAPS: AtomicU64 = AtomicU64::new(0);

/// `f` on map `id`; false once its world is closed.
fn with_map(id: u64, f: impl FnOnce(&mut ServerMap)) -> bool {
    match MAP.lock().unwrap().as_mut().filter(|m| m.id == id) {
        Some(m) => {
            f(m);
            true
        }
        None => false,
    }
}

/// Players waiting for tiles: which pass of each tile they have.
static WAITING: Mutex<Option<HashMap<u128, (PlayerRef, Vec<u64>, u64)>>> = Mutex::new(None);

/// Start a sampling pass (unless one runs): the whole ring, so builds show.
fn start_pass(ring: Ring, first: i32) -> u64 {
    let mut guard = MAP.lock().unwrap();
    if guard.as_ref().is_none_or(|m| m.ring != ring) {
        let grid = Grid::new(&ring);
        let tiles = grid.tiles() as usize;
        *guard = Some(ServerMap {
            id: MAPS.fetch_add(1, Ordering::Relaxed),
            ring,
            grid,
            sampled: vec![0; tiles],
            pass: 0,
            running: false,
            finished: None,
        });
    }
    let m = guard.as_mut().unwrap();
    // A pass running, or one ended under half a minute ago, is fresh enough.
    if m.running || m.finished.is_some_and(|t| t.elapsed().as_secs() < 30) {
        return m.pass;
    }
    m.pass += 1;
    m.running = true;
    let pass = m.pass;
    let (id, tiles) = (m.id, m.grid.tiles());
    drop(guard);
    std::thread::Builder::new()
        .name("ringworld-atlas-map".into())
        .spawn(move || {
            let Some(mut sampler) = map::sampler() else {
                // Not yet (the world's far terrain starts a little after the first join): the
                // tick tries again once it is there.
                with_map(id, |m| {
                    m.running = false;
                    m.pass -= 1;
                });
                return;
            };
            let start = std::time::Instant::now();
            // Nearest the asking player first, then outwards both ways.
            let order = (0..tiles).map(|k| {
                let step = (k + 1) / 2;
                let t = if k % 2 == 0 { first + step } else { first - step };
                t.rem_euclid(tiles)
            });
            for tile in order {
                let cells = map::sample_tile(&ring, tile, &mut sampler);
                let open = with_map(id, |m| {
                    m.grid.set_tile(tile, &cells);
                    m.sampled[tile as usize] = pass;
                });
                if !open {
                    return;
                }
            }
            with_map(id, |m| {
                m.running = false;
                m.finished = Some(std::time::Instant::now());
            });
            eprintln!(
                "ringworld atlas: map pass {pass} sampled {tiles} tiles in {:.1} s",
                start.elapsed().as_secs_f32()
            );
        })
        .expect("atlas map thread");
    pass
}

fn send_markers(host: &mut dyn ServerHost, player: PlayerRef, atlas: &Atlas) {
    let Some(t) = net::TOKENS.get() else { return };
    let styled = StyledMarkers {
        markers: atlas.markers.iter().map(StyledMarker::from).collect(),
    };
    match t.styled_markers.send(host, player, &styled) {
        // A client from before styles: the plain markers below.
        Err(e) if net::unsupported(&e) => {}
        Err(e) => return eprintln!("ringworld atlas: markers not sent: {e:?}"),
        Ok(_) => return,
    }
    let value = Markers {
        markers: atlas.markers.iter().map(WireMarker::from).collect(),
    };
    if let Err(e) = t.markers.send(host, player, &value)
        && !net::unsupported(&e)
    {
        eprintln!("ringworld atlas: markers not sent: {e:?}");
    }
}

pub fn atlas_of(host: &mut dyn ServerHost, player: PlayerRef) -> Atlas {
    ATLAS
        .get(host, Holder::Player(player.uuid()))
        .unwrap_or_default()
}

/// Store a player's atlas and send them their markers.
pub fn set_atlas(host: &mut dyn ServerHost, player: PlayerRef, atlas: Atlas) {
    if let Err(e) = ATLAS.set(host, Holder::Player(player.uuid()), atlas.clone()) {
        eprintln!("ringworld atlas: not saved: {e:?}");
    }
    send_markers(host, player, &atlas);
}

/// Apply `edit` to `player`'s atlas. True when it changed.
pub fn edit(host: &mut dyn ServerHost, player: PlayerRef, edit: &Edit) -> bool {
    let mut atlas = atlas_of(host, player);
    if atlas.apply(edit) {
        set_atlas(host, player, atlas);
        true
    } else {
        false
    }
}

/// The server tick.
pub fn tick(host: &mut dyn ServerHost) {
    let incoming = std::mem::take(&mut *net::INCOMING.lock().unwrap());
    for message in incoming {
        match message {
            Incoming::Hello(player) => hello(host, player),
            Incoming::Edit(player, e) => {
                let Some(e) = e.of_player(&atlas_of(host, player)) else {
                    continue;
                };
                if edit(host, player, &e) {
                    super::link::spread(host, player, &e);
                }
            }
            Incoming::Merge(player, choice) => {
                let single = crate::state::config().is_ok_and(|c| c.atlas_records_single_use);
                super::records::merge_chosen(
                    host,
                    player,
                    choice.records,
                    super::records::Take::from_code(choice.take),
                    choice.keep_duplicates,
                    single,
                );
            }
            Incoming::Track(player, id) => super::hud::store(host, player, id),
            Incoming::Unlink(player) => super::link::unlink(host, player),
            Incoming::Detail(player, cell, tiles) => detail::ask(player, cell, &tiles),
        }
    }
    retry_pass();
    send_tiles(host);
    detail::send(host);
}

/// A pass that found no sampler starts again once there is one.
fn retry_pass() {
    let ring = {
        let guard = MAP.lock().unwrap();
        match guard.as_ref() {
            Some(m) if !m.running && m.pass == 0 && map::sampler_ready() => m.ring,
            _ => return,
        }
    };
    start_pass(ring, 0);
}

fn hello(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(t) = net::TOKENS.get() else { return };
    let Some(ring) = map::server_ring() else {
        return;
    };
    let info = RingInfo {
        circumference: ring.circumference as i32,
        min_z: ring.min_z as i32,
        max_z: ring.max_z as i32,
        thickness: ring.thickness as i32,
        wall_top: ring.wall_top as i32,
    };
    if let Err(e) = t.ring.send(host, player, &info) {
        eprintln!("ringworld atlas: ring not sent: {e:?}");
        return;
    }
    let biomes = net::biomes_payload(crate::belt::current().as_ref().map(|(belt, _)| belt));
    if let Err(e) = t.biomes.send(host, player, &biomes)
        && !net::unsupported(&e)
    {
        eprintln!("ringworld atlas: biomes not sent: {e:?}");
    }
    let atlas = atlas_of(host, player);
    send_markers(host, player, &atlas);
    super::hud::send(host, player);
    super::link::send_state(host, player);
    let x = player.entity().position(&*host).map_or(0.0, |p| p[0]) as f32;
    let first = ((ring.x_at(ring.angle(x)) as i32) / map::CELL / map::TILE_COLUMNS).max(0);
    let pass = start_pass(ring, first);
    let tiles = MAP.lock().unwrap().as_ref().map_or(0, |m| m.grid.tiles()) as usize;
    // A player keeps what they were sent (at join, at an earlier opening): only newer tiles go.
    let mut waiting = WAITING.lock().unwrap();
    let entry = waiting
        .get_or_insert_with(HashMap::new)
        .entry(player.uuid())
        .or_insert_with(|| (player, vec![0; tiles], pass));
    entry.0 = player;
    entry.2 = pass;
    if entry.1.len() != tiles {
        entry.1 = vec![0; tiles];
    }
}

/// A player joined: their client starts with no map, whatever an earlier one was sent.
pub fn joined(player: PlayerRef) {
    if let Some(waiting) = WAITING.lock().unwrap().as_mut() {
        waiting.remove(&player.uuid());
    }
    net::INCOMING.lock().unwrap().push(Incoming::Hello(player));
}

fn send_tiles(host: &mut dyn ServerHost) {
    let Some(t) = net::TOKENS.get() else { return };
    let mut waiting = WAITING.lock().unwrap();
    let Some(waiting) = waiting.as_mut() else {
        return;
    };
    let map = MAP.lock().unwrap();
    let Some(m) = map.as_ref() else { return };
    let mut done = Vec::new();
    for (uuid, (player, have, want)) in waiting.iter_mut() {
        let mut sent = 0;
        for tile in 0..have.len() {
            if sent >= TILES_PER_TICK {
                break;
            }
            let s = m.sampled.get(tile).copied().unwrap_or(0);
            if s > have[tile] && s >= 1 {
                let cells: Vec<Cell> = m.grid.tile(tile as i32);
                if t.tile.send(host, *player, &net::tile_payload(tile as i32, &cells)).is_err() {
                    done.push(*uuid);
                    break;
                }
                have[tile] = s;
                sent += 1;
            }
        }
        let _ = want;
    }
    for uuid in done {
        waiting.remove(&uuid);
    }
}

pub fn clear() {
    super::shared::clear();
    *MAP.lock().unwrap() = None;
    *WAITING.lock().unwrap() = None;
    map::clear_sampler();
    detail::clear();
    net::INCOMING.lock().unwrap().clear();
}

/// Finer tiles, sampled when a client asks (the part of the ring it looks at closely, or the whole
/// ring at its LOD Detail setting) in one background thread, kept a while for other players.
mod detail {
    use super::super::map::{self, Cell};
    use super::super::net;
    use mod_api::{PlayerRef, ServerHost};
    use std::collections::{HashMap, VecDeque};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};

    /// Finer tiles sent a tick, all players together.
    const SENT_PER_TICK: usize = 8;
    /// Tiles waiting per player, at most (a client asks for at most this many at once anyway).
    const QUEUE_PER_PLAYER: usize = 64;
    /// Tiles kept, and for how long.
    const CACHE: usize = 1024;
    const FRESH: Duration = Duration::from_secs(60);

    struct State {
        /// Bumped when the world closes, so a thread's late tiles are dropped.
        generation: u64,
        queue: VecDeque<(PlayerRef, i32, i32)>,
        cache: Option<HashMap<(i32, i32), (Instant, Arc<Vec<Cell>>)>>,
        outbox: VecDeque<(PlayerRef, i32, i32, Arc<Vec<Cell>>)>,
        thread: bool,
    }

    static STATE: Mutex<State> = Mutex::new(State {
        generation: 0,
        queue: VecDeque::new(),
        cache: None,
        outbox: VecDeque::new(),
        thread: false,
    });
    static WAKE: Condvar = Condvar::new();

    pub fn ask(player: PlayerRef, cell: i32, tiles: &[i32]) {
        let Some(ring) = map::server_ring() else { return };
        if !map::DETAIL_CELLS.contains(&cell) {
            return;
        }
        let (_, _, count) = map::layout(&ring, cell);
        let mut st = STATE.lock().unwrap();
        let mut queued = st.queue.iter().filter(|q| q.0.uuid() == player.uuid()).count();
        for &tile in tiles {
            if !(0..count).contains(&tile) || queued >= QUEUE_PER_PLAYER {
                continue;
            }
            if let Some((t, cells)) = st.cache.get_or_insert_with(HashMap::new).get(&(cell, tile))
                && t.elapsed() < FRESH
            {
                let cells = cells.clone();
                st.outbox.push_back((player, cell, tile, cells));
                continue;
            }
            st.queue.push_back((player, cell, tile));
            queued += 1;
        }
        if !st.thread {
            st.thread = true;
            std::thread::Builder::new()
                .name("ringworld-atlas-detail".into())
                .spawn(work)
                .expect("atlas detail thread");
        }
        WAKE.notify_one();
    }

    fn work() {
        // With the generation it was made in: another world has another land.
        let mut sampler: Option<(u64, map::Sampler)> = None;
        loop {
            let (job, generation) = {
                let mut st = STATE.lock().unwrap();
                while st.queue.is_empty() {
                    st = WAKE.wait(st).unwrap();
                }
                (st.queue.pop_front().unwrap(), st.generation)
            };
            let (player, cell, tile) = job;
            // Another player may have asked for the same tile meanwhile.
            let cached = STATE
                .lock()
                .unwrap()
                .cache
                .get_or_insert_with(HashMap::new)
                .get(&(cell, tile))
                .filter(|(t, _)| t.elapsed() < FRESH)
                .map(|(_, c)| c.clone());
            let cells = match cached {
                Some(c) => c,
                None => {
                    if sampler.as_ref().is_none_or(|(made, _)| *made != generation) {
                        sampler = map::sampler().map(|s| (generation, s));
                    }
                    let (Some((_, s)), Some(ring)) = (sampler.as_mut(), map::server_ring()) else {
                        // No far terrain yet: the client asks again later.
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    };
                    Arc::new(map::sample_tile_at(&ring, cell, tile, s))
                }
            };
            let mut st = STATE.lock().unwrap();
            if st.generation != generation {
                continue;
            }
            let cache = st.cache.get_or_insert_with(HashMap::new);
            if cache.len() >= CACHE {
                let oldest = cache.iter().min_by_key(|(_, (t, _))| *t).map(|(k, _)| *k);
                if let Some(k) = oldest {
                    cache.remove(&k);
                }
            }
            cache.insert((cell, tile), (Instant::now(), cells.clone()));
            st.outbox.push_back((player, cell, tile, cells));
        }
    }

    pub fn send(host: &mut dyn ServerHost) {
        let Some(t) = net::TOKENS.get() else { return };
        let out: Vec<_> = {
            let mut st = STATE.lock().unwrap();
            let n = st.outbox.len().min(SENT_PER_TICK);
            st.outbox.drain(..n).collect()
        };
        for (player, cell, tile, cells) in out {
            let value = net::DetailTile {
                cell: cell as u8,
                tile,
                heights: cells.iter().map(|c| c.height).collect(),
                colours: cells.iter().map(|c| c.rgb as i32).collect(),
            };
            if let Err(e) = t.detail_tile.send(host, player, &value) {
                eprintln!("ringworld atlas: detail tile not sent: {e:?}");
            }
        }
    }

    pub fn clear() {
        let mut st = STATE.lock().unwrap();
        st.generation += 1;
        st.queue.clear();
        st.cache = None;
        st.outbox.clear();
    }
}

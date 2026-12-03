//! The Atlas payloads. A client opening the screen says hello; the server answers with the ring's
//! measures, the player's markers and the map in tiles. The client sends its marker edits.
//! Handlers only queue what arrived: the server acts on it in its tick, where it has the host.

use super::map::{self, Cell};
use super::markers::{self, Edit, Marker};
use super::view::Ring;
use mod_api::{ClientHost, PayloadCodec, PayloadId, PlayerRef, Registrar, ToClient, ToServer};
use std::sync::{Mutex, OnceLock};

#[derive(PayloadCodec, Clone, Debug)]
pub struct Hello {
    pub version: i32,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct RingInfo {
    pub circumference: i32,
    pub min_z: i32,
    pub max_z: i32,
    pub thickness: i32,
    pub wall_top: i32,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct Tile {
    pub tile: i32,
    pub heights: Vec<i16>,
    pub colours: Vec<i32>,
}

/// Finer tiles a client wants: `cell` blocks a cell (one of `map::DETAIL_CELLS`).
#[derive(PayloadCodec, Clone, Debug)]
pub struct DetailRequest {
    pub cell: u8,
    pub tiles: Vec<i32>,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct DetailTile {
    pub cell: u8,
    pub tile: i32,
    pub heights: Vec<i16>,
    pub colours: Vec<i32>,
}

#[derive(PayloadCodec, Clone, Debug, PartialEq, Eq)]
pub struct WireMarker {
    pub id: i64,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub auto: bool,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct Markers {
    pub markers: Vec<WireMarker>,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct OpenMerge {
    pub records: i64,
    pub owner: String,
    pub markers: i32,
    pub structures: i32,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct MergeChoice {
    pub records: i64,
    /// 0 all, 1 waypoints only, 2 structure markers only, 3 none.
    pub take: u8,
    pub keep_duplicates: bool,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct LinkState {
    /// Everyone in the player's link group, them included; empty when not linked.
    pub members: Vec<String>,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct Unlink {
    pub unlink: bool,
}

#[derive(PayloadCodec, Clone, Debug)]
pub struct MarkerEdit {
    pub remove: bool,
    pub marker: WireMarker,
}

impl From<&Marker> for WireMarker {
    fn from(m: &Marker) -> Self {
        Self {
            id: m.id,
            name: m.name.clone(),
            x: m.pos[0],
            y: m.pos[1],
            z: m.pos[2],
            auto: m.auto,
        }
    }
}

impl From<&WireMarker> for Marker {
    fn from(m: &WireMarker) -> Self {
        Self {
            id: m.id,
            name: markers::clean_name(&m.name),
            pos: [m.x, m.y, m.z],
            auto: m.auto,
        }
    }
}

pub struct Tokens {
    pub hello: ToServer<Hello>,
    pub edit: ToServer<MarkerEdit>,
    pub ring: ToClient<RingInfo>,
    pub tile: ToClient<Tile>,
    pub markers: ToClient<Markers>,
    pub open_merge: ToClient<OpenMerge>,
    pub merge: ToServer<MergeChoice>,
    pub link_state: ToClient<LinkState>,
    pub unlink: ToServer<Unlink>,
    pub detail_request: ToServer<DetailRequest>,
    pub detail_tile: ToClient<DetailTile>,
}

pub static TOKENS: OnceLock<Tokens> = OnceLock::new();

/// What arrived at the server, for its next tick.
pub enum Incoming {
    Hello(PlayerRef),
    Edit(PlayerRef, Edit),
    Merge(PlayerRef, MergeChoice),
    Unlink(PlayerRef),
    Detail(PlayerRef, i32, Vec<i32>),
}

pub static INCOMING: Mutex<Vec<Incoming>> = Mutex::new(Vec::new());

fn id(path: &str) -> PayloadId {
    PayloadId(format!("{}:{path}", crate::MOD_ID))
}

pub fn register(registrar: &mut dyn Registrar) {
    let mut payloads = registrar.payload_handlers();
    let mut view = payloads.registrar("1");
    let hello = view.play_to_server_typed::<Hello>(id("atlas_hello"), |_, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        INCOMING.lock().unwrap().push(Incoming::Hello(player));
        Ok(())
    });
    let edit = view.play_to_server_typed::<MarkerEdit>(id("atlas_edit"), |value, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let edit = if value.remove {
            Edit::Remove(value.marker.id)
        } else {
            Edit::Put(Marker::from(&value.marker))
        };
        INCOMING.lock().unwrap().push(Incoming::Edit(player, edit));
        Ok(())
    });
    let ring = view.play_to_client_typed::<RingInfo>(id("atlas_ring"), |v, _| {
        map::set_ring(Some(Ring {
            circumference: v.circumference as f32,
            min_z: v.min_z as f32,
            max_z: v.max_z as f32,
            thickness: v.thickness as f32,
            wall_top: v.wall_top as f32,
        }));
        Ok(())
    });
    let tile = view.play_to_client_typed::<Tile>(id("atlas_tile"), |v, _| {
        let cells: Vec<Cell> = v
            .heights
            .iter()
            .zip(&v.colours)
            .map(|(h, c)| Cell {
                height: *h,
                rgb: *c as u32 & 0xFF_FFFF,
            })
            .collect();
        map::receive_tile(v.tile, &cells);
        Ok(())
    });
    let markers = view.play_to_client_typed::<Markers>(id("atlas_markers"), |v, _| {
        markers::client_set(v.markers.iter().map(Marker::from).collect());
        Ok(())
    });
    let open_merge = view.play_to_client_typed::<OpenMerge>(id("atlas_open_merge"), |v, _| {
        super::client::CLIENT.offer_merge(v.clone());
        Ok(())
    });
    let merge = view.play_to_server_typed::<MergeChoice>(id("atlas_merge"), |v, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        INCOMING.lock().unwrap().push(Incoming::Merge(player, v.clone()));
        Ok(())
    });
    let link_state = view.play_to_client_typed::<LinkState>(id("atlas_link_state"), |v, _| {
        super::client::set_link_members(v.members.clone());
        Ok(())
    });
    let unlink = view.play_to_server_typed::<Unlink>(id("atlas_unlink"), |_, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        INCOMING.lock().unwrap().push(Incoming::Unlink(player));
        Ok(())
    });
    let detail_request = view.play_to_server_typed::<DetailRequest>(id("atlas_detail_request"), |v, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        INCOMING
            .lock()
            .unwrap()
            .push(Incoming::Detail(player, v.cell as i32, v.tiles.clone()));
        Ok(())
    });
    let detail_tile = view.play_to_client_typed::<DetailTile>(id("atlas_detail_tile"), |v, _| {
        let cells: Vec<Cell> = v
            .heights
            .iter()
            .zip(&v.colours)
            .map(|(h, c)| Cell {
                height: *h,
                rgb: *c as u32 & 0xFF_FFFF,
            })
            .collect();
        map::receive_detail(v.cell as i32, v.tile, cells);
        Ok(())
    });
    let _ = TOKENS.set(Tokens {
        hello,
        edit,
        ring,
        tile,
        markers,
        open_merge,
        merge,
        link_state,
        unlink,
        detail_request,
        detail_tile,
    });
}

/// The client opened the screen: ask for the ring and its map.
pub fn request_map(host: &mut dyn ClientHost) {
    if let Some(t) = TOKENS.get()
        && let Err(e) = t.hello.send(host, &Hello { version: 1 })
    {
        eprintln!("ringworld atlas: hello not sent: {e:?}");
    }
}

/// What the screen asked the server, for the next client tick to send.
pub enum Request {
    Merge(MergeChoice),
    Unlink,
}

pub static REQUESTS: Mutex<Vec<Request>> = Mutex::new(Vec::new());

/// Send the screen's marker edits and requests (client tick).
pub fn flush(host: &mut dyn ClientHost) {
    let Some(t) = TOKENS.get() else { return };
    for r in std::mem::take(&mut *REQUESTS.lock().unwrap()) {
        let sent = match r {
            Request::Merge(choice) => t.merge.send(host, &choice).map(drop),
            Request::Unlink => t.unlink.send(host, &Unlink { unlink: true }).map(drop),
        };
        if let Err(e) = sent {
            eprintln!("ringworld atlas: request not sent: {e:?}");
        }
    }
    let asks = map::take_asks();
    for cell in map::DETAIL_CELLS {
        let tiles: Vec<i32> = asks.iter().filter(|a| a.0 == cell).map(|a| a.1).collect();
        if !tiles.is_empty()
            && let Err(e) = t.detail_request.send(host, &DetailRequest { cell: cell as u8, tiles })
        {
            eprintln!("ringworld atlas: detail request not sent: {e:?}");
        }
    }
    for edit in markers::take_outgoing() {
        let value = match &edit {
            Edit::Put(m) => MarkerEdit {
                remove: false,
                marker: WireMarker::from(m),
            },
            Edit::Remove(id) => MarkerEdit {
                remove: true,
                marker: WireMarker {
                    id: *id,
                    name: String::new(),
                    x: 0,
                    y: 0,
                    z: 0,
                    auto: false,
                },
            },
        };
        if let Err(e) = t.edit.send(host, &value) {
            eprintln!("ringworld atlas: marker edit not sent: {e:?}");
        }
    }
}

pub fn tile_payload(tile: i32, cells: &[Cell]) -> Tile {
    Tile {
        tile,
        heights: cells.iter().map(|c| c.height).collect(),
        colours: cells.iter().map(|c| c.rgb as i32).collect(),
    }
}

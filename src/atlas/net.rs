//! The Atlas payloads. A client opening the screen says hello; the server answers with the ring's
//! measures, the player's markers and the map in tiles. The client sends its marker edits.
//! Handlers only queue what arrived: the server acts on it in its tick, where it has the host.
//!
//! The game refuses a join when a required payload's fields differ, so the first ones stay as they
//! are. What came later (markers' styles, the biomes) has optional payloads of its own: a peer
//! from before them gets the plain ones.

use super::icons::Style;
use super::labels::{self, Stretch};
use super::map::{self, Cell};
use super::markers::{self, Edit, Marker};
use super::view::Ring;
use mod_api::{
    ClientHost, PayloadCodec, PayloadId, PayloadSendError, PlayerRef, Registrar, ToClient, ToServer,
};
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

/// A marker with its icon and colour, by name, so a peer that knows fewer can still read it.
#[derive(PayloadCodec, Clone, Debug, PartialEq, Eq)]
pub struct StyledMarker {
    pub marker: WireMarker,
    pub icon: String,
    pub colour: String,
}

/// `Markers` for a client that knows styles.
#[derive(PayloadCodec, Clone, Debug)]
pub struct StyledMarkers {
    pub markers: Vec<StyledMarker>,
}

/// A marker added or changed by a client that knows styles (removing stays with `MarkerEdit`).
#[derive(PayloadCodec, Clone, Debug)]
pub struct StyledEdit {
    pub marker: StyledMarker,
}

/// A biome's stretch of the ring: its id, first X and length in blocks.
#[derive(PayloadCodec, Clone, Debug, PartialEq, Eq)]
pub struct BiomeStretch {
    pub biome: String,
    pub start: i32,
    pub len: i32,
}

/// The belt's biomes, for the names along the band. None in a world without a belt.
#[derive(PayloadCodec, Clone, Debug)]
pub struct Biomes {
    pub biomes: Vec<BiomeStretch>,
}

/// The marker a player tracks, 0 for none: told to the server when they choose one, to the client
/// when it joins.
#[derive(PayloadCodec, Clone, Debug)]
pub struct Track {
    pub id: i64,
}

impl From<&Marker> for StyledMarker {
    fn from(m: &Marker) -> Self {
        Self {
            marker: m.into(),
            icon: m.style.icon.name().to_owned(),
            colour: m.style.colour.name().to_owned(),
        }
    }
}

impl From<&StyledMarker> for Marker {
    fn from(m: &StyledMarker) -> Self {
        Self {
            style: Style::parse(Some(&m.icon), Some(&m.colour)),
            ..Self::from(&m.marker)
        }
    }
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
            style: Style::default(),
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
    pub styled_markers: ToClient<StyledMarkers>,
    pub styled_edit: ToServer<StyledEdit>,
    pub biomes: ToClient<Biomes>,
    pub track: ToServer<Track>,
    pub tracked: ToClient<Track>,
}

pub static TOKENS: OnceLock<Tokens> = OnceLock::new();

/// What arrived at the server, for its next tick.
pub enum Incoming {
    Hello(PlayerRef),
    Edit(PlayerRef, Edit),
    Merge(PlayerRef, MergeChoice),
    Unlink(PlayerRef),
    Track(PlayerRef, i64),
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
            Edit::PutPlain(Marker::from(&value.marker))
        };
        INCOMING.lock().unwrap().push(Incoming::Edit(player, edit));
        Ok(())
    });
    let ring = view.play_to_client_typed::<RingInfo>(id("atlas_ring"), |v, _| {
        crate::generator::set_client_ring(Some((v.circumference, v.max_z - v.min_z + 1)));
        map::set_ring(Some(Ring {
            circumference: v.circumference as f32,
            min_z: v.min_z as f32,
            max_z: v.max_z as f32,
            thickness: v.thickness as f32,
            wall_top: v.wall_top as f32,
        }));
        // This ring's biomes come right behind it, from a server that sends them.
        labels::set(Vec::new());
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
    let mut later = view.optional();
    let styled_markers = later.play_to_client_typed::<StyledMarkers>(id("atlas_styled_markers"), |v, _| {
        markers::client_set(v.markers.iter().map(Marker::from).collect());
        Ok(())
    });
    let styled_edit = later.play_to_server_typed::<StyledEdit>(id("atlas_styled_edit"), |v, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        let edit = Edit::Put(Marker::from(&v.marker));
        INCOMING.lock().unwrap().push(Incoming::Edit(player, edit));
        Ok(())
    });
    let biomes = later.play_to_client_typed::<Biomes>(id("atlas_biomes"), |v, _| {
        labels::set(stretches(&v));
        Ok(())
    });
    let track = later.play_to_server_typed::<Track>(id("atlas_track"), |v, cx| {
        let player = cx.player().map_err(|e| format!("{e:?}"))?;
        INCOMING.lock().unwrap().push(Incoming::Track(player, v.id));
        Ok(())
    });
    let tracked = later.play_to_client_typed::<Track>(id("atlas_tracked"), |v, _| {
        super::hud::set_tracked(v.id);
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
        styled_markers,
        styled_edit,
        biomes,
        track,
        tracked,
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
    Track(i64),
}

pub static REQUESTS: Mutex<Vec<Request>> = Mutex::new(Vec::new());

/// Send the screen's marker edits and requests (client tick).
pub fn flush(host: &mut dyn ClientHost) {
    let Some(t) = TOKENS.get() else { return };
    for r in std::mem::take(&mut *REQUESTS.lock().unwrap()) {
        let sent = match r {
            Request::Merge(choice) => t.merge.send(host, &choice).map(drop),
            Request::Unlink => t.unlink.send(host, &Unlink { unlink: true }).map(drop),
            Request::Track(id) => match t.track.send(host, &Track { id }) {
                // A server from before tracking: it lasts until the player leaves.
                Err(e) if unsupported(&e) => Ok(()),
                sent => sent.map(drop),
            },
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
        if let Edit::Put(m) = &edit {
            match t.styled_edit.send(host, &StyledEdit { marker: m.into() }) {
                // A server from before styles: the plain edit below.
                Err(e) if unsupported(&e) => {}
                Err(e) => {
                    eprintln!("ringworld atlas: marker edit not sent: {e:?}");
                    continue;
                }
                Ok(_) => continue,
            }
        }
        let value = match &edit {
            Edit::Put(m) | Edit::PutPlain(m) => MarkerEdit {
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

/// Whether a send failed only because the peer is from before that payload.
pub fn unsupported(e: &PayloadSendError) -> bool {
    matches!(e, PayloadSendError::UnsupportedPeer(_))
}

/// The belt's stretches, as sent.
pub fn biomes_payload(belt: Option<&crate::belt::Belt>) -> Biomes {
    let segments = belt.map_or(&[][..], |b| &b.segments);
    Biomes {
        biomes: segments
            .iter()
            .map(|s| BiomeStretch {
                biome: s.biome.clone(),
                start: s.start,
                len: s.len,
            })
            .collect(),
    }
}

/// The stretches received, with names to read.
fn stretches(v: &Biomes) -> Vec<Stretch> {
    v.biomes
        .iter()
        .map(|b| Stretch {
            name: crate::create::options::pretty(&b.biome),
            start: b.start,
            len: b.len,
        })
        .collect()
}

pub fn tile_payload(tile: i32, cells: &[Cell]) -> Tile {
    Tile {
        tile,
        heights: cells.iter().map(|c| c.height).collect(),
        colours: cells.iter().map(|c| c.rgb as i32).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{decode_payload, encode_payload, payload_schema};

    fn marker() -> Marker {
        Marker {
            id: 5,
            name: "Home".into(),
            pos: [-1, 2, 3],
            auto: false,
            style: Style::parse(Some("portal"), Some("purple")),
        }
    }

    #[test]
    fn a_styled_marker_arrives_as_it_was_sent() {
        let sent = StyledMarkers {
            markers: vec![(&marker()).into()],
        };
        let got: StyledMarkers = decode_payload(&encode_payload(&sent, 4096).unwrap()).unwrap();
        assert_eq!(Marker::from(&got.markers[0]), marker());
    }

    #[test]
    fn a_plain_marker_from_an_older_peer_arrives_with_the_default_style() {
        // The bytes as versions before styles write them: remove, id, name, x, y, z, auto.
        let mut old = vec![0u8];
        old.extend(5i64.to_be_bytes());
        old.push(4);
        old.extend(b"Home");
        for v in [-1i32, 2, 3] {
            old.extend(v.to_be_bytes());
        }
        old.push(0);
        let got: MarkerEdit = decode_payload(&old).unwrap();
        assert!(!got.remove);
        let want = Marker {
            style: Style::default(),
            ..marker()
        };
        assert_eq!(Marker::from(&got.marker), want);
        // And an older peer reads what this version sends it.
        assert_eq!(encode_payload(&got, 4096).unwrap(), old);
    }

    #[test]
    fn an_icon_this_version_does_not_know_becomes_the_default() {
        let odd = StyledMarker {
            icon: "spaceship".into(),
            ..(&marker()).into()
        };
        let got = Marker::from(&odd);
        assert_eq!((got.style.icon.name(), got.style.colour.name()), ("dot", "purple"));
    }

    /// Every version requires these: with another shape here, older peers couldn't join.
    #[test]
    fn the_first_payloads_keep_their_shape() {
        let shapes = [
            payload_schema::<Hello>(),
            payload_schema::<RingInfo>(),
            payload_schema::<Markers>(),
            payload_schema::<MarkerEdit>(),
        ];
        let first = [
            847965149774307607,
            17590699834695732651,
            8709192350564573176,
            3684717046101113487,
        ];
        assert_eq!(shapes, first);
    }

    #[test]
    fn the_belts_stretches_arrive_with_readable_names() {
        let sent = Biomes {
            biomes: vec![BiomeStretch {
                biome: "minecraft:snowy_taiga".into(),
                start: 16000,
                len: 700,
            }],
        };
        let got: Biomes = decode_payload(&encode_payload(&sent, 4096).unwrap()).unwrap();
        let want = Stretch {
            name: "Snowy Taiga".into(),
            start: 16000,
            len: 700,
        };
        assert_eq!(stretches(&got), vec![want]);
        assert!(biomes_payload(None).biomes.is_empty());
    }
}

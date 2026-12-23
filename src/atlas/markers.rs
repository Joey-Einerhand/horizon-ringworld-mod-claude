//! Markers: each player's own, kept on the server in their atlas (a player attachment) and sent
//! to them; the client edits its copy at once and tells the server (`net`).

use super::icons::Style;
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Compound, Tag};
use std::sync::Mutex;

/// One marker: a name at a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    pub id: i64,
    pub name: String,
    pub pos: [i32; 3],
    /// Added by the game (a structure found), not placed by the player.
    pub auto: bool,
    pub style: Style,
}

/// A player's atlas: their markers. The map itself is the whole ring, the same for everyone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Atlas {
    pub markers: Vec<Marker>,
}

/// Names longer than this are cut.
pub const MAX_NAME: usize = 32;
/// A player keeps at most this many markers of their own, and this many of structures.
pub const MAX_MARKERS: usize = 512;
pub const MAX_STRUCTURES: usize = 1024;

fn encode(atlas: &Atlas) -> Result<Compound, AttachmentError> {
    let list = atlas
        .markers
        .iter()
        .map(|m| {
            Tag::Compound(
                [
                    ("id".into(), Tag::Long(m.id)),
                    ("name".into(), Tag::String(m.name.as_str().into())),
                    ("x".into(), Tag::Int(m.pos[0])),
                    ("y".into(), Tag::Int(m.pos[1])),
                    ("z".into(), Tag::Int(m.pos[2])),
                    ("auto".into(), Tag::Byte(i8::from(m.auto))),
                    ("icon".into(), Tag::String(m.style.icon.name().into())),
                    ("colour".into(), Tag::String(m.style.colour.name().into())),
                ]
                .into(),
            )
        })
        .collect();
    Ok([("markers".into(), Tag::List(list))].into())
}

fn decode(data: &Compound) -> Result<Atlas, AttachmentError> {
    let mut atlas = Atlas::default();
    if let Some(Tag::List(list)) = data.get(&"markers".into()) {
        for tag in list {
            let Tag::Compound(c) = tag else { continue };
            let int = |k: &str| match c.get(&k.into()) {
                Some(Tag::Int(v)) => Some(*v),
                _ => None,
            };
            let (Some(Tag::Long(id)), Some(x), Some(y), Some(z)) =
                (c.get(&"id".into()), int("x"), int("y"), int("z"))
            else {
                continue;
            };
            let text = |k: &str| match c.get(&k.into()) {
                Some(Tag::String(s)) => Some(s.to_string_lossy()),
                _ => None,
            };
            let name = text("name").unwrap_or_default();
            let auto = matches!(c.get(&"auto".into()), Some(Tag::Byte(1)));
            atlas.markers.push(Marker {
                id: *id,
                name,
                pos: [x, y, z],
                auto,
                // Markers saved before they had a style get the default.
                style: Style::parse(text("icon").as_deref(), text("colour").as_deref()),
            });
        }
    }
    Ok(atlas)
}

/// The player's atlas, saved with them and kept through death.
pub static ATLAS: AttachmentType<Atlas> = AttachmentType {
    namespace: crate::MOD_ID,
    name: "atlas",
    default: Atlas::default,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: true,
    sync: false,
};

/// A change to a player's markers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Add it, or rename, move and restyle the one with its id.
    Put(Marker),
    /// The same from a client that knows no styles: the one with its id keeps its own.
    PutPlain(Marker),
    Remove(i64),
}

impl Edit {
    /// The edit as `atlas`'s player may make it: they add and change only their own markers, not
    /// the game's structure markers.
    pub fn of_player(self, atlas: &Atlas) -> Option<Self> {
        let fixed = |id: i64| atlas.markers.iter().any(|m| m.id == id && m.auto);
        match self {
            Self::Put(m) => (!fixed(m.id)).then_some(Self::Put(Marker { auto: false, ..m })),
            Self::PutPlain(m) => (!fixed(m.id)).then_some(Self::PutPlain(Marker { auto: false, ..m })),
            Self::Remove(id) => (!fixed(id)).then_some(Self::Remove(id)),
        }
    }
}

impl Atlas {
    /// Whether there is room for one more marker, of a structure or the player's own.
    pub fn has_room(&self, auto: bool) -> bool {
        let most = if auto { MAX_STRUCTURES } else { MAX_MARKERS };
        self.markers.iter().filter(|m| m.auto == auto).count() < most
    }

    /// Apply `edit`; false when it changed nothing.
    pub fn apply(&mut self, edit: &Edit) -> bool {
        match edit {
            Edit::PutPlain(m) => {
                let mut m = m.clone();
                if let Some(old) = self.markers.iter().find(|o| o.id == m.id) {
                    m.style = old.style;
                }
                self.apply(&Edit::Put(m))
            }
            Edit::Put(m) => {
                let mut m = m.clone();
                m.name = clean_name(&m.name);
                if let Some(old) = self.markers.iter_mut().find(|o| o.id == m.id) {
                    if *old == m {
                        return false;
                    }
                    *old = m;
                } else {
                    if !self.has_room(m.auto) {
                        return false;
                    }
                    self.markers.push(m);
                }
                true
            }
            Edit::Remove(id) => {
                let before = self.markers.len();
                self.markers.retain(|m| m.id != *id);
                before != self.markers.len()
            }
        }
    }
}

/// A name as kept: no control characters, at most `MAX_NAME` characters.
pub fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect()
}

// --- The client's copy ---

struct ClientState {
    markers: Vec<Marker>,
    /// Edits the screen made, for the next client tick to send.
    outgoing: Vec<Edit>,
    next: i64,
}

static CLIENT: Mutex<ClientState> = Mutex::new(ClientState {
    markers: Vec::new(),
    outgoing: Vec::new(),
    next: 0,
});

pub fn client_markers() -> Vec<Marker> {
    CLIENT.lock().unwrap().markers.clone()
}

/// The server sent the player's markers.
pub fn client_set(markers: Vec<Marker>) {
    CLIENT.lock().unwrap().markers = markers;
}

fn client_edit(edit: Edit) {
    let mut c = CLIENT.lock().unwrap();
    let mut atlas = Atlas {
        markers: std::mem::take(&mut c.markers),
    };
    atlas.apply(&edit);
    c.markers = atlas.markers;
    c.outgoing.push(edit);
}

/// A new id: the time in nanoseconds with a counter, unlikely ever to meet another.
fn new_id() -> i64 {
    let mut c = CLIENT.lock().unwrap();
    c.next += 1;
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as i64);
    t.wrapping_add(c.next)
}

/// A new marker of the player's at `pos`; its id.
pub fn client_place(pos: [i32; 3], name: &str, style: Style) -> i64 {
    let id = new_id();
    client_edit(Edit::Put(Marker {
        id,
        name: clean_name(name),
        pos,
        auto: false,
        style,
    }));
    id
}

pub fn client_marker(id: i64) -> Option<Marker> {
    CLIENT.lock().unwrap().markers.iter().find(|m| m.id == id).cloned()
}

pub fn client_rename(id: i64, name: &str) {
    if let Some(mut m) = client_marker(id) {
        m.name = clean_name(name);
        client_edit(Edit::Put(m));
    }
}

pub fn client_restyle(id: i64, style: Style) {
    if let Some(mut m) = client_marker(id)
        && m.style != style
    {
        m.style = style;
        client_edit(Edit::Put(m));
    }
}

pub fn client_remove(id: i64) {
    client_edit(Edit::Remove(id));
}

/// The edits to send, oldest first.
pub fn take_outgoing() -> Vec<Edit> {
    std::mem::take(&mut CLIENT.lock().unwrap().outgoing)
}

pub fn client_clear() {
    let mut c = CLIENT.lock().unwrap();
    c.markers.clear();
    c.outgoing.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: i64, name: &str) -> Marker {
        Marker {
            id,
            name: name.into(),
            pos: [1, 2, 3],
            auto: id < 0,
            style: Style::parse(Some("house"), Some("cyan")),
        }
    }

    #[test]
    fn markers_saved_before_styles_load_unchanged_with_the_default() {
        let old: Compound = [(
            "markers".into(),
            Tag::List(vec![Tag::Compound(
                [
                    ("id".into(), Tag::Long(7)),
                    ("name".into(), Tag::String("Home".into())),
                    ("x".into(), Tag::Int(-20000)),
                    ("y".into(), Tag::Int(70)),
                    ("z".into(), Tag::Int(-5)),
                    ("auto".into(), Tag::Byte(0)),
                ]
                .into(),
            )]),
        )]
        .into();
        let want = Marker {
            id: 7,
            name: "Home".into(),
            pos: [-20000, 70, -5],
            auto: false,
            style: Style::default(),
        };
        assert_eq!(decode(&old).unwrap().markers, vec![want]);
    }

    #[test]
    fn an_edit_without_a_style_keeps_the_markers_own() {
        let mut a = Atlas {
            markers: vec![m(1, "A")],
        };
        let plain = |id, name: &str| {
            Edit::PutPlain(Marker {
                style: Style::default(),
                ..m(id, name)
            })
        };
        assert!(a.apply(&plain(1, "B")));
        assert_eq!((a.markers[0].name.as_str(), a.markers[0].style), ("B", m(1, "").style));
        assert!(!a.apply(&plain(1, "B")));
        assert!(a.apply(&plain(2, "New")));
        assert_eq!(a.markers[1].style, Style::default());
    }

    #[test]
    fn an_atlas_saves_and_loads_its_markers() {
        let atlas = Atlas {
            markers: vec![m(1, "Home"), m(-7, "")],
        };
        assert_eq!(decode(&encode(&atlas).unwrap()).unwrap(), atlas);
    }

    #[test]
    fn a_player_changes_only_their_own_markers() {
        let atlas = Atlas {
            markers: vec![m(1, "Home"), m(-7, "Village")],
        };
        assert_eq!(Edit::Remove(1).of_player(&atlas), Some(Edit::Remove(1)));
        assert_eq!(Edit::Remove(-7).of_player(&atlas), None);
        assert_eq!(Edit::Put(m(-7, "Mine")).of_player(&atlas), None);
        // One that claims to be a structure's is the player's own.
        let own = Marker { auto: false, ..m(-9, "Fake") };
        assert_eq!(Edit::Put(m(-9, "Fake")).of_player(&atlas), Some(Edit::Put(own)));
    }

    #[test]
    fn structures_leave_the_players_own_markers_their_room() {
        let mut a = Atlas::default();
        for i in 1..=MAX_MARKERS as i64 {
            assert!(a.apply(&Edit::Put(m(i, "A"))));
        }
        assert!(!a.apply(&Edit::Put(m(9999, "A"))));
        assert!(a.apply(&Edit::Put(m(-1, "Village"))));
    }

    #[test]
    fn edits_add_rename_and_remove() {
        let mut a = Atlas::default();
        assert!(a.apply(&Edit::Put(m(1, "A"))));
        assert!(!a.apply(&Edit::Put(m(1, "A"))));
        assert!(a.apply(&Edit::Put(m(1, "B\u{7}"))));
        assert_eq!(a.markers[0].name, "B");
        assert!(a.apply(&Edit::Remove(1)));
        assert!(!a.apply(&Edit::Remove(1)));
    }
}

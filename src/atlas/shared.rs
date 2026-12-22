//! What the Atlas keeps for the whole world rather than one player: Atlas Records' snapshots and
//! Atlas Link groups, in `horizon-mod-data/ringworld/atlas.json` of the world.

use super::icons::Style;
use super::markers::Marker;
use mod_api::{ConfigPath, ServerHost, serde_json};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Mutex;

const FILE: &str = "atlas.json";

/// A snapshot of a player's markers, kept by an Atlas Records item's id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Records {
    pub owner: u128,
    pub owner_name: String,
    pub markers: Vec<Marker>,
}

/// Players whose markers stay in step, and the markers they share (so a member who was away gets
/// what changed meanwhile when they come back).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: i64,
    pub members: Vec<(u128, String)>,
    pub markers: Vec<Marker>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    pub next: i64,
    pub records: BTreeMap<i64, Records>,
    pub groups: Vec<Group>,
}

impl Shared {
    pub fn new_id(&mut self) -> i64 {
        self.next += 1;
        self.next
    }
    pub fn group_of(&self, player: u128) -> Option<&Group> {
        self.groups
            .iter()
            .find(|g| g.members.iter().any(|(p, _)| *p == player))
    }
    pub fn group_of_mut(&mut self, player: u128) -> Option<&mut Group> {
        self.groups
            .iter_mut()
            .find(|g| g.members.iter().any(|(p, _)| *p == player))
    }
}

fn marker_json(m: &Marker) -> Value {
    json!({
        "id": m.id, "name": m.name, "pos": m.pos, "auto": m.auto,
        "icon": m.style.icon.name(), "colour": m.style.colour.name(),
    })
}

fn marker_of(v: &Value) -> Option<Marker> {
    let pos = v.get("pos")?.as_array()?;
    Some(Marker {
        id: v.get("id")?.as_i64()?,
        name: v.get("name")?.as_str()?.to_owned(),
        pos: [
            pos.first()?.as_i64()? as i32,
            pos.get(1)?.as_i64()? as i32,
            pos.get(2)?.as_i64()? as i32,
        ],
        auto: v.get("auto").and_then(Value::as_bool).unwrap_or(false),
        // Records and groups made before markers had a style get the default.
        style: Style::parse(
            v.get("icon").and_then(Value::as_str),
            v.get("colour").and_then(Value::as_str),
        ),
    })
}

fn markers_of(v: Option<&Value>) -> Vec<Marker> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(marker_of).collect())
        .unwrap_or_default()
}

pub fn encode(s: &Shared) -> String {
    let records: serde_json::Map<String, Value> = s
        .records
        .iter()
        .map(|(id, r)| {
            (
                id.to_string(),
                json!({
                    "owner": format!("{:032x}", r.owner),
                    "owner_name": r.owner_name,
                    "markers": r.markers.iter().map(marker_json).collect::<Vec<_>>(),
                }),
            )
        })
        .collect();
    let groups: Vec<Value> = s
        .groups
        .iter()
        .map(|g| {
            json!({
                "id": g.id,
                "members": g.members.iter().map(|(p, n)| json!({"uuid": format!("{p:032x}"), "name": n})).collect::<Vec<_>>(),
                "markers": g.markers.iter().map(marker_json).collect::<Vec<_>>(),
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({"next": s.next, "records": records, "groups": groups}))
        .unwrap_or_default()
}

pub fn decode(text: &str) -> Shared {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Shared::default();
    };
    let uuid = |v: Option<&Value>| v.and_then(Value::as_str).and_then(|s| u128::from_str_radix(s, 16).ok());
    let mut s = Shared {
        next: v.get("next").and_then(Value::as_i64).unwrap_or(0),
        ..Shared::default()
    };
    if let Some(records) = v.get("records").and_then(Value::as_object) {
        for (id, r) in records {
            let (Ok(id), Some(owner)) = (id.parse::<i64>(), uuid(r.get("owner"))) else {
                continue;
            };
            s.records.insert(
                id,
                Records {
                    owner,
                    owner_name: r.get("owner_name").and_then(Value::as_str).unwrap_or("").to_owned(),
                    markers: markers_of(r.get("markers")),
                },
            );
        }
    }
    if let Some(groups) = v.get("groups").and_then(Value::as_array) {
        for g in groups {
            let Some(id) = g.get("id").and_then(Value::as_i64) else { continue };
            let members = g
                .get("members")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|m| {
                            Some((uuid(m.get("uuid"))?, m.get("name")?.as_str()?.to_owned()))
                        })
                        .collect()
                })
                .unwrap_or_default();
            s.groups.push(Group {
                id,
                members,
                markers: markers_of(g.get("markers")),
            });
        }
    }
    s
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

/// Run `f` on the world's shared Atlas data, loading it first; saved again when `f` says it changed.
pub fn with<R>(host: &mut dyn ServerHost, f: impl FnOnce(&mut Shared) -> (R, bool)) -> R {
    let mut guard = SHARED.lock().unwrap();
    if guard.is_none() {
        let loaded = ConfigPath::new(FILE)
            .ok()
            .and_then(|p| host.world_data_files().read(&p).ok())
            .and_then(|b| String::from_utf8(b).ok())
            .map(|t| decode(&t))
            .unwrap_or_default();
        *guard = Some(loaded);
    }
    let shared = guard.as_mut().unwrap();
    let (out, changed) = f(shared);
    if changed
        && let Ok(path) = ConfigPath::new(FILE)
        && let Err(e) = host.world_data_files().write(&path, encode(shared).as_bytes())
    {
        eprintln!("ringworld atlas: {FILE} not saved: {e:?}");
    }
    out
}

/// The world closed.
pub fn clear() {
    *SHARED.lock().unwrap() = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_groups_save_and_load() {
        let m = Marker {
            id: 5,
            name: "Home".into(),
            pos: [1, -2, 3],
            auto: false,
            style: Style::parse(Some("star"), Some("lime")),
        };
        let mut s = Shared::default();
        let id = s.new_id();
        s.records.insert(
            id,
            Records {
                owner: 0xABCDEF,
                owner_name: "Alex".into(),
                markers: vec![m.clone()],
            },
        );
        let group = s.new_id();
        s.groups.push(Group {
            id: group,
            members: vec![(1, "A".into()), (u128::MAX, "B".into())],
            markers: vec![m],
        });
        assert_eq!(decode(&encode(&s)), s);
        assert_eq!(s.group_of(u128::MAX).map(|g| g.id), Some(2));
    }

    #[test]
    fn a_record_made_before_styles_loads_and_merges() {
        use crate::atlas::{markers::Atlas, records};
        let s = decode(
            r#"{"next": 1, "groups": [], "records": {"1": {"owner": "ab", "owner_name": "Alex",
            "markers": [{"id": 5, "name": "Home", "pos": [1, -2, 3], "auto": false}]}}}"#,
        );
        let mut atlas = Atlas::default();
        assert_eq!(records::merge(&mut atlas, &s.records[&1].markers, records::Take::All, false), 1);
        let m = &atlas.markers[0];
        assert_eq!((m.name.as_str(), m.pos, m.style), ("Home", [1, -2, 3], Style::default()));
    }
}

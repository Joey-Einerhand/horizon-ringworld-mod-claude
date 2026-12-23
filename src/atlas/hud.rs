//! The compass at the top of the screen toward the marker a player chose to track in the Atlas.
//! Which marker that is lives on the server with the player, so it is still tracked the next time
//! they join.

use super::icons;
use super::map;
use super::markers::{self, Atlas, Marker};
use super::net;
use crate::structures::short_way;
use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, ClientHost, Compound, DrawContext, Holder,
    PlayerRef, ServerHost, Tag,
};
use std::sync::atomic::{AtomicI64, Ordering};

/// The client setting that shows the compass (`settings`).
pub const SETTING: &str = "compass";

/// The strip: its size, and the degrees it spans.
const STRIP_W: f32 = 182.0;
const STRIP_H: f32 = 11.0;
const SPAN: f32 = 180.0;
/// The HUD layer it is drawn after, and kept clear of.
pub const LAYER: &str = "minecraft:boss_overlay";

/// The marker tracked by this client's player; 0 for none.
static TRACKED: AtomicI64 = AtomicI64::new(0);

pub fn tracked() -> Option<i64> {
    Some(TRACKED.load(Ordering::Relaxed)).filter(|id| *id != 0)
}

/// The server said which marker is tracked.
pub fn set_tracked(id: i64) {
    TRACKED.store(id, Ordering::Relaxed);
}

/// The player tracks `id`, or nothing: shown at once, and the server told.
pub fn track(id: Option<i64>) {
    let id = id.unwrap_or(0);
    set_tracked(id);
    net::REQUESTS.lock().unwrap().push(net::Request::Track(id));
}

/// The way to look from `from` at `to`, in degrees as the game counts yaw (0 south, 90 west), and
/// how far it is along the ground: the short way round the ring.
pub fn heading(from: [f64; 3], to: [i32; 3], circumference: i32) -> (f32, f64) {
    let dx = short_way(f64::from(to[0]) + 0.5 - from[0], circumference);
    let dz = f64::from(to[2]) + 0.5 - from[2];
    ((-dx).atan2(dz).to_degrees() as f32, dx.hypot(dz))
}

/// How far right of straight ahead `bearing` is for someone looking along `yaw`: -180 to 180.
pub fn offset(bearing: f32, yaw: f32) -> f32 {
    (bearing - yaw + 180.0).rem_euclid(360.0) - 180.0
}

/// A distance as the compass shows it.
pub fn distance_text(blocks: f64) -> String {
    let b = blocks.round() as i64;
    if b < 1000 { format!("{b} m") } else { format!("{:.1} km", b as f64 / 1000.0) }
}

/// Draw the compass, when a marker is tracked and the player is on the ring.
pub fn draw(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    if host.setting_bool(SETTING) == Some(false) {
        return;
    }
    let Some(ring) = map::ring() else { return };
    let Some(marker) = tracked().and_then(markers::client_marker) else { return };
    let Some(camera) = host.camera().filter(|c| c.dimension == crate::OVERWORLD) else { return };
    let (bearing, blocks) = heading(camera.position, marker.pos, ring.circumference as i32);
    let mid = (draw.size()[0] / 2.0).floor();
    // Under the boss bars, when there are any.
    let top = host.hud_layer_bounds(LAYER).map_or(4.0, |r| (r[1].max(r[3]) + 4.0).max(4.0));
    let left = mid - (STRIP_W / 2.0).floor();
    let at = |angle: f32| mid + offset(angle, camera.yaw) / SPAN * STRIP_W;
    let shown = |angle: f32| offset(angle, camera.yaw).abs() < SPAN / 2.0 - 4.0;
    draw.fill([left, top, STRIP_W, STRIP_H], 0x70000000);
    for i in 0..24 {
        let angle = i as f32 * 15.0;
        if i % 6 != 0 && shown(angle) {
            let tall = if i % 3 == 0 { 5.0 } else { 3.0 };
            draw.fill([at(angle).floor(), top + (STRIP_H - tall) / 2.0, 1.0, tall], 0x90FFFFFF);
        }
    }
    for (name, angle) in [("S", 0.0), ("W", 90.0), ("N", 180.0), ("E", 270.0)] {
        if shown(angle) {
            let w = draw.text_width(name);
            draw.text(name, [(at(angle) - w / 2.0).floor(), top + 2.0], 0xFFC8C8D0, false);
        }
    }
    // The marker's chip; at the strip's end, with an arrow, when it is out of its span.
    let off = offset(bearing, camera.yaw);
    let reach = SPAN / 2.0;
    let half = icons::CHIP / 2.0;
    let x = (mid + off.clamp(-reach, reach) / SPAN * STRIP_W - half).floor();
    let mut mesh = icons::Mesh::new();
    icons::chip_mesh(&mut mesh, [x, top - 1.0, icons::CHIP, icons::CHIP], marker.style, true, false);
    draw.triangles(&mesh);
    if off.abs() > reach {
        let (tip, y) = (off.signum(), top + STRIP_H / 2.0);
        let base = if tip > 0.0 { x + icons::CHIP + 1.0 } else { x - 1.0 };
        for k in 0..4 {
            let k = k as f32;
            let px = if tip > 0.0 { base + k } else { base - k - 1.0 };
            draw.fill([px, y - (3.5 - k), 1.0, 7.0 - 2.0 * k], 0xFFFFFFFF);
        }
    }
    let far = distance_text(blocks);
    let line = if marker.name.is_empty() { far } else { format!("{}  {far}", marker.name) };
    let w = draw.text_width(&line);
    draw.text(&line, [(mid - w / 2.0).floor(), top + STRIP_H + 3.0], 0xFFFFFFFF, true);
}

// --- On the server ---

fn encode(id: &i64) -> Result<Compound, AttachmentError> {
    Ok([("id".into(), Tag::Long(*id))].into())
}

fn decode(data: &Compound) -> Result<i64, AttachmentError> {
    Ok(match data.get(&"id".into()) {
        Some(Tag::Long(id)) => *id,
        _ => 0,
    })
}

/// The marker a player tracks, saved with them; 0 for none. Apart from their atlas, which linked
/// players share.
static TRACKED_BY: AttachmentType<i64> = AttachmentType {
    namespace: crate::MOD_ID,
    name: "atlas_tracked",
    default: || 0,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: true,
    sync: false,
};

/// Keep what `player` tracks.
pub fn store(host: &mut dyn ServerHost, player: PlayerRef, id: i64) {
    if let Err(e) = TRACKED_BY.set(host, Holder::Player(player.uuid()), id) {
        eprintln!("ringworld atlas: tracked marker not saved: {e:?}");
    }
}

/// Tell `player`'s client what they track.
pub fn send(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(t) = net::TOKENS.get() else { return };
    let id = TRACKED_BY.get(host, Holder::Player(player.uuid())).unwrap_or_default();
    if let Err(e) = t.tracked.send(host, player, &net::Track { id })
        && !net::unsupported(&e)
    {
        eprintln!("ringworld atlas: tracked marker not sent: {e:?}");
    }
}

/// Point `player`'s compass at `marker` unless it points at a marker they still have.
pub fn track_if_idle(host: &mut dyn ServerHost, player: PlayerRef, atlas: &Atlas, marker: &Marker) {
    let now = TRACKED_BY.get(host, Holder::Player(player.uuid())).unwrap_or_default();
    if now != marker.id && !atlas.markers.iter().any(|m| m.id == now) {
        store(host, player, marker.id);
        send(host, player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_are_the_games_yaw() {
        let from = [0.5, 70.0, 0.5];
        for (to, want) in [([0, 0, 10], 0.0), ([-10, 0, 0], 90.0), ([10, 0, 0], -90.0)] {
            let (yaw, far) = heading(from, to, 4096);
            assert!((yaw - want).abs() < 1e-3, "{to:?}: {yaw}");
            assert_eq!(far, 10.0);
        }
        assert!((heading(from, [0, 0, -10], 4096).0.abs() - 180.0).abs() < 1e-3);
    }

    #[test]
    fn the_seam_is_crossed_the_short_way_from_any_lap() {
        // 10 blocks before the seam, a marker 10 blocks past it: east, not nearly a lap west.
        for lap in [-2.0, 0.0, 3.0] {
            let (yaw, far) = heading([4086.5 + lap * 4096.0, 70.0, 0.5], [10, 0, 0], 4096);
            assert!((yaw + 90.0).abs() < 1e-3);
            assert_eq!(far, 20.0);
        }
    }

    #[test]
    fn offsets_take_the_short_turn() {
        assert_eq!(offset(-170.0, 170.0), 20.0);
        assert_eq!(offset(170.0, -170.0), -20.0);
        // A yaw the player has wound up over many turns.
        assert_eq!(offset(90.0, 720.0), 90.0);
    }

    #[test]
    fn distances_read_short() {
        assert_eq!(distance_text(0.4), "0 m");
        assert_eq!(distance_text(999.4), "999 m");
        assert_eq!(distance_text(1250.0), "1.2 km");
    }

    #[test]
    fn what_is_tracked_saves_and_loads() {
        assert_eq!(decode(&encode(&-7).unwrap()).unwrap(), -7);
        assert_eq!(decode(&Compound::default()).unwrap(), 0);
    }
}

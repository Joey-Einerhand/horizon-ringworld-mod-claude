// Players near each other on one lap: a support module the launcher compiles into the game crate beside the moving
// of entities (horizon-mod.toml, `[[native.module]] laps`). What is decided is the mod's (src/ring/view.rs); here
// it is done to the server's record of each player.

use super::Game;
use horizon_client::lan::{
    guest::{Guest, InboxItem},
    hub::Hub,
};
use horizon_protocol::packets::play::Serverbound as S;
use mod_api::PassageCrossRefusal as Refusal;
use mod_ringworld::{generator::ring_circumference, ring::view};

const OVERWORLD: &str = "minecraft:overworld";

/// Has the server hold a player's packet this tick while the client of one of them counts X on another lap than the
/// server: it stops at the first, and [`hear`] runs before it goes on. Otherwise nothing is held.
pub fn hold(hub: &mut Hub) {
    let Some(c) = ring_circumference() else { return };
    hub.packets_listened |= hub
        .guests
        .iter()
        .any(|g| *g.dimension == *OVERWORLD && view::other_lap(g.uuid, g.position[0], c));
}

/// Whether a mod wants to hear the packets themselves.
fn listened() -> bool {
    use mod_api::HookId;
    [HookId::ServerboundPacket, HookId::ServerboundPacketBody].into_iter().any(mod_api::__private::listened)
}

/// Lets a held packet go on by itself when no mod wants to hear it; false when one does, and the game asks it.
pub fn passed(game: &mut Game<'_>, conn: u32) -> bool {
    if listened() {
        return false;
    }
    let Some(host) = game.lan.as_mut() else { return true };
    let packet = host.hub.heard_packet(conn).map(|(_, packet)| packet.clone());
    host.hub.rule_packet(conn, false);
    let i = host.hub.guests.iter().position(|g| g.conn == conn);
    if let (Some(mut packet), Some(i)) = (packet, i) {
        let g = &host.hub.guests[i];
        if let Some(c) = ring_circumference().filter(|_| *g.dimension == *OVERWORLD) {
            near(&mut packet, g.position[0], c);
        }
        if let Some(inbox) = host.hub.guests.inbox_mut(i) {
            inbox.push_front(InboxItem::Kept(packet, None));
        }
    }
    true
}

/// The places the players' clients name, on the lap the server has each player on. Before the server reads them.
pub fn hear(hub: &mut Hub) {
    let Some(c) = ring_circumference() else { return };
    for i in 0..hub.guests.len() {
        let g = &hub.guests[i];
        if *g.dimension != *OVERWORLD || g.inbox.is_empty() {
            continue;
        }
        let at = g.position[0];
        let Some(inbox) = hub.guests.inbox_mut(i) else { continue };
        for item in inbox.iter_mut() {
            if let InboxItem::Packet(packet, _) = item {
                near(packet, at, c);
            }
        }
    }
    // All that came this tick is seen to: no more need be held.
    hub.packets_listened = listened();
}

fn near(packet: &mut S, at: f64, c: i32) {
    // Not a number, or out of the world: the server's to refuse.
    let exact = |x: &mut f64| {
        if x.abs() < 3.0e7 {
            *x += f64::from(view::shift_near(*x, at, c));
        }
    };
    let block = |x: &mut i32| {
        if x.unsigned_abs() < 30_000_000 {
            *x += view::shift_near(f64::from(*x) + 0.5, at, c);
        }
    };
    match packet {
        S::MovePlayerPos(p) => exact(&mut p.x),
        S::MovePlayerPosRot(p) => exact(&mut p.x),
        S::AcceptTeleportation(p) => exact(&mut p.x),
        S::MoveVehicle(p) => exact(&mut p.position[0]),
        S::UseItemOn(p) => block(&mut p.pos[0]),
        // Digging: starting, another face, stopping, done. The others name no place and say 0, 0, 0.
        S::PlayerAction(p) if (0..=3).contains(&p.action) => block(&mut p.pos[0]),
        S::PickItemFromBlock(p) => block(&mut p.pos[0]),
        S::SignUpdate(p) => block(&mut p.pos[0]),
        S::BlockEntityTagQuery(p) => block(&mut p.pos[0]),
        S::JigsawGenerate(p) => block(&mut p.pos[0]),
        S::SetCommandBlock(p) => block(&mut p.pos[0]),
        S::SetJigsawBlock(p) => block(&mut p.pos[0]),
        S::SetStructureBlock(p) => block(&mut p.pos[0]),
        S::SetTestBlock(p) => block(&mut p.pos[0]),
        S::TestInstanceBlockAction(p) => block(&mut p.pos[0]),
        _ => {}
    }
}

/// Moves whoever came near another player from a different lap to that player's, and whoever is alone to the
/// first. Between ticks.
pub fn fold(game: &mut Game<'_>) {
    let Some(c) = ring_circumference() else { return };
    let Some(host) = game.lan.as_ref() else { return };
    let hub = &host.hub;
    let mut who = Vec::new();
    let mut stands = Vec::new();
    for (i, g) in hub.guests.iter().enumerate() {
        if *g.dimension != *OVERWORLD || !g.placed {
            continue;
        }
        if g.awaiting_teleport.is_none() {
            view::follow(g.uuid, g.position[0], c);
        }
        let refusal = hub.passage_refusal(i);
        // The dead are nobody's company, and respawn elsewhere.
        if refusal == Some(Refusal::Dead) {
            continue;
        }
        let fixed = !matches!(refusal, None | Some(Refusal::Riding))
            || g.menu.is_some()
            || g.view_center.is_some()
            // A cast hook can't be moved along.
            || host.play.get(&g.conn).is_some_and(|p| p.hook.is_some());
        who.push((g.conn, g.vehicle));
        stands.push(view::Stand { uuid: g.uuid, x: g.position[0], fixed });
    }
    let mut folds = view::folds(&stands, c);
    // Whoever is halfway through a block finishes it first: the server knows the block by its place.
    while let Some(&(n, _)) = folds.iter().find(|(n, _)| !stands[*n].fixed && game.as_guest(who[*n].0, |g| g.left) == Some(true)) {
        stands[n].fixed = true;
        folds = view::folds(&stands, c);
    }
    for (n, shift) in folds {
        match who[n] {
            (conn, None) => walk_over(game, conn, shift),
            (_, Some(vehicle)) => ride_over(game, vehicle, shift),
        }
    }
}

fn walk_over(game: &mut Game<'_>, conn: u32, shift: i32) {
    let Some(host) = game.lan.as_mut() else { return };
    let Some(i) = host.hub.guests.iter().position(|g| g.conn == conn) else { return };
    host.hub.guests.update(i, |g| shift_chunks(g, shift / 16));
    let [x, y, z] = host.hub.guests[i].position;
    // The game's own quiet move: its packet moves the client by nothing.
    host.hub.follow_passage(i, [x + f64::from(shift), y, z], 0.0, |motion| motion);
}

/// A vehicle goes over with everyone in it.
fn ride_over(game: &mut Game<'_>, vehicle: u32, shift: i32) {
    let Some(epoch) = game.native_lifecycle.epoch() else { return };
    let mut riders = |game: &mut Game<'_>, chunks: i32| {
        let Some(host) = game.lan.as_mut() else { return };
        for i in 0..host.hub.guests.len() {
            if host.hub.guests[i].vehicle == Some(vehicle) {
                host.hub.guests.update(i, |g| {
                    shift_chunks(g, chunks);
                    // Where the vehicle last was: a boat that jumped a lap since would be put back, and stop.
                    for at in g.vehicle_good.iter_mut() {
                        at[0] += f64::from(chunks * 16);
                    }
                });
            }
        }
    };
    riders(game, shift / 16);
    let guests = |game: &Game<'_>| -> Vec<(usize, u128, f64)> {
        let guests = game.lan.iter().flat_map(|host| host.hub.guests.iter().enumerate());
        guests.filter(|(_, g)| g.vehicle == Some(vehicle)).map(|(i, g)| (i, g.uuid, g.position[0])).collect()
    };
    let aboard = guests(game);
    for &(_, uuid, x) in &aboard {
        view::hush(uuid, vehicle as i32, x + f64::from(shift));
    }
    if !game.entity_move_by(mod_api::EntityRef::new(epoch, vehicle), [shift, 0, 0]) {
        riders(game, -shift / 16);
        return;
    }
    // Their clients hear of no teleport (`view::hush`), so none is to answer one.
    if let Some(host) = game.lan.as_mut() {
        for (i, ..) in aboard {
            host.hub.guests.update(i, |g| g.awaiting_teleport = None);
        }
    }
}

/// The chunks a player has, on the lap they go to: they are the same chunks, so none is sent again.
fn shift_chunks(g: &mut Guest, by: i32) {
    let to = |(x, z): (i32, i32)| (x + by, z);
    g.sent_chunks = g.sent_chunks.drain().map(to).collect();
    g.far_sent_chunks = g.far_sent_chunks.drain().map(to).collect();
    g.watched = g.watched.drain().map(to).collect();
    g.referenced = g.referenced.drain().map(|(at, hash)| (to(at), hash)).collect();
    for at in g.chunk_queue.iter_mut().chain(g.far_queue.iter_mut()) {
        *at = to(*at);
    }
    g.center = g.center.map(to);
    g.center_sent = g.center_sent.map(to);
}

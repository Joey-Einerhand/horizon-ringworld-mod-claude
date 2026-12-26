//! The Ringworld advancements tab. The files in `data/ringworld/advancement/` only say how each one
//! looks: their criteria are `minecraft:impossible`, and this module grants them from the server tick.
//!
//! Seen It All lists every Overworld structure type as a criterion, so each one a player has come near
//! is saved (and counted on the screen) with their advancements. Which of them a world asks for differs:
//! once a player has every type the world planned, the rest, which it never promised, are granted too.

use crate::ring::{Ring, wall::Walls};
use crate::{OVERWORLD, atlas, planner};
use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, Identifier, PlayerRef, ServerHost, Tag,
};

/// Ticks between two looks at the players.
pub const CHECK_TICKS: u64 = 10;
/// And Even Further Beyond: this many blocks outside a wall.
const FAR_OUTSIDE: i32 = 150;
/// Seen It All: this near a structure's first chunk, in blocks.
const NEAR: f64 = 64.0;
/// The structures that always lie deep, and the height a player must be under to be near one: walking
/// the land over an ancient city is not coming near it.
const DEEP: [&str; 2] = ["minecraft:ancient_city", "minecraft:trial_chambers"];
const DEEP_BELOW: f64 = 40.0;

/// The furthest a player really travels between two looks: a boat on blue ice does 36 blocks in
/// `CHECK_TICKS`. A longer step is a teleport, a portal, a death or a flight.
const LONGEST_STEP: f64 = 40.0;
/// Steps shorter than this wait until they add up, so a player standing about writes nothing.
const SHORTEST_STEP: f64 = 1.0;

/// A stretch walked without a break: its length is how far round the ring it reaches, and walking back
/// shortens it. A move by whole laps moves all of it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Trail {
    start: f64,
    end: f64,
}

impl Trail {
    fn length(&self) -> f64 {
        (self.end - self.start).abs()
    }
}

/// How far round the ring a player has walked. A break (a death, a portal, a teleport, a flight) starts
/// a new trail and sets the old one aside: back where it broke off, the player picks it up again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lap {
    now: Option<Trail>,
    aside: Option<Trail>,
}

impl Lap {
    /// The player is on foot or riding at `x`. True when anything changed.
    fn walk(&mut self, x: f64, circumference: f64) -> bool {
        match &mut self.now {
            Some(t) if (x - t.end).abs() < SHORTEST_STEP => return false,
            Some(t) if (x - t.end).abs() <= LONGEST_STEP => t.end = x,
            // The same place on another lap: the server moved them there (src/laps_native.rs), trail and all.
            Some(t) if ring_offset(x - t.end, circumference).abs() <= LONGEST_STEP => {
                let start = x - ring_offset(x - t.end, circumference) - (t.end - t.start);
                *t = Trail { start, end: x };
            }
            broken => {
                let old = broken.replace(Trail { start: x, end: x });
                // Only the longest is worth going back for.
                if let Some(old) = old
                    && self.aside.is_none_or(|a| old.length() >= a.length())
                {
                    self.aside = Some(old);
                }
            }
        }
        if let (Some(now), Some(aside)) = (self.now, self.aside) {
            let off = ring_offset(x - aside.end, circumference);
            if now.length() >= aside.length() {
                self.aside = None;
            } else if off.abs() <= LONGEST_STEP {
                // The player may be laps away from where they were by their own X: the trail moves along.
                self.now = Some(Trail { start: x - off - (aside.end - aside.start), end: x });
                self.aside = None;
            }
        }
        true
    }

    fn complete(&self, circumference: f64) -> bool {
        self.now.is_some_and(|t| t.length() >= circumference)
    }
}

/// `dx` the short way round the ring, signed.
fn ring_offset(dx: f64, circumference: f64) -> f64 {
    (dx + circumference / 2.0).rem_euclid(circumference) - circumference / 2.0
}

fn encode(lap: &Lap) -> Result<Compound, AttachmentError> {
    let mut data = Compound::default();
    for (name, trail) in [("now", lap.now), ("aside", lap.aside)] {
        if let Some(t) = trail {
            let ends = vec![Tag::Double(t.start.to_bits()), Tag::Double(t.end.to_bits())];
            data.insert(name.into(), Tag::List(ends));
        }
    }
    Ok(data)
}

fn decode(data: &Compound) -> Result<Lap, AttachmentError> {
    let trail = |name: &str| match data.get(&name.into()) {
        None => Ok(None),
        Some(Tag::List(ends)) => match ends.as_slice() {
            [Tag::Double(start), Tag::Double(end)] => {
                Ok(Some(Trail { start: f64::from_bits(*start), end: f64::from_bits(*end) }))
            }
            _ => Err(AttachmentError::Decode),
        },
        Some(_) => Err(AttachmentError::Decode),
    };
    Ok(Lap { now: trail("now")?, aside: trail("aside")? })
}

/// Each player's lap, saved with them and kept through death.
static LAP: AttachmentType<Lap> = AttachmentType {
    namespace: crate::MOD_ID,
    name: "lap",
    default: || Lap { now: None, aside: None },
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: true,
    sync: false,
};

/// The advancements a player standing at `pos` in the Overworld gets for where they stand.
fn standing(walls: &Walls, pos: [f64; 3]) -> Vec<&'static str> {
    let [x, y, z] = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
    let depth = walls.ring.depth(z);
    let mut earned = Vec::new();
    if walls.ring.in_wall(z) && y >= walls.standing_top(x, depth) {
        earned.push("on_the_wall");
    }
    if depth < 0 {
        earned.push("beyond_the_wall");
    }
    if -depth >= FAR_OUTSIDE {
        earned.push("and_even_further_beyond");
    }
    earned
}

/// Whether `pos` is near the structure `id` planned to start in `chunk`.
fn near(ring: &Ring, id: &str, chunk: [i32; 2], pos: [f64; 3]) -> bool {
    if DEEP.contains(&id) && pos[1] >= DEEP_BELOW {
        return false;
    }
    // From the player to the chunk's nearest edge, on each axis.
    let centre = chunk.map(|c| f64::from(c * 16 + 8));
    let dx = (ring_offset(pos[0] - centre[0], f64::from(ring.circumference)).abs() - 8.0).max(0.0);
    let dz = ((pos[2] - centre[1]).abs() - 8.0).max(0.0);
    dx.hypot(dz) <= NEAR
}

fn id(name: &str) -> Option<Identifier> {
    Identifier::from_parts(crate::MOD_ID, name).ok()
}

/// Grant all of `name`; the game does nothing for one the player already has.
fn grant(host: &mut dyn ServerHost, player: PlayerRef, name: &str) {
    if let Some(id) = id(name) {
        player.award_advancement(host, &id, None);
    }
}

/// Whether there is nothing left to grant: the player has it, or a data pack took it out.
fn finished(host: &mut dyn ServerHost, player: PlayerRef, name: &str) -> bool {
    id(name).and_then(|id| player.advancement_progress(host, &id)).is_none_or(|p| p.done)
}

/// Look at every player of a ring world; called every `CHECK_TICKS`.
pub fn check(host: &mut dyn ServerHost, ring: Ring) {
    let walls = Walls::new(ring);
    let plan = planner::current().unwrap_or_default();
    for player in host.players().server_players() {
        grant(host, player, "root");
        if !finished(host, player, "cartographer")
            && atlas::server::atlas_of(host, player).markers.iter().any(|m| !m.auto)
        {
            grant(host, player, "cartographer");
        }
        // The rest is about where in the Overworld the player's body is.
        let entity = player.entity();
        if player.dimension(&*host).is_none_or(|d| d.to_string() != OVERWORLD)
            || player.is_spectator(&*host) != Some(false)
            || entity.is_alive(&*host) != Some(true)
        {
            continue;
        }
        let Some(pos) = entity.position(&*host) else {
            continue;
        };
        let flying = player.abilities(&*host).is_some_and(|a| a.flying)
            || host.living(entity).and_then(|l| l.is_gliding(&*host)) == Some(true);
        if !flying {
            if entity.on_ground(&*host) == Some(true) {
                for name in standing(&walls, pos) {
                    grant(host, player, name);
                }
            }
            walk_lap(host, player, pos[0], f64::from(ring.circumference));
        }
        see_structures(host, player, &ring, &plan, pos);
    }
}

fn walk_lap(host: &mut dyn ServerHost, player: PlayerRef, x: f64, circumference: f64) {
    if finished(host, player, "full_circle") {
        return;
    }
    let holder = Holder::Player(player.uuid());
    let mut lap = LAP.get_existing(host, holder).ok().flatten().unwrap_or_default();
    if !lap.walk(x, circumference) {
        return;
    }
    if lap.complete(circumference) {
        grant(host, player, "full_circle");
        // Taken back by a command, it is walked afresh.
        lap = Lap::default();
    }
    if let Err(e) = LAP.set(host, holder, lap) {
        eprintln!("ringworld advancements: lap not saved: {e:?}");
    }
}

fn see_structures(host: &mut dyn ServerHost, player: PlayerRef, ring: &Ring, plan: &planner::Plan, pos: [f64; 3]) {
    let seen: Vec<&str> = plan
        .planned
        .iter()
        .filter(|p| near(ring, &p.structure, p.chunk, pos))
        .map(|p| p.structure.as_str())
        .collect();
    if seen.is_empty() {
        return;
    }
    let Some(id) = id("seen_it_all") else { return };
    for structure in seen {
        player.award_advancement(host, &id, Some(structure));
    }
    let Some(progress) = player.advancement_progress(host, &id) else {
        return;
    };
    let missing = progress
        .criteria
        .iter()
        .any(|c| c.obtained_at.is_none() && plan.planned.iter().any(|p| p.structure == c.name));
    if !missing && !progress.done {
        player.award_advancement(host, &id, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::Value;

    const C: f64 = 2048.0;

    /// Walks `lap` from `from` to `to` in steps of `step`.
    fn go(lap: &mut Lap, from: f64, to: f64, step: f64) {
        let n = ((to - from).abs() / step) as i32;
        for k in 0..=n {
            lap.walk(from + (to - from).signum() * step * f64::from(k), C);
        }
        lap.walk(to, C);
    }

    #[test]
    fn a_lap_is_the_whole_ring_either_way() {
        for way in [1.0, -1.0] {
            let mut lap = Lap::default();
            go(&mut lap, 100.0, 100.0 + way * (C - 2.0), 3.0);
            assert!(!lap.complete(C));
            go(&mut lap, 100.0 + way * (C - 2.0), 100.0 + way * C, 1.0);
            assert!(lap.complete(C));
        }
    }

    #[test]
    fn walking_back_subtracts() {
        let mut lap = Lap::default();
        for _ in 0..10 {
            go(&mut lap, 0.0, 1000.0, 5.0);
            go(&mut lap, 1000.0, 0.0, 5.0);
        }
        assert_eq!(lap.now.unwrap().length(), 0.0);
        assert!(!lap.complete(C));
    }

    #[test]
    fn slow_steps_add_up() {
        let mut lap = Lap::default();
        go(&mut lap, 0.0, 50.0, 0.25);
        assert_eq!(lap.now.unwrap().length(), 50.0);
    }

    #[test]
    fn a_teleport_adds_nothing() {
        let mut lap = Lap::default();
        go(&mut lap, 0.0, 500.0, 5.0);
        // Over and over the same stretch, and a jump of a lap: never a lap walked.
        for _ in 0..10 {
            go(&mut lap, 0.0, 500.0, 5.0);
        }
        lap.walk(500.0 + 3.0 * C, C);
        assert!(!lap.complete(C));
        assert_eq!(lap.now.unwrap().length(), 500.0);
    }

    #[test]
    fn a_broken_lap_goes_on_where_it_broke_off() {
        let mut lap = Lap::default();
        go(&mut lap, 0.0, 1500.0, 5.0);
        // Dead, back at the spawn, and to the same place the other way round.
        go(&mut lap, 0.0, -500.0, 5.0);
        assert_eq!(lap.aside.unwrap().length(), 1500.0);
        go(&mut lap, -500.0, 1500.0 - C, 4.0);
        assert_eq!(lap.aside, None);
        assert!(!lap.complete(C));
        // On from there, by an X a lap lower than the one it was walked at.
        go(&mut lap, 1500.0 - C, 5.0, 5.0);
        assert!(lap.complete(C));
    }

    #[test]
    fn a_move_to_another_lap_breaks_nothing() {
        let mut lap = Lap::default();
        go(&mut lap, 0.0, 1500.0, 5.0);
        // A shorter walk elsewhere, with the longer one set aside, carried on two laps down.
        go(&mut lap, 100.0, 400.0, 5.0);
        lap.walk(403.0 - 2.0 * C, C);
        assert_eq!(lap.now.unwrap().length(), 303.0);
        assert_eq!(lap.aside.unwrap().length(), 1500.0);
        go(&mut lap, 403.0 - 2.0 * C, 500.0 - 2.0 * C, 5.0);
        assert_eq!(lap.now.unwrap().length(), 400.0);
    }

    #[test]
    fn a_lap_saves_and_loads() {
        let mut lap = Lap::default();
        assert_eq!(decode(&encode(&lap).unwrap()).unwrap(), lap);
        go(&mut lap, -3.5, -900.25, 5.0);
        go(&mut lap, 40.0, 60.0, 5.0);
        assert!(lap.now.is_some() && lap.aside.is_some());
        assert_eq!(decode(&encode(&lap).unwrap()).unwrap(), lap);
    }

    #[test]
    fn where_a_player_stands() {
        let walls = Walls::new(Ring::new(16384, 256, 213, 7).unwrap());
        // The middle of the wall is never chipped: its top block is at 148.
        assert_eq!(standing(&walls, [-5.5, 149.0, -117.5]), ["on_the_wall"]);
        assert!(standing(&walls, [-5.5, 148.0, -117.5]).is_empty());
        assert!(standing(&walls, [0.0, 149.0, 0.0]).is_empty());
        assert_eq!(standing(&walls, [0.0, 70.0, -128.5]), ["beyond_the_wall"]);
        assert_eq!(standing(&walls, [0.0, 70.0, 128.0]), ["beyond_the_wall"]);
        assert_eq!(standing(&walls, [0.0, 70.0, 276.5]), ["beyond_the_wall"]);
        for z in [277.5, -277.5] {
            assert_eq!(standing(&walls, [0.0, 70.0, z]), ["beyond_the_wall", "and_even_further_beyond"]);
        }
    }

    #[test]
    fn near_is_by_the_ring_and_deep_ones_are_met_below() {
        let ring = Ring::new(16384, 256, 213, 7).unwrap();
        let igloo = "minecraft:igloo";
        // Chunk 3 spans X 48..64.
        assert!(near(&ring, igloo, [3, 0], [128.0, 70.0, 8.0]));
        assert!(!near(&ring, igloo, [3, 0], [129.0, 70.0, 8.0]));
        // Laps on, and across the seam.
        assert!(near(&ring, igloo, [3, 0], [50.0 - 2.0 * 16384.0, 70.0, 8.0]));
        assert!(near(&ring, igloo, [3, 0], [16384.0 - 10.0, 70.0, 8.0]));
        assert!(!near(&ring, igloo, [3, 0], [50.0, 70.0, 100.0]));
        assert!(!near(&ring, DEEP[0], [3, 0], [50.0, 70.0, 8.0]));
        assert!(near(&ring, DEEP[0], [3, 0], [50.0, -30.0, 8.0]));
    }

    const FILES: [(&str, &str); 7] = [
        ("root", include_str!("../data/ringworld/advancement/root.json")),
        ("on_the_wall", include_str!("../data/ringworld/advancement/on_the_wall.json")),
        ("beyond_the_wall", include_str!("../data/ringworld/advancement/beyond_the_wall.json")),
        ("and_even_further_beyond", include_str!("../data/ringworld/advancement/and_even_further_beyond.json")),
        ("cartographer", include_str!("../data/ringworld/advancement/cartographer.json")),
        ("full_circle", include_str!("../data/ringworld/advancement/full_circle.json")),
        ("seen_it_all", include_str!("../data/ringworld/advancement/seen_it_all.json")),
    ];

    #[test]
    fn the_files_agree_with_each_other_and_the_lang_file() {
        let parse = |text: &str| mod_api::serde_json::from_str::<Value>(text).unwrap();
        let lang = parse(include_str!("../assets/ringworld/lang/en_us.json"));
        for (name, text) in FILES {
            let json = parse(text);
            for part in ["title", "description"] {
                let key = json["display"][part]["translate"].as_str().unwrap();
                assert_eq!(key, format!("advancements.ringworld.{name}.{part}"));
                assert!(lang[key].is_string(), "{key}");
            }
            match json["parent"].as_str() {
                Some(parent) => assert!(FILES.iter().any(|(n, _)| format!("ringworld:{n}") == parent), "{name}"),
                None => assert_eq!(name, "root"),
            }
            for (_, criterion) in json["criteria"].as_object().unwrap() {
                assert_eq!(criterion["trigger"], "minecraft:impossible");
            }
        }
        let tab = parse(include_str!("../data/ringworld/horizon/creative_tab/ringworld.json"));
        assert!(lang[tab["title"].as_str().unwrap()].is_string());
        for item in tab["items"].as_array().unwrap() {
            assert!(lang[format!("item.{}", item.as_str().unwrap().replace(':', "."))].is_string());
        }
    }
}

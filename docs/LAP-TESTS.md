# Seam and lap tests

The ring's land is stored once, but X keeps counting: on the default ring X 5 and X 16389 are the same place. So every
test here runs in three set-ups and must give the same result in each:

- **Same**: everyone on one lap, away from the seam. This is vanilla, the control.
- **Seam**: one on each side of X 0, on one lap (X -3 and X 3).
- **Laps**: side by side, but a lap or more apart in X (X -3 and X 16387; also 5 laps).

Where it says "two players", each of them does the action, not only the first.

## 1. Player against player
Melee and its knockback direction, sweep, shield, bow, crossbow, trident, snowball, egg, splash and lingering potion, wind
charge, TNT, fishing rod, ender pearl, lightning.

## 2. Two players, one mob
Melee by each, arrows and snowballs by each, feeding and breeding, shearing, milking, trading, leading, riding, name tags;
the mob must not jump between laps while both stand by it.

## 3. Mobs against players
Zombie, skeleton, creeper, spider, enderman, blaze, witch, warden: each targets and hurts the nearest player whatever their
lap, and changes target when the nearest player dies or leaves. Tamed wolf follows and defends its owner.

## 4. Spawning and despawning
- Hostile mobs spawn as often with the player on lap 0, 1, 5 and -3, and on both sides of the seam.
- Two players at one place on two laps get one player's worth of mobs, not two. Two players far apart get two.
- Mobs count once for the cap. Far mobs despawn; mobs near either player don't.
- Monster spawner and trial spawner start for a player on any lap, once. Phantoms, animals, fish.
- Nothing is there twice after a lap jump, a save and a reload.

## 5. The world's own clock
Crops, random ticks, furnaces, hoppers, redstone clocks, falling water: the same speed with one player on any lap and with
two players on two laps (not doubled, not stopped).

## 6. Blocks and things
Placing and breaking seen by both, one chest open by both, signs, doors, buttons, pistons and redstone across the seam, items
and experience picked up by each, minecarts and boats over the seam with a rider, beds and skipping the night, beacons, bells,
portals, sounds, particles.

## 7. Players to each other
In sight and at the right place, after walking over the seam, `/tp` to each other, a lap jump, death and respawn, a Nether trip,
leaving and joining, a pad. Locator bar points the short way. `@p`, `@a[distance=..10]`. No jump, reload or flicker on screen
when a player is moved to another lap.

## 8. The mods
Atlas, compass, tracked marker, telescope and every kind of disc from laps 1 and -3.

## Where
Single player, two players in one game (split screen), and a dedicated server with two separate games.

# Results for 0.1.1 (2026-12-26)

On a dedicated server, ring 16384 round, on the nightly of 2026-12-23, with test players that speak the game's protocol and with
the real game. 0.1.0 is what it was before.

| What | 0.1.0, on two laps | 0.1.1 |
| --- | --- | --- |
| Players hitting, shooting and healing each other | failed | as on one lap |
| Two players and one mob; mobs against players | mostly failed | as on one lap |
| Monsters around two players at one place | 143 | 70 (one player: 71) |
| Monsters at the seam, either side of it | 70 | 70 |
| Chests, menus, signs, beds, boats, digging, items | signs lost their text | as on one lap |
| Death, Nether trip, rejoining, twice round (ring 2048) | fine | fine, nothing jumps, no chunk sent twice |
| Save and restart with mobs on laps 0 and 1 and at the seam | not run | nothing lost, nothing double |
| Atlas, compass, telescope with its survey, every kind of disc, from other laps | not run | as on lap 0 |

Found on the way and fixed: digging in survival on another lap put the block back; a boat that changed lap stopped dead; the far
land overhead was missing on other laps.

Not the mod's: a player's wind charge flies through players on any lap (mended in newer Horizon), and signs, conduits, block
events and sculk sensors within 16 blocks past the seam (Horizon issue #29136).

Not run: two players in one game (split screen).

# The seamless seam: plan

Goal: walking (or flying, riding, throwing, flowing, pathing) east past `X = C - 1` arrives at `X = 0`
exactly as if crossing any chunk border. No teleport, no reload, no hitch; items, mobs, fluids,
redstone, light and structures cross too. Replaces today's stopgap (`fold_players` in `src/lib.rs`:
a per-tick `teleport_to` of players only).

This is the U2 "periodic levels" design (`docs/upstream/u2-periodic-levels-design.patch`, issue
horizon-rust/horizon#20413), now planned against the code at `ringworld/dev` (`003f4ed6c2`).

## The model (server canonical, client one chart)

- **Server stores canonically.** Every chunk, block entity, scheduled tick, POI and entity lives at
  `0 <= x < C`. A read or write at an alias (`x = C + 3`, chunk `C/16`) resolves to the canonical one
  (`rem_euclid`). Neighbour-walking code (light, fluids, redstone, pathfinding, explosions, features)
  keeps plain `x ± 1` and crosses the seam unknowingly.
- **Entities fold silently.** At the end of a level tick an entity outside `[0, C)` moves by `±C`
  with its vehicle and passengers, no teleport packet. Distances use the shortest periodic delta.
- **Each client sees one flat chart.** The server sends every chunk/entity/position to a player as the
  image nearest that player (`x + k·C`, `k` per player and per thing), and canonicalises what the
  player sends. The client stays an ordinary flat world: when the player walks to `x = 16390`, their
  client simply has chunks at 1024.., which are chunk 0.. on the server.

Horizon single player runs the same server on its own thread (`game/world/integrated.rs`); the window
joins through in-memory packets, so the per-player chart covers single player, LAN and dedicated.

## Engine parts (new branch `ringworld/periodic-levels` off main, merged into `ringworld/dev`)

1. **Where the period comes from.** `Game::level_period_x(dimension) -> Option<i32>` in the game
   crate (`None` in vanilla); the mod answers with a `[[native.mixin]]` (OVERWRITE + fingerprint).
   Stored on the level when it opens.
2. **`ChunkMap`** — `crates/horizon-client-render/src/chunk_map.rs:89`. Derefs to the raw
   `FxHashMap<(i32,i32), Arc<Chunk>>`; 68 files use it, ~330 `chunks.get(`/`contains_key(` sites.
   Give it the period: canonicalise keys in `get`/`get_mut`/`contains_key`/`get_key_value`, debug-assert
   no alias is inserted, `near`/`surrounded` count across the seam. Replace the `Deref` target with a
   newtype so raw map access can't bypass it (compile errors find the rest).
3. **Requests.** Streaming's plan (`streaming.rs`, `plan_update`) and the ticket tracker
   (`horizon-client/src/ticket_levels.rs`) canonicalise and dedupe wanted columns; generation, loading
   and saving only see canonical chunks (region files unchanged).
4. **Worldgen neighbourhoods.** Decoration's 3×3 and structure pieces' reach fetch neighbours by
   canonical key; a feature written at `x = -2` lands at `C - 2`. Structure starts keep non-canonical
   boxes and are referenced from every canonical chunk they touch.
5. **Position-keyed world maps** (block entities, chest openers, light edits, scheduled ticks, POIs):
   canonicalise at insert/lookup.
6. **Entities** (game crate): fold at end of level tick; section index canonical; tracking range,
   reach, explosions, projectile hits, AI path targets with the periodic delta.
7. **Network** (game crate, `game/network/…`, LAN `game/lan/{chunks,entity,tracking,hub}.rs`): per
   player, project outbound chunk/block/entity/position packets to the nearest image and canonicalise
   inbound positional packets; movement validation in the player's chart. Client receive path:
   `game/network/remote/apply_packet.rs` (no change needed if the server projects).
8. Later, in mod or engine: portals, spawn, maps, compasses, raids, villages (nearest image).

## Mod side

- `[[native.mixin]] ring-period` on `Game::level_period_x` → `Some(C)` for a ring Overworld.
- Delete `fold_players` once 6 works.
- The coordinate map already makes terrain repeat; with canonical storage the chunk at `C/16` *is*
  chunk 0, so underground differences (aquifer water, ore blobs, cave air seeded by real positions —
  13 % of cells in the 2026-11-24 test) disappear too.

## Tests (engine)

- `ChunkMap`: a block written at `x = C + 5` reads back at `5` and vice versa; alias insert asserts.
- Water placed at `C - 1` flows into `0`; redstone across the seam lights a lamp; a mob paths across.
- Save/reopen keeps every chunk canonical.
- No period: every existing test passes, no `bench` regression.

## In game (mod)

Walk across the seam with HUD on (no hitch, no loading), drop an item and throw it across, lead a mob
across, pour water across, check `horizon-ctl status` position continues past `C` on the client.

## Order

1 → 2 → 3 (server runs canonical; single player may already look seamless for blocks) → 5 → 6 → 7
(chart per player; the real "walk through") → 4 → tests → mod mixin → in-game check → U2 PR.

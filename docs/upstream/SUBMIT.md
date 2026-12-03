# Ready to submit to horizon-rust/horizon

Everything the mod needs from the engine, as pull requests to open or update once
horizon-rust/horizon is reachable again (it went 404 on 2026-11-24 under a spam rate limit).
Each branch is in `E:\horizon` and on the fork (`Joey-Einerhand/horizon`), every local head pushed on
2026-11-26, and all of them are merged into `ringworld/dev` (`f840c82044`), which is what the mod builds
against (dev doesn't have coordinate-map's newer main merge yet; merge it in when you next build
the engine).

Every branch is based on `origin/main` at `3e49ea536b` (world-warp is based on `2e7d2c6bb6`), the
last main we could fetch, except coordinate-map: on 2026-11-24 a maintainer (rdbtCVS) pushed to it a
merge of `origin/main` up to `9c197a46d6` and a `launcher/Cargo.lock` update; that is merged back in
(`5d68b89575`, `cargo check -p horizon-world --tests` clean). Expect the same on the other open PRs, so
fetch the fork's branch before pushing any of them (a partial clone needs
`git -c fetch.negotiationAlgorithm=noop fetch fork <branch>` there). Before posting anything:

1. `git fetch origin`, then on each branch run `git merge origin/main` (never rebase: maintainers may
   have pushed to the open PRs). Resolve, build, and rerun the touched crates' tests.
2. In WSL, run `mold -run python3 tools/pr_ready.py --base origin/main` with `CARGO_BUILD_JOBS=6`
   (see DEVELOPMENT.md "Upstream changes") and paste its block into Self-check.
3. Follow the posting rules: comments start with `🤖 Agent:`; a PR body ends with one
   `🤖 Agent: <model> via <tool>: <what>` line; no `Co-Authored-By` line in the commits; tick "Allow
   edits by maintainers"; don't mention the mod in other people's threads.
4. Push with
   `git -c credential.helper= -c "credential.helper=!'/c/Program Files/GitHub CLI/gh.exe' auth git-credential" push fork <branch>`.

| # | PR | Branch (head) | Size vs base | Issue | State |
|---|---|---|---|---|---|
| 1 | #20415 structure markers | `ringworld/structure-markers` (`122750197d`) | 12 files, +317 −8 | #20410 | open; nothing to change |
| 2 | #20416 coordinate map | `ringworld/coordinate-map` (`5d68b89575`) | 17 files, +578 −40 vs `9c197a46d6` | #20411 | open; hook move and the maintainer's main merge pushed |
| 3 | #20417 world warp | `ringworld/world-warp` (`0decf9bb12`) | 38 files, +750 −66 | #20412 | open; merge main, answer review |
| 4 | **new** periodic levels | `ringworld/periodic-levels` (`89198b50fc`) | 44 files, +1605 −129 | #20413 (proposal) | to open |
| 5 | **new** chunk shaper | `ringworld/chunk-shaper` (`4c49240ed8`) | 15 files, +330 −10 | none yet | issue + PR to open |
| 6 | **new** far lattice | `ringworld/far-lattice` (`0062d43105`) | 2 files, +112 −2 | none yet | issue + PR to open |

Merge order that avoids conflicts: 1, 2, 5, then 3 and 4 in any order; 6 stands alone (it touches only
`lod_grid` and the mod-density tests, and merged into dev without a conflict). 1, 2 and 5 each add the same two
`horizon-world` dependencies (`horizon-mod-api-macros`, `horizon-engine-slots`), and git merges the
identical lines cleanly. Both 2 and 5 edit `OverworldGenerator::for_world_with_settings`; the
resolved form is in `ringworld/dev` (commit `17c083ca09`):

```rust
let coordinate_map = super::coordinate_map::coordinate_map_for(dimension, seed);
let mut generator = Self::from_stem(data, seed, &stem, with_structures, regions, None, coordinate_map)?;
generator.chunk_shaper = super::chunk_shaper::chunk_shaper_for(dimension, seed);
Ok(generator)
```

---

## 1. #20415: structure markers

Nothing changes. `stronghold.rs` imports only public items, so a mod's mixin copy works as it is.
Merge main and rerun pr_ready only if main moved under it.

## 2. #20416: coordinate map

Push local commit `76e6c5ac6d`, which moves the hook to `worldgen::coordinate_map::coordinate_map_for`
in a module of its own. A mod's mixin copy takes its file's imports, and `generator.rs` imports private
modules. Then:

- update every place in the PR body that names `generator::coordinate_map_for`;
- rerun pr_ready and replace the Self-check block;
- post this comment:

> 🤖 Agent: Moved `coordinate_map_for` into its own module, `worldgen::coordinate_map` (76e6c5ac6d). A native mod's `[[native.mixin]]` copy of a replaceable function brings the imports of the file it lives in, and `generator.rs` imports private modules the copy can't reach; the new module imports only `std::sync::Arc`. Behaviour is unchanged.

## 3. #20417: world warp

1. Run `git merge origin/main`. Main added `pack: bool` to `WorldPost::jitter`. Resolve the call as
   `(window, on, pack, view_proj, camera, warp)`, pass `None` for the warp at main's new callers, and
   give the pack-only jitter path `motion: Zeroable::zeroed()` (as `ringworld/dev` `e99850fd37` does).
   Then rerun clippy and the render tests and push.
2. Post the eight review replies (`gh api repos/horizon-rust/horizon/pulls/20417/comments/<id>/replies -f body=...`),
   then resolve each thread:

| Comment id | Where | Reply |
|---|---|---|
| 4682199650 | entity.wgsl:139 (sky bends) | 🤖 Agent: Right. The sun, moon and End sky now draw through a new `vs_sky` entry that leaves the warp out, so they keep their flat positions. Clouds and lightning still bend: they sit in the world and must follow the curve (0decf9bb12). |
| 4682199666 | gfx.rs:8389 (TAA) | 🤖 Agent: Made warp-aware in 27c45f7832: the TAA uniform carries a `WarpedMotion` (this frame's inverse projection, the previous projection, the camera offset and both warps). The resolve unbends the depth point, moves it to the previous camera, and bends and projects it as that frame did. Unwarped frames keep the flat matrix. `warped_motion_finds_where_a_block_was_drawn_last_frame` checks every mix of warped and flat frames. |
| 4682199687 | gfx.rs:8488 (face buckets) | 🤖 Agent: Right: under a warp the solid-face eye is `None`, so every side is kept; flat frames cull as before (27c45f7832). |
| 4682199706 | gfx.rs:8572 (mesh shaders) | 🤖 Agent: Right: `mesh_frame` now also requires `frame.world_warp.is_none()` (27c45f7832). |
| 4682199719 | frame_gen.rs:376 (camera motion) | 🤖 Agent: Made warp-aware in 27c45f7832: `camera_motion` takes the frame's warp and hands the interpolation a `WarpedMotion`. `camera_motion_vector` reprojects through it when either frame is bent, and keeps the flat matrix otherwise. |
| 4682199741 | motion.wgsl:54 (object motion) | 🤖 Agent: Right: the previous position now moves to the previous camera first, then bends with the previous frame's warp and projects with that frame's own view-projection. Your example lands back on (84.1471, 45.9698, −5). Zero warp keeps the old path (27c45f7832). |
| 4682199753 | terrain.wgsl:62 (precision) | 🤖 Agent: Fixed in every copy (terrain, entity, border, primitives, motion, TAA and interpolation) and in `WorldWarp::point`: the height is now `2·e·sin²(a/2) + y·cos a`. `a_huge_radius_keeps_heights_a_block_apart` covers radius 134217728 (27c45f7832). |
| 4682199769 | terrain.wgsl:1117 (view_shrink) | 🤖 Agent: Right: outlines, debug lines and primitive lines now bend first and then shrink the bent point toward the eye (27c45f7832). |

3. Post this PR comment (on the findings outside the diff):

> 🤖 Agent: On the two findings outside the diff: `Game` asks `frame_world_warp` once, before its culls, and hands it to the renderer (`set_world_warp`), so `view_frustum` and the TAA billboard frustum bend with this frame's warp; mod world views stay flat. The hand and crosshair uniforms set no warp (27c45f7832).

4. Edit the description:
   - Replace "Not covered: sky, sun and stars (left to the mod) and GPU-driven culling under a warp."
     with "Not covered: the sky box, sun, moon and stars stay flat (left to the mod; clouds and
     lightning bend), and GPU-driven culling and mesh-shader terrain are off under a warp. TAA and
     frame generation reproject through the bend."
   - In Self-check, note which commits clippy and the tests were rerun on.
   - The r1000 cloud screenshots (`E:\pr-ready-logs\shots-clouds`) can go in Proof; you upload them.
   - Then consider asking `@coderabbitai review` again.

## 4. New: periodic levels

**Before opening:** #20413 is a `proposal(...)` issue, and a proposal isn't claimed. Post the comment
below on #20413 first and open the PR once a maintainer agrees (or open it as a draft that points
there, if they ask for code first).

> 🤖 Agent: I have an implementation of this proposal on the fork (`ringworld/periodic-levels`, 29 files, +1101 −106), tried in game on a ring world: walking across the seam both ways without a teleport, a block and water placed across it, an item picked up and a mob following. It keeps the proposal's model with one simplification: entities aren't folded. Storage is canonical, every entity keeps the X it walked to, and one more than half a period from every player moves to the nearest copy; each connection sends its player positions at the nearest copy. Shall I open it as a PR against this issue?

**Title:** `extra(mods,world): a level can repeat along X, stored once, each player sent the copy nearest them`

**Body:**

```markdown
## What and why

A level can now repeat along X: `game::periodic::level_period_x(dimension, seed)` answers `None` in
vanilla, and a native mod answers its period through a `[[native.mixin]]`. A ring world uses it so
that walking off one end of the level is walking onto the other, with no teleport.

Spec: #20413.

- **Storage is canonical.** On a periodic level, `ChunkMap` keeps every column at `0 <= x < period`.
  A key at any other copy names the stored column: `get`, `get_mut`, `mutate_chunk`, `insert`,
  `remove`, the attachments, `surrounded` and the fresh set all canonicalise, and the neighbour counts
  meet across the seam. The same holds for `World` writes (`set`, `set_stored` and the block-entity
  setters), `BlockEntities` (every position API), and `Ticks` (schedule, query and block events). Code
  that walks `x ± 1` (fluids, redstone, light, collision, pathing) crosses the seam unknowingly.
- **Streaming and tickets.** Streaming moves its areas to stored columns at each plan and tests
  ranges at the nearest copy (`Ranges.period`, `images`). `ChunkTickets` canonicalises its sources and
  adds a ticket's copy a period over near the seam, so the levels across the seam come out as on an
  endless level. Random-tick lists hold stored columns only.
- **Entities keep their X.** Players are never moved. Each tick, `rebase_periodic_entities` moves a
  non-player entity more than half a period from every player to the copy nearest the nearest one
  (too far to be seen going). Near a player everything shares one frame, so reach, pickup, targeting
  and pathing need nothing new. Entity saves bucket by stored chunk.
- **Each player sees one flat level.** `horizon_protocol::chart::Chart` rewrites about 23 positional
  clientbound packets on each connection to the copy nearest its player. It is hooked in
  `ConnWriter::for_client`, so it covers single player too. It follows its own connection's packets
  (`Login`/`Respawn` for the level, `PlayerPosition` for where the player stands, plus a per-tick
  `set_viewer`), so it can't fall a packet behind. The hub maps a world chunk key to each player's
  copy before routing block changes (`Hub::in_chart`). Inbound packets need no rewrite.
- **Worldgen across the seam.** Streaming's decoration and light neighbourhoods, its proto sweep and
  the decoration order (`DecorationOrder::blocked_stored`) name stored columns,
  and while a seam chunk decorates, its neighbour across the seam stands at its copy's position
  (`ProtoChunk::shift_x_chunks`, with its ticks, biomes, block entity data and entities) and goes
  back afterwards with what the features placed in it.
- **Chest loot at any copy.** Pending container loot and stack limits are kept at the stored
  position and read from any copy (`World::block_entity_extras`, `container_stack_limit`,
  `take_block_pending` and the command paths); read at the copy, a generated chest past the seam
  opened empty.
- **Block entities and sculk listeners at every copy.** Each block entity ticks at the copy nearest
  the players (`PeriodicView`, shared with entity rebasing): ticked at its stored position, a spawner,
  beacon, trial spawner or vault beside a player on another copy looked for players a period away.
  Sculk listeners are indexed at stored positions and an event looks them up a period either side,
  handing each over at its copy nearest the event. `/forceload query` names the stored column.
- **Players a lap apart.** On a periodic level the entity tracker measures X the short way round,
  reaches chunks the same way and checks the client holds its chart's copy of the entity's chunk, so
  two players at the same place in two copies see each other and the mobs around them.
- **Things kept at stored positions act in the players' copy.** Due block and fluid ticks run at the
  copy nearest the players (`Ticks::in_view`), as do moving pistons' pushes, so a pressure plate on a
  copy no longer lets go between presses and a piston on a copy pushes entities. Rebasing moves knots
  and the fences mobs and boats are leashed to with them. The Nether exit search reads each chunk's
  portal blocks at the copy searched. A player that goes half a period in a tick (a teleport by a lap)
  pairs its entities again. `/loot ... mine` reads its location at any copy.
- **Far terrain asks the stored copy.** Far terrain is drawn where the player is, which past the seam
  is another copy. `Streaming::lod_source` wraps the level's source (`streaming/periodic_lod.rs`) so
  every sample, detail request and observed chunk goes to the stored column and the answer comes back
  at the copy asked. Without it the generator decorated chunks at copy positions, seeded differently
  from the real ones: the far view showed villages and ruined portals that were gone once the real
  chunks loaded, and saved chunks were never read there.

Without a period nothing changes: the chart looks at no packet unless some level of the server
repeats, and every canonicalisation is a branch on 0.

Not covered: structure pieces across the seam (a piece's box is in one copy); a lodestone compass
aims at its target's raw position (the client knows no period).

## Kind

- [x] extra: Horizon-only, off by default

## Layer

Engine (`horizon-client-render`, `horizon-world`, `horizon-protocol`, `horizon-client-lib` lan/ticket
code) and the game crate (`game/world/periodic.rs`, the per-tick hooks). No new dependencies.

## Vanilla reference

Horizon-only. Vanilla's own paths (`ChunkMap`, `DistanceManager`, `ServerGamePacketListenerImpl`) are
unchanged when no level repeats.

## Self-check

<!-- pr_ready block -->

## Proof

In game on a ring world (period 16384) with the mod that answers the hook:
- sprinted east from x 16372 to 16403 and west from 8 to −15.7: continuous, on the ground, no
  teleport, the stored copy's terrain;
- `setblock 16408 110 2 gold_block` reads back at x 24; water set at 16383 flows to 16384 and shows at
  −1/0 from the stored side;
- a world saved with the player at x −15.7 (a copy below 0) loads with the player there;
- a new ring world is ready in 11 s and idles at one core once far terrain has filled in, and its seam
  chunks are decorated like any other (88 and 58 ore blocks
  in the two chunks meeting at x 0 against 55 and 68 further on);
- a ruined portal's chest at x −806 (a copy) keeps `minecraft:chests/ruined_portal` and fills when
  opened (it opened empty before);
- on a copy beside the seam (x −4, −2): a pig spawner spawns, a beacon gives Speed, a sculk sensor
  hears a plank placed beside it and one broken across the seam, and `/forceload query` sees the
  forced chunk (none of them did before);
- two players over LAN (offline mode): across the seam each sees the other where they stand and the
  blocks the other places on either side; a lap apart (x 4.5 and 16388.5) each sees the other and the
  guest sees the pigs around the host at its own copy (x ≈ 16385–16390; before, none);
- on a copy: a pressure plate with a pig on it stays pressed (it flickered), a leashed pig keeps its
  lead when it moves to the player's copy, a piston pushes an armor stand, and the way back from the
  Nether arrives at the copy's portal at x −104 instead of building another;
- far terrain past the seam (x −1600) draws the stored copy's structures, which stay when the real
  chunks load;
- a diamond item summoned at 16400 is picked up; a pig summoned at 16398 follows into the stored copy
  after the player goes back a lap.

Tests: `level::ticks::tests::a_due_tick_runs_in_the_copy_its_players_are_in`, `lan::entity::tests::a_periodic_level_tracks_the_short_way_round`, `periodic::tests::a_stored_block_ticks_in_the_copy_its_players_are_in`, `world::tests::a_chests_loot_is_found_from_every_copy`, `streaming::periodic_lod::tests` (2), `chunk_map::tests::a_periodic_map_names_one_column_by_every_copy`,
`ticket_levels::tests::tickets_reach_across_the_seam`, `chart::tests` (4), `periodic::tests`.

🤖 Agent: Claude Opus 5.5 via Claude Code: implemented the periodic levels, their tests and the in-game check.
```

**Proof screenshots:** `E:\pr-ready-logs\loop\seam-after.png` and `seam-west.png` (you upload them).

## 5. New: chunk shaper

**Issue first** (then claim it with `🤖 Agent: /claim`):

> **Title:** `extra(mods,worldgen): a mod can shape each chunk before it is lit, saved or sent`
>
> A mod that reshapes generated terrain (a ring world's void outside its band and its rim walls) can today only edit a chunk after it loads, a tick later. By then the server has sent the chunk to nearby players, so it flashes as normal terrain first. A replaceable `chunk_shaper_for(dimension, seed)` the generator applies as it finishes each chunk would let the shape go on before anyone sees it.
>
> 🤖 Agent: Claude Opus 5.5 via Claude Code: drafted this issue.

**Title:** `extra(mods,worldgen): a chunk shaper lays a mod's shape over each chunk the generator finishes`

**Body:**

```markdown
## What and why

`horizon_world::worldgen::chunk_shaper::chunk_shaper_for(dimension, seed)` is `#[replaceable]` and
answers `None`. The level's generator asks it once, and the vanilla generator lays the shaper's runs
(`horizon_core::chunk_shape::{ChunkShaper, ShapedRun}`: columns of one block's default state) over
each chunk as it finishes it (`ProtoChunk::shape`), before the chunk is lit, saved or sent. Runs
outside the chunk or its height are cut, unknown blocks are skipped, and the block-entity data of a
replaced block goes.

The shaper also keeps structures out of its shape: `ChunkShaper::keeps_piece(min, max)` (default:
every piece) is asked for each piece of every new structure start; refused pieces are left out and
a start whose first piece is refused goes (`structure::start::trim_starts`), so a ring's walls don't
cut houses in half.

Today a mod can only edit a chunk after it loads, a tick later, by which time players have been sent
it, so a reshaped chunk shows its generated terrain first. The hook lives in its own module, which
imports only `std::sync::Arc`, so a mod's mixin copy takes no private imports.

Fixes #<issue>.

## Kind

- [x] extra: Horizon-only, off by default

## Layer

Engine: `horizon-core` (the trait), `horizon-world` (hook, generator field, `ProtoChunk::shape`, structure start trimming),
`horizon-client-lib` (`vanillagen` applies it). `horizon-world` gains `horizon-mod-api-macros` and
`horizon-engine-slots`, as #20415/#20416 also add.

## Vanilla reference

Horizon-only.

## Self-check

<!-- pr_ready block -->

## Proof

`worldgen::generator::mod_terrain::tests::a_chunk_shaper_lays_its_runs_over_the_chunk` (daily, real
26.3 data): a run of air replaces stone, a gold run lands at its height, a run outside the chunk is
left out. `worldgen::generator::tests::a_chunk_shaper_keeps_structures_out_of_its_shape` (real
26.3 data): a shaper refusing pieces past the ancient city's first piece trims the start; refusing
its first piece drops it. In game on a ring world with the mod's shaper: 1682 chunks generated in a session, and the
mod's after-load pass (which reshapes any chunk not yet in shape) changed 0 blocks in them, where it
used to reshape each one after it had been sent.

🤖 Agent: Claude Opus 5.5 via Claude Code: implemented the chunk shaper hook and its test.
```

**Before opening #4:** `ringworld/periodic-levels` holds a temporary diagnostic commit
("DIAG: log why decoration doesn't start") that the next commit removes. The PR isn't open yet, so
squash or drop it then. It is on the fork since 2026-11-26, so that takes a force-push of the fork
branch: fine before the PR opens and nobody else builds on it, never after.

---

## 6. New: far lattice

**Issue first** (then claim it with `🤖 Agent: /claim`):

> **Title:** `bug(worldgen): far terrain moves a sharp density step up to 3 blocks from where chunks have it`
>
> `GeneratorWorker::lod_grid` samples the final density on a lattice 4 blocks apart and blends between the points, including the parts of the graph outside `interpolated`, which the chunk generator evaluates at every block. A step there (a steep cliff, a mod density function's wall) comes out up to 3 columns off in far tiles of 1 and 2 blocks a cell, so near far terrain shows terrain the chunks don't have, or leaves out terrain they do, until the real chunks load. Seen on a ring world as a one-block pillar of stone, dirt and grass standing in front of a wall in far terrain.
>
> 🤖 Agent: Claude Opus 5.5 via Claude Code: drafted this issue.

**Title:** `bug(worldgen): far tiles keep a density step where chunks have it`

**Body:**

```markdown
## What and why

`lod_grid` samples the final density on a lattice 4 blocks apart and blends between lattice points.
The chunk generator only interpolates the parts of the graph inside `interpolated`; the rest it
evaluates at each block. So a sharp step outside `interpolated` (a steep cliff, a mod density
function's wall) moved by up to 3 columns in far tiles of 1 and 2 blocks a cell, the tiles nearest
the player, and the near far view disagreed with the chunks it stands in for.

Now a column between lattice points whose four corners differ in height by more than two vertical
steps (16 blocks) is sampled on its own, a one-column volume through the same graph. Elsewhere
nothing changes. Tiles 4 blocks a cell and wider have every column on the lattice and are unaffected.

Fixes #<issue>.

**Cost.** This makes the narrowest far tiles slower to sample. `lod_grid_bench` (seed 0, 40 tiles,
release, Full far detail):

| Tile level | Cell width | Before | After |
|---|---|---|---|
| 0 | 1 block | 2.6 ms/tile | 2.8 ms/tile (+8 %) |
| 1 | 2 blocks | 4.4 ms/tile | 5.1 ms/tile (+16 %) |
| 2 | 4 blocks | 10.7 ms/tile | 12.3 ms/tile (bench tiles off the lattice; aligned in game) |

The cost grows with how much of a tile is steep: flat land pays nothing, mountains and walls pay
most. The outputs at levels 0 and 1 are unchanged on that seed. The obvious fix, sampling every
column of a narrow tile, cost 100 times as much (261 ms/tile at level 0), so it isn't that.

## Kind

- [x] bug: a crash or a breakage

## Layer

Engine: `horizon-world` (`worldgen/generator.rs`, `lod_grid`). No new dependencies.

## Vanilla reference

Vanilla has no far terrain. The chunk generator it is checked against is `NoiseChunk`'s split:
`interpolated` parts cell-interpolated, the rest per block.

## Self-check

<!-- pr_ready block -->

## Proof

`worldgen::generator::mod_density_tests::narrow_far_cells_keep_a_step_where_chunks_have_it`: a mod
density function with a wall at z <= 1 (top 151 there, 71 past it); chunk fill and far tiles 1 and 2
blocks a cell put every column's surface at the same height. It fails before the change (far terrain
1 block a cell at 0 1) and passes after; the other five mod-density tests still pass. In game on a ring
world, the one-block pillar of stone, dirt and grass that flashed in front of the far walls is gone
(with the mod's own workaround removed).

🤖 Agent: Claude Opus 5.5 via Claude Code: found the cause, implemented the fix, its test and the measurements.
```

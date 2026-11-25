# Upstream drafts for Horizon

**Current state and what to post: [SUBMIT.md](SUBMIT.md)** (five PRs, 2026-11-25). The text below is the
2026-11-23 history of U1–U4.

Issues (opened 2026-11-23, claimed by Joey-Einerhand):
[U4 #20410](https://github.com/horizon-rust/horizon/issues/20410) ·
[U1 #20411](https://github.com/horizon-rust/horizon/issues/20411) ·
[U3 #20412](https://github.com/horizon-rust/horizon/issues/20412) ·
[U2 proposal #20413](https://github.com/horizon-rust/horizon/issues/20413).
Draft PRs: #20415 (U4, stronghold marker only), #20416 (U1), #20417 (U3).
Branches (rebased on origin/main): `ringworld/structure-markers`, `ringworld/coordinate-map`, `ringworld/world-warp`.

The engine changes Horizon-Ringworld needs, drafted on the local branch `ringworld/upstream-drafts`
of `D:\Code\GitAndGithub\horizon` (from `main` at `0d52defdef`). **Nothing is committed, pushed or
posted.** Each draft below is meant to become its own issue + PR on `horizon-rust/horizon`; Horizon's
rules ask to open/claim an issue first, mark agent posts with `🤖 Agent:`, keep PRs under ~3000 lines
and paste the `tools/pr_ready.py` block.

| Draft | Status | Files |
|---|---|---|
| U1 Noise coordinate map | code + tests, passing | `horizon-core/src/density/{coordinate_map.rs,mod.rs,graph/compiler.rs}`, `horizon-world/src/worldgen/{generator.rs,generator/noise_settings.rs,material_condition/library.rs,material_extensions.rs,mapped_noise.rs,generator/mod_terrain.rs}`, `worldgen.rs` |
| U2 Periodic levels | design doc only | `docs/design/periodic-levels.md` |
| U3 World warp | code + tests, passing | `horizon-client-render/src/gfx/{world_warp.rs,view_frustum.rs,frustum.rs,external.rs,gpu_culling.rs,lod.rs,resident.rs,view_sections.rs,world_views.rs,capture.rs}`, `gfx.rs`, `terrain.wgsl`, `entity.wgsl`, `visbuffer.wgsl`, `horizon-client/src/game.rs` (+ `Frame` literals in tests/fixtures) |
| U4 Structure placement markers | code, compiles | `horizon-world/Cargo.toml`, `worldgen/structure/{stronghold.rs,start.rs}` |
| U5, U6 | dropped | existing hooks cover them: `entity_place`, `bucket_empty`, `crop_grow_pre`, `is_fertile` |

U1 and U4 both put `#[replaceable]` in `horizon-world`, so both need its two new dependencies
(`horizon-mod-api-macros`, `horizon-engine-slots`); whichever lands first carries them. U3 is independent.
Split into three branches before opening PRs. Patches: `u1-coordinate-map.patch`, `u3-world-warp.patch`,
`u4-structure-markers.patch`, `u2-periodic-levels-design.patch` (apply from the Horizon repo root with
`git apply`).

Test status on this machine (Windows): U1/U3 tests and the touched crates' suites pass, except four
`horizon-world` tests in code these changes don't touch (not re-run on a clean `main` to confirm): three `datafix::files::upgrade_tests`
(`fs::rename` "Access is denied" in their own setup) and one logger test that fails only when another
test installed a logger first. `cargo check -p horizon-client` passes. Clippy and `tools/pr_ready.py`
not run yet.

---

## U1 — `feature(worldgen): a level's noises can read at a coordinate map`

**What.** `horizon_core::density::CoordinateMap` (`fn map(x, z) -> [x', z']`). A level with one reads
its X/Z noise leaves (`noise`, shifted noise, `shift*`, `old_blended_noise`, `end_islands`, X/Z
`gradient`) at the mapped column, while caches, interpolation, splines and router fields keep working
on the real position. Surface noises (surface depth, secondary, clay bands, `noise_threshold`
conditions) read the mapped column; badlands and iceberg pillars map the column before their own
scaling. A level without a map compiles exactly the samplers it did before.

**How a mod uses it.** `horizon_world::worldgen::generator::coordinate_map_for(dimension, seed)` is
`#[replaceable]` and answers `None`; a native mod overwrites it with a `[[native.mixin]]` returning its
map for the Overworld. It is asked each time a level's generator is built (world load, far terrain,
`/locate`, spawn finding all go through it).

**Why.** A ringworld maps column `(x, z)` onto a circle of the noise plane
(`r = R + z; (r·sin(2πx/C), r·cos(2πx/C))`), so terrain, climate, biomes and aquifers join where X wraps.
Data packs and density function types can't do it: mod density types take no inputs, and a wrapper at
the router root would break interpolation and caching.

**Tests.** `density::coordinate_map::tests` (a mapped gradient reads the mapped column; no map
compiles no wrapper) and `worldgen::generator::tests::a_coordinate_map_moves_where_terrain_and_biomes_are_read`
(real 26.3 data: a map shifting X by 4096 reproduces the height and biome 4096 blocks on).

**Not covered (follow-ups).** Carver seeding by chunk position, and the positional randoms (surface
depth jitter, aquifer cells, ore veins) stay at the real position: harmless for continuity, but a ring
mod wants carvers seeded by canonical chunk X (with U2). `MappedSampler` falls back to point-by-point
volume sampling, so a mapped level generates slower; measure with `bench` before merging.

---

## U3 — `feature(rendering): a world warp bends the drawn world`

**What.** `gfx::WorldWarp { radius, eye_radius }`: a cylinder bend of camera-relative positions
(`x' = (e − y)·sin(x/R)`, `y' = e − (e − y)·cos(x/R)`), applied by `world_warp_point` in the terrain,
visbuffer, native fluid/model and entity vertex stages, uploaded as `Globals.world_warp`. CPU culling
bends what it tests: `Frustum::warped` tests each box's exact bent envelope (`WorldWarp::envelope`).
GPU culling and box-occlusion queries switch off under a warp (their boxes are flat). Collision,
picking and simulation are untouched. With no warp every shader and test behaves as before.

**How a mod uses it.** `Game::frame_world_warp(&self, camera) -> Option<WorldWarp>` (game crate, so no
marker needed) answers `None`; a mod overwrites it. Title screen and a mod's own world views are never
warped.

**Tests.** `gfx::world_warp::tests` (fixed points, the opposite side of the ring is overhead, the envelope
contains every bent point of large boxes), and the existing shader validation and
`shader_globals_match_the_rust_layout` pass.

**Not covered (follow-ups).** Clouds, rain/snow columns, particles drawn outside `entity.wgsl`, the
world border, block outlines and debug primitives stay flat (negligible near the camera, visible far
away). Sky and stars are left to the mod. GPU-driven culling under a warp would need the bend in
`gpu_culling.wgsl` / `cull.wgsl`.

---

## U4 — `mod api: structure placement functions accept native replacements`

**What.** `#[horizon_mod_api_macros::replaceable]` on `worldgen::structure::stronghold::ring_positions`
and `StructureRegistry::potential_chunk`; `horizon-world` now depends on `horizon-mod-api-macros` and
`horizon-engine-slots` (the point generator requires the latter for any crate with markers).

**Why.** A ringworld places exactly one stronghold and guarantees one of each structure in a planned
chunk; replacing these two functions does both without touching vanilla's draw order elsewhere.
`create_starts` (takes `impl StartContext`) and `Sim` methods (generic impl) can't take the marker;
they were the original U5/U6 targets, which existing hooks already cover.

---

## U2 — design first

See `docs/design/periodic-levels.md` in the Horizon branch. Open it as a `proposal` issue before any code:
it touches `ChunkMap` (~350 call sites), streaming, tickets, worldgen regions and position-keyed maps.
Until it lands, the mod uses the Tier-A seam (entity fold + packet aliasing in the game crate).

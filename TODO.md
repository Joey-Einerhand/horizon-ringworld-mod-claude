# Horizon-Ringworld — master plan & TODO

A Horizon (Minecraft Java 26.3 in Rust) mod that turns the Overworld into a ringworld, ported from
[Delaser/RingWorld](https://github.com/Delaser/RingWorld) (Fabric/NeoForge, MC 26.1.x, MPL-2.0), then
extended with a complete-biome ring, guaranteed structures, localised weather & disasters, an atlas +
telescope, and teleport pads.

Legend: `[ ]` todo · `[~]` in progress · `[x]` done · **SPIKE** = investigate before committing to a design ·
**UPSTREAM** = probably needs a change/PR in Horizon itself (a hook or a `#[replaceable]` marker).

---

## 0. Ground rules & key decisions

- **Mod type: native** (`[native]` in `horizon-mod.toml`, pinned to an exact Horizon commit). Required because
  RingWorld's core is ~80 mixins into chunk storage, entity tracking, worldgen and rendering, and because
  `register_chunk_generator` / `register_biome_source` / `register_density_function_type` are native-only.
  Everything that *can* go through hooks, Parts, attachments and `[[inject]]` does; `[[native.mixin]]`,
  `[[native.bridge]]`, `[[native.module]]` only where no hook fits.
- **Mod id:** `ringworld` (namespace `ringworld:`). **Licence: AGPL-3.0** for our own code (copyleft, requires
  keeping the copyright/credit notice). Files ported from RingWorld must stay **MPL-2.0** (file-level copyleft):
  they carry the MPL header and name the RingWorld file they derive from. Never copy Horizon source (LGPL-3.0)
  into the mod; use the SDK as a dependency. See `NOTICE`.
- **The ring is the Overworld, modified in place, opt-in per world** (parity with RingWorld). Nether/End stay
  vanilla. Non-ring worlds must be 100 % unaffected by the mod (every mixin early-outs on `!is_ring_level`).
- **Coordinate model (parity):** X periodic in `[0, C)`, Z finite in `[-W/2, W/2-1]`, Y vanilla. Gameplay
  gravity stays vanilla −Y; curvature is render-only.
- **Defaults:** Medium ring 16384 × 256, wall height 160 (Small 2048×128, Large 32768×512 presets).
- **Persistence formats are kept identical to RingWorld** where it makes sense (settings format 5, atlas format
  11 fields) so the maths and tests port 1:1; on-disk containers use Horizon's SavedData/attachment equivalents.
- **Parity first.** Phases 1–4 must reach full RingWorld feature parity before any extension work merges into
  the default world type. Extensions (Phases 5+) are behind generation options so a "pure RingWorld" world stays
  possible.
- Use `python tools/port_ledger.py where Class.method` (in the Horizon repo) to find the Rust port of every
  vanilla method RingWorld mixes into, instead of grepping.

### Open decisions (defaults chosen; revisit if you disagree)
| # | Question | Default in this plan |
|---|---|---|
| D1 | Atlas data: per atlas item (like vanilla `map_id`) or per player? | Atlas shouldn't be an item. Every player should have an atlas button in their inventory UI, and there should be a keybind to directly open it. The player should be able to craft 'Atlas Recrods' in a cartography table which copies all data from that player's atlas. If a different player 'uses' it, new UI popup with options to merge all the new atlas data into theirs (options to transfer markers or not, etc). There should be an item that 'links' atlasses, crafted with a diamond, which automatically sync atlasses live. |
| D2 | When does an atlas record exploration? | Never needed: the whole ring is revealed at once (reworked 2026-12-02; was "Always"). |
| D3 | Transmitter recipe "misc item" | **8 diamonds around an Eye of Ender.** |
| D4 | Can transmitters in Nether/End send to ring receivers? | **Yes**, cross-dimension allowed (config `teleportCrossDimension`). |
| D5 | Do teleport pads move mobs/items? | **Players only**. Teleport pad discs should be craftable to switch mode from players to mobs or items (exclusive mode per disc, one at a time), but receivers can have any numbers or types of discs |
| D6 | "At least one of each building" scope | Every Overworld structure type at least once. **Villages only in plains (plains village) and snowy plains (snowy village), nowhere else**; snowy plains also still gets an igloo. Nether/End structures stay in their own dimensions. |
| D7 | Volcano biome | New custom biome `ringworld:volcanic_caldera` placed once (or more on Large rings) in the biome belt. |
| D8 | Disasters in Nether/End | Out of scope (ring Overworld only). |

---

## 1. Phase 0 — Project setup & feasibility spikes

### 1.1 Scaffolding
- [x] `cargo horizon-mod new --template native`; pinned to SDK build `0a875da91dbb` (the local checkout's
      `0d52defdef` has no signed SDK). `cargo check` passes. `cargo-horizon-mod` installed from the local checkout.
- [x] `git init`, `.gitignore`, `NOTICE`, `LICENSE` (AGPL-3.0; ported RingWorld files MPL-2.0).
- [ ] Repin when a newer Nightly SDK exists, or build a local SDK (`tools/prebuilt_game.py build`, developer base).
- [ ] Crate layout (mirrors RingWorld's loader-neutral split):
  ```
  src/lib.rs                 #[mod_api::horizon_mod] impl Hooks
  src/geometry/              RingGeometry port (pure maths, no game types)  ← unit-test heavy
  src/settings/              RingWorldSettings, RingWallStyle, generation settings, config file, SavedData
  src/worldgen/              noise mapping, rims, structures, biome belt, receivers
  src/seam/                  canonical X folding: entities, chunks, block entities, distances
  src/atlas_terrain/         far-ring terrain atlas (server capture, format, streaming, client cache)
  src/render/                curved projection, sky, fog, clouds, far ring mesh
  src/net/                   payloads, handshake/fingerprint
  src/ui/                    create-world editor, RingWorld Map, atlas screen, telescope, pad GUI
  src/weather/               localised weather & disasters
  src/items/ src/blocks/     atlas, telescope, pads, disc, ephemeral blocks
  src/mixins/                [[native.mixin]] helpers (one file each)
  assets/ringworld/ data/ringworld/
  tests/                     game tests (register_game_tests) + pure Rust tests
  ```
- [x] Hello-world build: `native-build` into the `Ringworld Dev` instance (`ringworld-dev`, on
      `nightly-2026-11-20-0a875da`); the join greeting shows in chat (2026-11-23). Command: `docs/DEVELOPMENT.md`.
- [ ] CI-ish local script: `cargo test` for pure crates + launcher build.

### 1.2 Spikes — results in [`docs/spikes/README.md`](docs/spikes/README.md), ledger map in `docs/spikes/s1-ledger.md`
Summary: everything in the game crate (`horizon-client`) is mixable; worldgen, chunk storage and shaders live in lower
crates with no `#[replaceable]` marker, so parity needs upstream changes U1–U3 (§12). Weather, fog, screens and
menus need no upstream.
- [x] **SPIKE S1 – mixin target map.** For every RingWorld mixin (list in §3.9), find the Horizon function(s)
      with `port_ledger.py where`, and classify: hook available / `[[inject]]` point / game-crate mixin /
      below-game-crate (needs `#[replaceable]` → **UPSTREAM**) / not ported in Horizon. Output: `docs/mixin-map.md`.
- [x] **SPIKE S2 – periodic X in Horizon's chunk/entity storage.** Can canonical folding be done with a small
      number of mixins (chunk map lookup, ticket propagation, entity section index, end-of-tick fold)? Or is a
      cheaper "seam alias" strategy viable (render & simulate chunk X≥C as alias of X−C)?
- [x] **SPIKE S3 – curved rendering.** How to bend terrain/entity/block-entity/particle/cloud vertices: options
      (a) mixin into the WGSL source assembly (`terrain.wgsl`, `terrain_mesh.wgsl`, `entity.wgsl`,
      `static_entity.wgsl`, `oit_*.wgsl`, `visbuffer.wgsl`) via `[[native.mixin]]` on the shader loader,
      (b) `shader_params` / `register_render_pipelines` + `submit_custom_geometry` for the far ring only,
      (c) **UPSTREAM** a "world vertex transform" hook. Also: frustum culling replacement (`CurvedRingFrustum`).
- [x] **SPIKE S4 – noise coordinate remapping.** Can `register_density_function_type` + a custom chunk generator
      wrapping vanilla `minecraft:noise` reproduce `ANNULAR_COMPLETE_V2` (remap X,Z → annulus before every
      X/Z-reading density function, BlendedNoise, surface rules, carvers)? Or must we mixin `horizon_world`
      router code (**UPSTREAM** `#[replaceable]`)?
- [~] **SPIKE S5 – far LOD.** Horizon has `crates/horizon-client-render/src/lod.rs` (voxel-column far terrain).
      Can it be reused/fed from the ring atlas instead of writing RingWorld's own ring-surface mesh?
- [~] **SPIKE S6 – Create World screen injection** (`screen_init_post`, `screen_opening`) and per-world
      bootstrap before the Overworld generator is created (`server_about_to_start` / `world_seed`).
- [x] **SPIKE S7 – per-position weather.** Find Horizon ports of `Level.isRainingAt`, `getRainLevel`,
      `getThunderLevel`, `Biome.getPrecipitationAt`, `WeatherEffectRenderer`, `ServerLevel.tickPrecipitation`;
      decide mixin points for local weather (§7.4).
- [x] **SPIKE S8 – render distance / fog control** from a mod (`render_fog`, `compute_fog_color`, fog.rs) for
      "heavy rain shortens view distance".
- [x] **SPIKE S9 – custom screens with slots** (menu types, `screen_room`, `menu_*` hooks) for the pad GUI
      and free-form screens (atlas, telescope).
- [~] Record every UPSTREAM need in §12 and open issues/PRs on Horizon early (longest lead time).

---

## 2. RingWorld feature inventory (what parity means)

Source: RingWorld `main` (mod version `1.0.0+mc26.1.2`). Items marked *(verify)* were not fully read yet —
**TODO P-READ:** fetch and read `RingWorldClient.java`, `docs/NETWORK_PROTOCOL.md`, `docs/RENDERING.md`,
`docs/COMPATIBILITY.md`, `docs/OUTSIDE_BUILDING_255.md`, `docs/FLOATING_ATLAS_257.md`, `RingStructureDensity`,
`RingStrongholdPlacement`, `RingDimensionReport`, `RingClimateSampler`, `RingMacroTerrain`, `RingNoiseRouter`,
`RingSkySettings`, the lang file, and the unread mixins (§3.9.c) before closing each parity item.

RingWorld registers **no blocks, items, entities, recipes or datapack JSON**. Parity is all world
topology, generation, rendering, UI, commands, networking and persistence.

---

## 3. Phase 1 — Core ring (parity)

### 3.1 Geometry (`src/ring/geometry.rs`) — pure, fully unit tested — [x] ported 2026-11-23
- [ ] `SURFACE_Y = 64.0`; settings validation: width/circumference multiples of 16; `MIN_WIDTH 128`,
      `MIN_NEW_WORLD_CIRCUMFERENCE 2048`, `MIN_CIRCUMFERENCE 1024` (legacy); wall height ≥ 32.
- [ ] `radius = C / 2π`, `physical_center_y = R + 64`, `physical_radius_at(y) = R + 64 − y`.
- [ ] `wrap_x`, `wrap_block_x (floor_mod)`, `angle_at`, `nearest_image_x`, `next_positive_seam_x`,
      `needs_canonical_wrap`, `shortest_circumference_delta`.
- [ ] `to_physical`, `to_camera_local` (incl. bounds envelope), `gravity_at` (render-only up vector),
      `opposite_angular_width_radians`, `pitch_degrees_to_intrinsic`, `is_within_periodic_box`.
- [ ] Band: `min_z = −W/2`, `max_z = min_z + W − 1`, `is_inside_width` (interior excludes rims), chunk rows.
- [ ] Golden tests with RingWorld's numbers (R(16384)=2607.59, R(2048)=325.95, lap times @4.317 b/s).

### 3.2 Settings & config (`src/ring/{settings,config,report,sky,persist}.rs`, `src/lib.rs`)
- [x] Model ported; `config/ringworld.properties` registered as a Common config and parsed on load/reload.
- [x] A new world (`create_spawn_position`) becomes a ring when `enabledForNewWorlds=true` (Horizon-only key until the
      Create World screen exists); its settings are saved to `<world>/horizon-mod-data/ringworld/settings.properties`
      and read back on `server_started`. `/ringworld info` reports them. Checked in game 2026-11-23 (new + old worlds).
- [ ] Bootstrap file `config/ringworld.properties` (all keys & defaults: widthBlocks 256, circumferenceBlocks
      16384, wallHeightBlocks 160, wallThicknessBlocks 5, wallPalette 4, wallPattern 6, wallDecayPercent 25,
      wallStyleFormat 1, legacy wallPreset, skyBackdrop ATMOSPHERE, sunStyle SMALL, atlasFidelity BALANCED,
      worldLayout VANILLA, continuousRingRiver false, moreStructures false, testMode false,
      testViewDistanceChunks 28, pregenerateTerrainAtlas true, requestOceanMonument false, legacy skyPreset).
      Use Horizon's mod-settings mechanism (`how-to/mod-settings.md`) where it fits, keep the `.properties`
      reader for compatibility.
- [ ] Saved world settings `ringworld:settings` (format 5: width, circumference, seed, wallHeight,
      surfaceReferenceY=64, terrainNoiseMapping, wallStyle{…}, generation{…}); saved overrides bootstrap;
      migration of formats 1–4; immutability of layout on existing worlds.
- [ ] `ringworld:structure_policy` (stronghold bit, monument result), `ringworld:sky_settings`.
- [ ] Layout fingerprint (`RingLayoutFingerprint`) for client validation.
- [ ] JVM-property equivalents as env vars / config: `atlasInFlightChunks` (auto|1–8), capture/save timings.

### 3.3 Terrain generation (`src/worldgen`)
- [ ] Terrain noise mappings 1–4; new worlds use 4 `ANNULAR_COMPLETE_V2`:
      `angle = 2π·wrapX(x)/C; r = R + z; noiseX = r·sin(angle); noiseZ = r·cos(angle)`; Y unchanged.
      Applies to tagged X/Z-reading density functions, BlendedNoise, surface rules, badlands/frozen-ocean
      surface, carver seeds (`carverSeedChunkX mod circumferenceChunks`). *(verify rounding in caller)*
- [ ] `QUERY_MARGIN_BLOCKS = 64`, `MINIMUM_NOISE_RADIUS_BLOCKS = 32` new-world check (`R + minZ − 64 ≥ 32`).
- [ ] Precomputed sin/cos table when C ≤ 1,048,576.
- [ ] Periodic climate sampling for the biome source (`RingClimateSampler`) and structure biome checks.
- [ ] Chunks outside the band: skip noise/surface/carvers/features; remove feature spillover; void outside.
- [ ] Seam-correct worldgen region (`StaticCache2D` aliasing, canonical worldgen writes of blocks/entities/ticks).
- [~] **Rim walls** (built 2026-11-23, `src/ring/{wall_pattern,rim}.rs`: a tick after a new chunk generates, the band's
      outside is cleared, both rims written with RingWorld's palettes/patterns/decay, the bedrock floor dressed;
      new worlds spawn at 0,64,0; not yet checked in game) after features: thickness 1–32 (default 5), height from world min Y, breakable,
      top-connected decay 0–100 %; existing rim blocks & player edits preserved on chunk load.
  - [ ] 10 palettes (WEATHERED … WOOD with their exact block lists) and 7 patterns (only ENGINEERED,
        MASONRY, GRADIENT selectable for new worlds; others decode for old saves).
  - [ ] 10 presets (Weathered 5/W/MASONRY/25 … Wood 4/WOOD/ENGINEERED/20); legacy rim; default
        INDUSTRIAL/ENGINEERED/5/25.
- [ ] Guaranteed single stronghold (band-centre Z, 8-chunk seam clearance, piece-graph translation);
      replace vanilla concentric rings.
- [ ] Optional ocean monument (`RingMonumentPlacement`, ≤ 512 canonical chunks search, persisted result;
      disabled below width 160).
- [ ] Optional "More structures" (density multiplier for vanilla random-spread sets only; bounded locate).
- [ ] Optional continuous ring river (seeded periodic harmonics for centreline & width; density carve; river biome).
- [ ] Archipelago layout (id 1, hidden): `RingMacroTerrain` island anchors, seam-adjacent anchor. *(verify)*
- [ ] Periodic `locate` results (nearest image), stronghold & monument handling in locate.

### 3.4 Seam / wraparound gameplay (`src/seam`)
- [x] **The loop (2026-11-24, in game):** annular noise map mixin (terrain repeats every C: surface 255/256
      columns match one lap apart), world warp mixin (radius C/2π: the ring closes overhead once), and a
      stopgap `fold_players` (players teleported ±C when they leave `[0, C)`).
- [x] **The seamless seam (2026-11-25, in game):** engine periodic levels on `ringworld/periodic-levels`
      (stored-copy chunks, tickets, streaming, block entities, ticks; entities kept in the players' copy;
      per-player chart of outbound packets), mod `ring-period` mixin, `fold_players` gone. Walking, items,
      mobs and water cross the seam. Status table and checks: [`docs/design/seamless-seam.md`](docs/design/seamless-seam.md).
- [x] **Rims never flash (2026-11-25):** engine chunk shaper hook (`ringworld/chunk-shaper`) + mod
      `ring-chunk-shaper` mixin: chunks are void and walled as the generator finishes them (the
      after-load pass changed 0 blocks in 1682 new chunks).
- [x] **New worlds load (2026-11-25):** seam chunks decorate and light (stored neighbours stand at their
      copy while decorating, the decoration order and proto sweep look across the seam: no churn, no
      stall); a world saved below x 0 loads; chunks are shaped as their terrain is made.
- [x] **New-world walls (2026-11-25):** the chunk shaper reads the ring per chunk (a new world's generator is
      built before its settings and seed: walls were shaped with seed 0 and redone by the after-load pass,
      12.5 M blocks; now 0); far terrain is always wrapped (wall blocks looked up lazily); far cells that
      reach a rim are drawn as wall (`far_cell_z`).
- [x] Light panels at the loaded-chunk / far-terrain boundary (2026-11-26): the far generator interpolates
      density across cells, so the rims' solid bled ~2 columns into the interior up to 2 below the wall top;
      fixed in the engine (`ringworld/far-lattice`: steep columns sampled on their own). Found with the
      `RINGWORLD_FAR_DEBUG=1` tint (emerald grid, gold detail, lapis column).
- [x] Far terrain showed villages/ruined portals past the seam that real chunks lack: requests now go to the
      stored copy (x mod circumference) and come back at the copy asked (engine, periodic-levels).
- [x] Far terrain slow to fill in new worlds: tiles and detail chunks wholly outside the band are answered
      void without sampling (all tiles in ~2 s, full detail ~12 s after stopping, from >60 s).
- [ ] Far terrain outside the band: show what players built there (saved chunks, loaded-chunk summaries)
      while keeping the skip of untouched void (no generator sampling for tiles with nothing built; e.g. an
      index of saved chunks outside the band, read only for tiles that overlap one). Building outside the
      band is allowed (2026-11-26: the refuse-placement rule was dropped).
- [x] Generated chests in structures were empty past the seam (2026-11-26): pending loot is kept at the stored
      position and was looked up at the copy; fixed in the engine (periodic-levels `a5dce2d280`).
- [ ] Worlds made before 2026-11-25 can show far terrain unshaped where half-generated chunks were saved
      before shaping: reshaping saved protos on load would fix them.
- [x] Seam bug round (2026-11-26, `ChestTest1`, seed 31337). Fine across the seam and at copies: blocks and
      commands, a double chest split by it, furnace, sign, hopper, water and lava, redstone, repeaters, pistons,
      falling sand, light, items, arrows, XP, TNT, mob pathing, minecart, villager bed, pressure plates, random
      ticks, respawn point, entity rebasing, save/reload, the +period copy, placing and breaking by hand.
      Fixed in the engine (periodic-levels `992c3aecd5`): spawners, beacons (block entities) and sculk sensors on a
      copy did nothing; `/forceload query` at a copy.
- [x] Third round (2026-11-26), fixed in the engine (periodic-levels up to `89198b50fc`), checked in game unless
      noted: the Nether way back finds a portal on a copy (the exit search read chunks' blocks at their stored
      columns); pressure plates on a copy flickered (scheduled ticks ran at the stored position, now at the
      players' copy: 0 of 80 samples unpowered, was 5); a leash snapped when its mob moved to the players' copy
      (knots and leashed fences now move with it); pistons on a copy pushed no entities; `/loot ... mine` at a
      copy (checked 2026-11-27: the stored diamond ore drops a diamond two copies away). Fine: natural mob spawning on a copy, `/fillbiome`, `/place feature|structure`,
      `/setworldspawn`, item frames moved by a rebase, lodestone compasses binding at a copy.
- [x] Second round (2026-11-26): fine on a copy: a map (fills, marks the player), a raid (Raid Omen in the
      copy's village, raiders at x 2-5), an item frame and a leash knot through save/reload, and fast jumps back
      and forth across the seam and to the +period copy (streaming settles, no log lines, no holes).
- [x] Multiplayer near the seam (2026-11-26): host and guest over LAN in offline mode (host started by
      horizon-ctl without the launcher's sign-in, `--game-dir` the instance, guest with `--player-dir`). Across
      the seam both see each other and each other's blocks. A lap apart they saw nothing of each other or the
      mobs around the other: fixed in the engine's entity tracker (periodic-levels `878260bbd9`).
- [x] Fourth round (2026-11-26), engine fixes checked in game (dev `40818d72b7`): a mob moved to the players'
      copy kept its seat only if not teleported (rebasing teleported it, which dismounts: a pig left its
      minecart); now moved, not teleported. A bee moved there dropped its hive (remembered blocks stayed a period
      away); home, bed, meeting bell, opened chest, jukeboxes, repellent, hive and flower now move with the mob.
- [x] (checked 2026-11-27) A player teleported by a whole lap kept seeing the entities it already tracked at their old coordinates.
      The re-pair (`b819ebb44d`, `4f266ed6a6`) never fired: the jump was measured against the chart, which the
      teleport packet had already moved; now the hub keeps the last X (`41c92d2db7`).
- [x] A lodestone compass on the +period copy points a period away (the client gets the raw target and knows no
      period). Engine `cc858b7f36` + `de3e003ca2`: the needle aims at the target's copy nearest the player
      (also spawn and recovery compasses); the player's own world in singleplayer is a client that knows no
      period, so it reads the in-process server's table. Checked 2026-11-27 (dev `59bc547d61`): on the copy the needle
      points at the copy of the lodestone, as it does at the stored one.
      Still open: a LAN guest is never told the period (needs a host-to-guest message), so its needles,
      and anything else client-side that needs the period, still use the stored copy.
- [ ] Wardens on a copy untested.
- [ ] Bug reported 2026-12-03 in a world of **seed 97** (ring width 256, circumference 16384, default
      `ringworld.properties`; world kept as `ArtCheck` in the `ringworld-dev` instance): part of a village
      street (grass path blocks with dirt under them) generated on the top of the inner wall, near x 30 z 45,
      overhanging the wall's edge, with a villager and an iron golem walking on the wall top. Villages are
      placed with the generator's heights, which don't know the walls the ring puts on its rims afterwards;
      structure pieces reaching into a rim should be cut off (or the village moved off the rim).
- [x] (probably fixed) Terrain around structures across the seam (engine `3f62286784`): the beardifier of a chunk next to the
      seam now also takes the starts of its copy a period away, moved back. Not confirmed in game: seed 25
      (village in the wall, trial chambers in solid rock) generated the same terrain with and without it;
      seed 97's village (start in chunk 1022, pieces to x 53 at z 89..134) sits on the ground on the copy's
      side, but runs into the wall too. Of 100 seeds none had a village or outpost crossing the seam well
      inside the band; a narrower ring config or a unit test with hand-made pieces would settle it.
- [x] (2026-11-26, engine `50e156ae03` + `/locate` `76a6dc4b78`, dev `62bf78bda2` installed) Structures continue across the seam: seed 7's mineshaft spans x -16..72 with pieces on both sides. Lap-teleport re-pair (`41c92d2db7`) checked 2026-11-27 with two players: after jumps of +1, -1 and +3 laps the guest sees the host and a marker pig at the copy it is in at once, and the host sees the guest's blocks and mobs at their stored copy. Was: structures cut at the seam: a chunk next to it asks for the starts of chunks past the period by their
      raw position (1024.. for 0..), which the generator builds as if those existed, so each side places a
      different structure. Plan: `references` takes starts only from stored chunks, and a seam chunk places the
      starts across it with its region shifted a period (as decoration does: `ProtoChunk::shift_x_chunks`),
      plus the beardifier taking those starts' boxes shifted. Needs a placement-only pass in `decorate`.
- [ ] Seam follow-ups: structure pieces across the seam; portals and lodestone compasses (part 8; maps and
      raids work); skip decoding unmoved chunk packets in the chart (perf); upstream proposal for U2.
- [ ] Canonical server storage X∈[0,C); fold entities that leave the range at end of each Overworld tick;
      vehicles + passengers together; no teleport packets; anti-cheat/movement-validation baseline shift.
- [ ] Client presentation chart (`presentationX = canonicalX + chartIndex·C`), re-keying of client chunk map;
      inbound packets projected to nearest chart, outbound positional packets canonicalised.
- [ ] Canonical chunk graph: one holder per chunk, periodic watch filters, ticket propagation joined at edges.
- [ ] Block entities: canonicalisation, alias NBT repair on load, double chests across C−1/0.
- [ ] Scheduled ticks canonical; lighting across the seam *(verify unread lighting mixins)*.
- [ ] Shortest-periodic distance for entity distance, reach (block & entity), projectiles, explosions,
      entity lookups (split seam-crossing boxes, dedupe), entity selectors, game events.
- [ ] Mob AI: path targets projected to nearest image, active paths shifted by fold delta.
- [ ] Nether portals: `X = floorMod(scaledX, C)`, Z clamped to a safe anchor (rims 5 + frame 3 + sweep 16,
      creation +16 inward); POI lookup union of X−C, X, X+C.
- [ ] Maps, compasses (spawn, lodestone, recovery), raids (centre, POI, 96-block active threshold, wave chunk
      readiness), villages, sleeping/bed reach, eye of ender, respawn data all nearest-image.
- [ ] Spawn geometry bootstrap for new worlds.

### 3.4b Known issue: Horizon's far terrain (LOD) ignores the ring shape
- [ ] With a larger LOD distance, Horizon draws terrain past the render distance straight from the world
      generator (`lod.rs` / `lod_net`), not from chunks, so the mod's per-chunk pass (void, rims, floor) never
      reaches it: plain vanilla terrain shows beyond the band until the real chunks load and get shaped.
- [~] Fix in testing (option a, without copying vanilla JSON): the `ring-final-density` mixin on
      `world_loading::worldgen_overrides_of` replaces a ring world's `minecraft:overworld/final_density`
      with vanilla's graph (read from the prepared bundle or a pack at runtime) bounded by the
      `ringworld:ceiling` and `ringworld:floor` density nodes (`src/generator.rs`): solid below sea level
      outside the band (no aquifer water), air above it; rims solid to the wall top; a solid floor. The far
      terrain then shows the ring's shape: a flat plain at sea level outside the band, which only the
      chunk pass clears. Far-terrain tiles a world cached before this stay until regenerated.
- [~] Far terrain drawn as the ring (in testing): the `ring-far-terrain` OVERWRITE of `Game::lod_source_in`
      wraps the Overworld's far-terrain source (`src/far_terrain.rs`, a support module in `game::levels`):
      columns outside the band empty, rim columns a wall of the palette up to the wall top. Only single
      player and a LAN host's source; a dedicated server's far terrain (`lod_net`) is not wrapped yet.
- [~] Mountains fade toward the walls (`ringworld:fade`, 64 blocks): terrain above Y 95 is pressed down,
      most at the rim's face, so peaks rise mid-band instead of being cut off.
- [~] Tree crowns over the inside next to a rim cleared above the wall top (`rim::OVERHANG`, 8 blocks).
- [ ] A wall chunk shows the generator's stone, soil and trees for a moment before the chunk pass paints
      it: `chunk_load` only allows edits from a later tick. Chunks by a wall or outside now go first (64 a
      tick), which shortens it. Ending it needs the wall written during generation: a mod step after
      decoration (upstream: a generation hook in `horizon_world`, or a replaceable decoration step).
- [~] Spring water left on the walls' inner faces (the generator's springs in the wall, whose source the
      pass replaced): flowing water (level 1-15) above sea level within 8 blocks of a rim is cleared.
      No mod hook reaches far terrain. Options:
      (a) shape the band in the generator itself: a `ringworld:band` density function type plus the Overworld's
          noise settings wrapped by the mod's data pack, so `final_density` is air outside the band and solid in
          the rims; far terrain reads the same density. Open question: aquifers still fill sea level outside.
      (b) upstream: a far-terrain post-process hook, or a way for a mod to turn far terrain off for a level.
      (c) for now: keep Horizon's LOD distance at the render distance in ring worlds.

### 3.5 Far-ring terrain atlas (`src/atlas_terrain`) — the thing that draws the ring in the sky
- [ ] Server atlas file `<world>/…/data/ringworld/terrain-atlas.rwat.gz` (format 11): per cell exposed top
      height, biome RGB (water/grass/foliage, luminance-corrected), side colour, block light 0–15, surface
      revision, measured mycelium colour, skip thin floating builds.
- [ ] Fidelity enum (PERFORMANCE…FULL: sample step, max texture, mesh step). *(resolve doc discrepancy 1-cell vs 8-cell)*
- [ ] Pregeneration of missing canonical chunks in background: adaptive in-flight 4→2→1, ≤ 4 ready chunks per
      tick within 2 ms, surface recapture ≤ 64 cells/tick, dirty tile drain every 20 ticks, checkpoint every 200.
      Map onto Horizon's pregeneration (`docs/pregeneration.md`) where possible.
- [ ] Block-change recapture (LevelMixin equivalent → `block_changed` / `level_block_writes` hook).
- [ ] Streaming tiles to subscribed clients, revision commits; client cache
      `<gameDir>/ringworld-cache/terrain-<worldHash>.rwat.gz`, publish after 3 s quiet / 10 s max, save every 10 s.
- [ ] HUD label `Ring Atlas Generating: X%`; placeholder + haze for unknown cells.
- [ ] Headless prewarm on dedicated server (reject joins while preparing).
- [ ] **Note:** this terrain atlas is reused by the player *Atlas item* (§8) — design the format so a client
      can sample any cell cheaply.

### 3.6 Rendering & sky (`src/render`)
- [ ] Curved projection for terrain, entities, block entities, outlines, breaking overlays, particles, clouds,
      local player bed pose (per SPIKE S3).
- [ ] Curved frustum culling; disable flat six-face occlusion in the ring Overworld.
- [ ] Distant ring surface across the sky from the atlas (placeholder for unknown, fade-in haze), local LOD
      handoff band (`/ringworld lod` levels), nearby block correction / distortion setting.
- [ ] Sky: fixed sun (`FIXED_SUN_ANGLE 0`, half width 3.0, texture scale 0.2625, distance 100), no moon,
      brightness/colour keyframes DAWN/NOON/DUSK/MIDNIGHT with smoothstep per 6000-tick segment, inertial stars
      (`-angleAt(cameraX)`), suppress flat sky discs & horizon glow.
- [ ] Sky backdrops ATMOSPHERE / NIGHT / VOID; sun styles SMALL / LARGE / NONE; live switching.
- [ ] Fog matches live sky colour at every height (not fluid fog, not Nether/End).
- [ ] Curved clouds; cloud base Y from `RingDimensionReport` *(verify)*.
- [ ] Exterior sky light & exterior entity visibility *(verify unread mixins)*; dripstone model/shape fix *(verify)*.
- [ ] Optional-compat: Horizon has no Sodium; drop Sodium mixins. Check Horizon shader packs (`shaders.md`)
      and decide: disable curvature under shader packs or provide include.

### 3.7 UI & commands
- [ ] Create World: "RingWorld C×W" footer button → editor with pages Ring / Terrain / Walls / Sky / Preview;
      presets Small/Medium/Large; custom C/W/wall height; rim editor with wall sample PNGs; sky & sun;
      monument toggle; river; more structures; (hidden) Archipelago.
- [ ] Async full-ring seed preview (noise sampling without chunks, letterboxed true aspect, "Use" copies seed).
- [ ] Live maths panel: lap time, radius, diameter, angular width, chunks, interior, atlas grid/cells, raw size,
      rim & cloud Y, pregen & disk estimates. Confirmation dialog.
- [ ] Pause menu "RingWorld Map" (atlas state, cells, rate, ETA; generate/pause/resume/cancel for owner/op).
- [ ] F3: canonical XYZ, chunk, region, facing, circumference, mapping, atlas state (`debug_entry_lines`).
- [ ] Commands (`register_commands`, `register_client_commands`):
      `/ringworld atlas status|start|pause|resume|recolour`, `/ringworld chunk_gen_rate 1|2|4|8|auto`,
      `/ringworld sky atmosphere|night|void`, `/ringworld sun small|large|none`,
      `/ringworld lod low|medium|high|band <0.5–2>|show|reset` (client),
      `/ringworld distortion on|off|show|distance <1–8>` (client).
- [ ] Lang file port (`assets/ringworld/lang/en_us.json`) *(read upstream lang)*.

### 3.8 Networking
- [ ] Login: server sends immutable geometry + layout fingerprint; client acks within deadline; mismatch rejects;
      then atlas metadata; disconnect clears state. Typed payloads via Horizon `typed-payloads`.
- [ ] Atlas tile streaming + revision commits; sky settings broadcast. *(read NETWORK_PROTOCOL.md)*
- [ ] Vanilla clients cannot join a ring server (fail with a clear message).

### 3.9 Mixin port checklist (fill "Horizon target" column in SPIKE S1)
a. Server (documented): BoundedRegionArray, ChunkGenerator, ChunkGeneratorLocate, ChunkGeneratorStructureState,
StrongholdStructure, StructurePlacement, OceanMonumentStructure, StructureBiome, ChunkNoiseSampler,
ChunkPosDistanceLevelPropagator, ChunkRegion, BlockEntity(+Position accessor), LevelChunk,
DensityCoordinateConsumer, EntityDistance, EntityNavigation, EntityTrackingSection, ExplosionImpl, EyeOfEnder,
Level, MapItem, MapItemSavedData, MinecraftServer, MultiTickScheduler, WorldTickScheduler, NoiseChunkGenerator,
PlayerInteractionDistance, PortalForcer, ProjectileUtil, PathfindToRaidGoal, Raid, Raids, RaiderMoveThroughVillageGoal,
ServerChunkManager, ServerChunkLoadingManager, ServerEntityManager(+Listener), ServerEntityTracker,
ServerPlayNetworkHandler, ServerPlayerSleep, ServerWorld, SurfaceNoiseThreshold, SurfaceSystem, WorldEntityLookup.
b. Client (documented): Minecraft, ChunkRenderingDataPreparer, CompassAngleState, ClientChunkMap, ClientConnection,
ClientPlayNetworkHandler, CreateWorldScreen, EntityRenderManager, LevelRenderer, GlobalSettings, Gui,
LivingEntitySleepingPosition, PauseScreen, PlayerPositionDebugHudEntry, SkyRendering, FogRenderer.
c. Undocumented (read source first): ChunkMapMaintenance, DataLayerStorageMap, LightSectionSnapshot,
LayerLightSectionStorage, ServerAutosave, ServerPlayerLocationWork, EntitySelector, GameEventDispatcher,
GameEventListenerRegistry, PeriodicSurfaceSystem, RandomSpreadStructurePlacement, ExteriorSkyLight,
ExteriorEntityVisibility, Ring{Frame,Default,Pipeline}Uniforms, CloudRenderer, Dripstone{Shape,Model},
ClientBlockItem, ClientBucketItem, CreateWorldSeedTab, NeoForgePlayerList.

### 3.10 Parity acceptance (Phase 1–4 gate)
- [ ] Walk a full lap of a Small ring: no seam stutter, chunks continuous, mobs/items/vehicles cross.
- [ ] Double chest, bed, nether portal, raid, map, compass, lodestone, eye of ender, explosion, arrow — all across the seam.
- [ ] Rims generate with each preset; edits persist; decay matches.
- [ ] Ring visible overhead from any point; atlas pregeneration completes; client cache reused on rejoin.
- [ ] Stronghold guaranteed & locatable; monument when requested.
- [ ] LAN guest & dedicated server work; mismatched client rejected.
- [ ] Non-ring world: zero behaviour change (regression game tests).

---

## 4. Phase 2 — "Complete Ring" biome belt (extension)

Goal: every Overworld biome appears at least once, with a guaranteed minimum area, in a plausible order.

- [ ] New generation option `worldLayout = COMPLETE_RING` (default for new worlds once stable; VANILLA stays
      available for pure parity).
- [ ] Enumerate 26.3 Overworld biomes from Horizon's registry at startup (so a future biome isn't missed);
      include cave biomes (deep dark, dripstone caves, lush caves) and pale garden; plus `ringworld:volcanic_caldera`.
- [ ] **Climate path design:** drive the multi-noise climate parameters (temperature, humidity,
      continentalness, erosion, weirdness) as smooth periodic functions of X (plus Z variation across the band
      and low-amplitude noise for natural borders) so the path through climate space visits every biome's
      parameter cell. Terrain density uses the same continentalness/erosion so mountains form where peak biomes
      are, oceans where ocean biomes are.
  - [ ] Ordering heuristic: cold→temperate→warm→hot→warm→… loop, oceans of matching temperature adjacent to
        coasts, rivers between, peaks/slopes grouped, mushroom fields as an offshore island in an ocean segment.
  - [ ] Segment length proportional to circumference; minimum area per biome (e.g. ≥ 192×128 blocks on Medium;
        oceans larger). Small ring may need narrower segments; warn in create-world UI if C too small.
  - [ ] Cave biomes: guarantee under appropriate surface segments (deep dark under a mountain range, lush caves
        under humid, dripstone under dry/mountain) by biasing depth/humidity parameters.
- [ ] **Biome audit at pregeneration:** after the atlas pass, verify every biome exists with min area; if not,
      apply forced painting (biome override region) for the missing ones before chunks are generated there.
      Persist audit result; show in RingWorld Map & `/ringworld biomes`.
- [ ] Unit test: sample the biome source along the ring for 20 seeds × 3 sizes → all biomes present.
- [ ] Seed preview shows the biome belt with labels.

## 5. Phase 2b — Guaranteed structures

- [ ] Generalise RingWorld's stronghold/monument guarantee into a **guaranteed structure planner**:
      for each required structure, pick a deterministic start chunk inside a suitable biome segment, away from
      the seam and rims, validated against biome & terrain; persist the plan in `ringworld:structure_policy`.
- [ ] Required list (26.3 Overworld; confirm against Horizon's structure registry at startup):
      plains village (in plains), snowy village (in snowy plains), desert pyramid, jungle pyramid, swamp hut,
      igloo (snowy plains, alongside its village),
      pillager outpost, woodland mansion, ocean monument, ocean ruins (warm, cold), shipwreck (+ beached),
      buried treasure, ruined portals (standard, desert, jungle, swamp, mountain, ocean), mineshaft (normal,
      mesa), stronghold, ancient city, trail ruins, trial chambers; features desert well, fossil, amethyst geode,
      monster room (dungeon).
- [ ] **Village restriction (D6):** in a COMPLETE_RING world, remove the desert, savanna and taiga village
      structures and keep plains/snowy villages only in `minecraft:plains` / `minecraft:snowy_plains` (override
      the `has_structure/village_*` biome tags or the village structure set). Applies to random-spread
      villages too, not just the guaranteed ones.
- [ ] Width check: woodland mansion & monument footprints must fit the band (W=256 OK; warn on Small).
- [ ] Vanilla random-spread structures still generate normally (and "More structures" still works) — the planner
      only guarantees the minimum.
- [ ] Structure index: every structure start (guaranteed + random) recorded with type, bounding box, centre into
      `ringworld:structure_index` as the structure-start stage runs during pregeneration (feeds atlas markers §8.4).
- [ ] `/ringworld structures` lists planned structures and whether discovered (op only shows coordinates).

---

## 6. Phase 3 — Teleport pads

### 6.1 Blocks & items
- [ ] `ringworld:receiver_pad` — block, 16×2×16 px slab-like pad (pressure-plate height ~2 px), sci-fi look:
      dark alloy base, glowing cyan ring/circuit inlay (emissive), slow animated pulse; light level 7.
      **Indestructible**: hardness −1, blast resistance 3.6M, piston `BLOCK`, not replaceable by fluids,
      in `wither_immune` / `dragon_immune` tags, survives `/fill … replace` only with explicit op command.
      Block entity stores `receiver_id`, biome id, display name.
- [ ] `ringworld:transmitter_pad` — same footprint, orange/amber inlay; mineable with pickaxe (iron tier?),
      drops itself, keeps no disc (disc drops on break). Block entity: 1-slot inventory (disc).
      Recipe: `D D D / D E D / D D D` (D = diamond, E = eye of ender) → 1 transmitter (decision D3).
- [ ] `ringworld:teleport_disc` — item with data component `{receiver_id, pos, dimension, biome, mode}`; tooltip
      shows biome name, coordinates and mode; texture: small holographic disc, tinted per mode; stack size 1.
- [ ] **Disc modes (D5):** exactly one of `players` (default, what a receiver hands out), `mobs`, `items`.
      Re-craft a disc to change its mode, keeping the link: disc + feather → `players`, disc + bone (or lead) →
      `mobs`, disc + hopper (or chest) → `items` (shapeless; ingredients to be tuned). A transmitter moves only
      entities of its disc's mode. A receiver accepts arrivals from any number of transmitters of any modes.
- [ ] Mob mode: any living non-player entity standing on the pad (not bosses, not leashed/ridden by a player?) —
      same charge time; item mode: item entities and XP orbs landing on the pad, sent instantly in batches.
- [ ] Models/textures: block models for both pads (inactive / linked / charging states), item models, disc.

### 6.2 Worldgen placement of receivers
- [ ] Exactly **one receiver per biome** (including cave biomes and the caldera). Position chosen by the
      planner: near biome segment centre, on a small generated plinth/landmark (alloy platform + beacon-like
      light column visible from afar); oceans: on a small floating alloy platform at sea level; cave biomes:
      in a small carved chamber reachable from the surface by a shaft or stairs.
- [ ] Persist the receiver registry `ringworld:receivers` (id → pos, biome). Re-place if missing on chunk load
      (it is indestructible, but guard against `/setblock`).
- [ ] Atlas auto-marker for receivers (§8.4) once found.

### 6.3 Behaviour
- [ ] Right-click receiver (empty hand or any) → spawn a disc linked to it (pops out above the pad); 1 s
      cooldown per player; unlimited discs.
- [ ] Right-click transmitter with disc in hand → open GUI with the disc slot pre-filled (disc moved in).
      Right-click without disc → open the GUI (1 slot + player inventory, shows linked destination & status).
      Disc can be taken out in the GUI; shift-click works; hopper interaction disabled (or allowed? default off).
- [ ] Teleport: player stands on a linked transmitter → 1.5 s charge (particles, rising hum, inlay brightens;
      cancel if player steps off) → teleport to receiver's top centre (safe-spot search 3×3 if obstructed),
      preserve yaw, zero velocity, play arrival sound/particles on both ends. Arrival cooldown 3 s so a player
      standing on a receiver does nothing and nobody ping-pongs.
- [ ] Cross-dimension (D4) via `entity.teleport_to_level`; force-load destination chunk before arrival.
- [ ] Many transmitters → one receiver: naturally supported (disc only references receiver id).
- [ ] Missing receiver (shouldn't happen) → GUI shows "Link lost", no teleport.
- [ ] Game tests: recipe, link, teleport, cooldown, break transmitter drops disc, receiver unbreakable
      (pickaxe, TNT, wither, piston, creeper).

---

## 7. Phase 4 — Localised weather & disasters

### 7.1 Design principles
1. **Local.** Every phenomenon is a *cell* with a position on the ring (X periodic, Z in band), radius/shape,
   intensity curve, lifetime and drift velocity. No global weather in a ring world.
2. **Visible from afar.** Every phenomenon has a far-visibility signature drawn on the distant ring (storm
   clouds, rain shafts, lightning flashes, dust walls, ash plumes, aurora ribbons, glowing lava).
3. **Temporary & distracting, not ruinous.** Effects are debuffs/challenges. Lasting world changes are never
   made, except where a *minimal* player setup prevents them (lightning rod, a roof, a wall, a door).
4. **Biome-flavoured.** Each biome has its own table; shared phenomena fill gaps.
5. **Telegraphed.** Phenomena ramp up (≥ 30–60 s build-up with cues: sky tint, sound, particles, atlas overlay)
   so a player can react.

### 7.2 Simulation (server)
- [ ] `WeatherCell { id, kind, center:(x,z), radius/shape, intensity(t), phase, velocity, seed, start, end }`
      stored in `ringworld:weather` SavedData; deterministic RNG per cell.
- [ ] Spawner: every N ticks per ring sector (e.g. 512-block sectors), roll the sector's dominant biome table
      (frequency, duration, season-like long cycles), respecting max concurrent cells per sector & globally.
- [ ] Prevailing winds: band of wind along ±X varying slowly with time and Z; cells drift with wind;
      wind vector field also used by gale/sandstorm effects.
- [ ] Persistent phenomena (volcano, sea surge) are long-lived cells with their own state machines.
- [ ] Simulation runs regardless of loaded chunks (cells are abstract); effects apply only in loaded chunks.
- [ ] Commands: `/ringworld weather list|spawn <kind> [x z] [radius] [duration]|clear [id|all]|forecast`
      (op); `/weather` in a ring world maps to "spawn/clear cell at the executor".
- [ ] Config: global frequency multiplier, per-kind enable, `disasterDestruction` (on/off), debuff strength,
      "calm mode" (cosmetic only).

### 7.3 Sync & client
- [ ] Broadcast compact cell list (kind, centre, radius, intensity, phase, velocity) to all ring clients on
      change + periodic resync; clients interpolate.
- [ ] Client computes local weather at the camera from cells → drives rain/snow renderer, sky tint, fog,
      sounds, screen effects.

### 7.4 Vanilla mechanics made local (mixins per SPIKE S7)
- [ ] `isRainingAt` / rain level / thunder level / precipitation become position-based from cells
      (cauldron filling, fire extinguishing, fishing speed, crop hydration, undead burning, drowned conversion,
      riptide, snow golem/snow layer & ice formation, lightning spawning, phantom/mob behaviour, sleeping-skips-weather).
- [ ] Disable the vanilla global weather cycle in ring worlds; sleeping clears cells within ~128 blocks of the bed? (decide).
- [ ] Rain/snow column renderer reads local intensity per column (smooth edges at cell boundary).

### 7.5 Shared toolbox of effects (implement once, used by many phenomena)
- [ ] **Visibility:** fog distance override (shortened effective render distance), fog colour, blindness pulses.
- [ ] **Wind:** push entities/projectiles/items/boats/elytra along a vector; arrow drift; particles streaking.
- [ ] **Temperature:** freeze ticks (as powder snow) unless leather armour/heat source within N blocks; heat
      exhaustion (extra hunger drain) unless shade/water/fire resistance.
- [ ] **Camera:** shake (`camera_shake` hook), screen overlays (`gui_layer_draw`: dust, frost, ash vignette).
- [ ] **Audio:** ambient loops & muffling (`muffle_sounds`).
- [ ] **Mob modifiers:** extra/fewer spawns, special mob types, aggression changes.
- [ ] **Growth modifiers:** crop/plant growth multipliers per area (`crop_grow`, `random_tick`, `is_fertile`).
- [ ] **HUD/instrument disruption:** compass & atlas player-marker jitter, clock spin.
- [ ] **Ephemeral blocks** (the only way phenomena touch blocks): `ringworld:ash_layer`, `drift_sand_layer`,
      `slush`/temporary snow, `flood_water` (still, non-flowing, doesn't break anything), `frost_glaze`,
      `cooling_lava`→`cooling_basalt`, `hail_pile`, `meteor_debris`.
      Rules: placed **only into air** (or onto their own kind), never replace/break existing blocks, never drop
      items, tracked per chunk in a chunk attachment with expiry; decay by random tick + catch-up cleanup on
      chunk load after the cell ended. Unit/game tests prove a scanned area returns byte-identical after an event.
- [ ] **Lightning** local to storm cells; lightning rods protect (vanilla behaviour = the minimal setup).
- [ ] **Vegetation-only fire** (`ringworld:brush_fire`): burns/destroys only grass, ferns, bushes, dead bushes,
      leaves of *natural* trees (persistent=false); never spreads to planks/wool/etc.; burnt plants regrow when
      the cell ends (store what burned in the chunk attachment and restore).

### 7.6 Phenomena catalog
Columns: **Where** · **Look (near / from afar)** · **Debuff / gameplay** · **Destruction & prevention**.
Durations are in-game; frequencies tunable.

#### Shared (any biome where it fits)
| Phenomenon | Where | Look | Debuff / gameplay | Destruction & prevention |
|---|---|---|---|---|
| Light shower | temperate/wet | vanilla rain, grey clouds; far: thin rain shafts | slight fog; crops +growth; fishing faster | none |
| **Deluge** | wet biomes | wall of rain, dark sky; far: black anvil cloud + dense shafts | **render distance → 2–4 chunks**, loud, hostile mobs spawn in daytime gloom, footsteps masked | none |
| Thunderstorm | most | lightning, gusts; far: flashes inside towering cloud | random strikes near players, mobs charged (creepers) | fire from strikes → **lightning rod** prevents |
| Fog bank | coasts, rivers, swamps, valleys | ground-hugging fog; far: white blanket | fog 16–32 blocks, sounds muffled, mobs spawn | none |
| Gale | open/high terrain | streaking particles, swaying leaves; far: bent cloud streaks | wind push, arrow drift, boats drift, elytra turbulence | none |
| Heat wave | warm biomes | shimmer post-effect; far: hazy orange band | faster hunger, slowness in full sun without water nearby | none |
| Cold snap | temperate/cold | frost on screen edges; far: pale blue haze | freeze ticks without leather/heat source; water surface freezes as `frost_glaze` (reverts) | none |
| Meteor shower (night) | any | streaks across sky; far: bright streaks visible across the ring | falling meteors (impact knockback, small fire-free blast that doesn't break blocks), leave `meteor_debris` with loot that crumbles after ~1 day | none (debris placed into air only) |
| Geomagnetic storm | any (ring-specific) | aurora + flickering sky; far: aurora sheet | compass/atlas marker spin, redstone comparators flicker? (cosmetic), XP orbs drift | none |
| Solar flare | any open sky (ring-specific: no atmosphere shield) | white-out sky flash, then glare | "Sunburn" (weakness + slow damage) when under open sky without a helmet; brief | none — any roof or helmet |
| Spin flutter | any (ring-specific: spin-gravity wobble) | floating dust, items bob; far: shimmering distortion | low gravity: slow falling + jump boost, mobs float, falling blocks drift | none |
| Shadow front | any (ring-specific: shade passing over) | darkness band sweeping along the ring; far: moving black band on ring surface | sudden night: hostile spawns, light-level-dependent stuff toggles | none |
| Seismic tremor | mountains, badlands, caldera | camera shake, dust puffs; far: dust plume | mining speed −, ladders slippery? pointed dripstone falls (vanilla), mobs stagger | none |

#### Biome-unique
| Phenomenon | Biome(s) | Look | Debuff / gameplay | Destruction & prevention |
|---|---|---|---|---|
| **Sandstorm** | desert | orange wall of dust; far: rolling dust wall | visibility 8–16 blocks, periodic blindness, husks spawn, `drift_sand_layer` accumulates in open air (blows away after) | none (only fills air) |
| Mirage | desert, badlands (day) | phantom oasis/structures on horizon & fake atlas blips | fake structure markers that vanish when approached; wanderer distraction | none |
| Dust devil | desert, savanna, badlands | small moving whirlwind | lifts and flings items/mobs/players a few blocks | none |
| Flash flood | badlands canyons, dry riverbeds | roaring water in canyon floors | `flood_water` fills low canyon air cells for hours; strong current pushes entities | none — water only enters air; walls/doors keep it out |
| Dry lightning / brush fire | savanna, plains in heat wave | rolling smoke; far: smoke column with orange glow | brush fire spreads over grass, ignites entities, smoke = blindness | vegetation-only, regrows; builds never burn |
| **Monsoon** | jungle, bamboo jungle | relentless deluge + steam | deluge debuffs + vines/bamboo/cocoa growth ×3, low areas puddle (`flood_water`) | none |
| Pollen bloom | jungle, flower forest, meadow, sunflower plains | golden haze, bees swarm | sneezing (small random knockback/camera jerk), bees anger, honey production up | none |
| Swamp miasma | swamp, mangrove swamp | sickly green low fog, will-o'-wisp lights | nausea/poison-lite in low pockets, wisps lure players off paths, witches spawn | none |
| **Tornado** | plains, sunflower plains, savanna | funnel cloud; far: huge funnel touching the ring | lifts entities, flings items, scatters dropped items, boats/minecarts; underground or under a solid roof = safe | none (no block breaking) |
| Hailstorm | plains, meadow, taiga | bouncing hail, loud | damage outdoors without helmet, `hail_pile` layers (melt), farmland under open sky trampled-to-dirt chance | crop trampling → **any roof/glass/slab cover** prevents |
| Petal storm | cherry grove | pink blizzard | visibility drop, hostile mobs pacified (calm), slight regeneration | none (positive-ish) |
| Gloom | dark forest, pale garden | thick dark haze, eyeblossoms open, creaking ambience | darkness effect pulses, creakings more frequent, mobs spawn | none |
| Blizzard | snowy plains, snowy taiga, grove, snowy slopes | whiteout; far: white storm wall | visibility 8 blocks, freeze ticks, temporary deep snow (`slush`) slows movement, strays spawn | none |
| Ice storm | taiga, old-growth taiga, windswept | glazed surfaces glitter | `frost_glaze` makes ground slippery (ice friction), freeze ticks | none |
| Aurora night | cold biomes | dancing ribbons; far: very visible | positive: XP bonus/luck, phantoms don't spawn | none |
| **Avalanche** | snowy/jagged/frozen peaks, snowy slopes | rumble, sliding snow cloud downslope | temporary snow burial (suffocation risk → dig out), knockback; telegraphed rumble | none (snow is ephemeral) |
| Altitude storm | peaks, stony peaks | lightning drawn to peaks, St. Elmo's fire on tools | strikes favour highest exposed player/mobs, tools spark | fire from strikes → **lightning rod** |
| **Hurricane / typhoon** | warm/lukewarm/deep oceans (drifts onto coasts) | giant spiral; far: the most visible ring event | gale + deluge + storm surge on coasts, drowned surge, boats capsize risk | none |
| Waterspout | oceans | rotating column | pulls boats/swimmers, lifts fish | none |
| Rogue waves | deep oceans | big swells (visual), spray | boats tossed/flipped (player ejected), swimmers pushed | none |
| Bioluminescent tide | warm/lukewarm ocean, beaches (night) | glowing water | positive: night vision underwater, fishing luck | none |
| Red tide | lukewarm ocean, mangrove | reddish water | eating fish gives hunger, guardians/drowned aggressive | none |
| **Storm surge / sea rise** | oceans, beaches, rivers, mangrove, mushroom fields | water creeping up shores; far: shoreline glistening | sea level +2–4 blocks for **1–3 days** via `flood_water` flood-filled from the ocean into air cells; drowned walk inland | none — only fills air; sealed buildings (doors/walls) stay dry; recedes fully |
| River flood | river, frozen river | swollen river | `flood_water` along banks, current pushes | none |
| Spore storm | mushroom fields | drifting spores | nausea, mushrooms pop up as ephemeral `spore_mushroom` (vanish), mooshroom breeding up | none |
| Dripstone quake | dripstone caves | falling dust, rumble | pointed dripstone falls (vanilla behaviour), camera shake | vanilla dripstone only |
| Spore shower | lush caves | glowing spores | glow berries ripen instantly, axolotls spawn, slight regeneration | none (positive) |
| Deep echo | deep dark | sculk pulses spread visually | darkness pulses, sculk sensors trigger, warden spawn threshold lowered | none |
| Rim shear wind | any band edge (ring-specific) | air streaming toward the rim | strong outward push near rim walls toward the void edges | none — fences/walls stop it (minimal setup) |

#### The volcano (`ringworld:volcanic_caldera`, persistent cell)
- [ ] Custom biome + custom feature: cone with crater, 3–5 radial lava channels (pre-carved gullies), basalt/
      blackstone/tuff palette, fumaroles.
- [ ] State machine (looping): **Dormant** (days) → **Rumbling** (camera shake, smoke) → **Eruption**
      (lava streams run down the channels as `cooling_lava` that turns to `cooling_basalt` and crumbles back to air
      after the cycle; volcanic bombs = fireballs that don't break blocks; volcanic lightning) → **Ashfall**
      (`ash_layer` accumulates within radius, visibility drop, cough/slowness without helmet) → Dormant.
- [ ] **Fertility boost:** farmland/crops under ash within radius get a `fertile_until` chunk/area attachment:
      crop growth ×2 (and bone-meal efficiency up) for N in-game days; eruptions repeat so it is semi-permanent.
- [ ] Destruction: only things placed in the pre-carved lava channels or the crater can burn → preventable by
      not building there / stone walls; lava never leaves channels (custom flow rules). Far signature: glow +
      plume visible across the ring.

### 7.7 Far-visibility rendering
- [ ] Render cells on the distant ring: volumetric-ish impostors (billboard stacks) for clouds/funnels/plumes/
      dust walls, rain shafts, lightning flashes (with delayed thunder sound by distance), aurora ribbons,
      ring-surface tint (shadow front, flood shine, ash grey, snow white), lava glow.
- [ ] LOD by angular size; cap draw cost; integrate with curved projection.
- [ ] Telescope view (§8.5) shows them in detail; atlas has a toggleable live weather overlay.

### 7.8 Balancing & tests
- [ ] Per-kind game tests: spawn cell at test area, run N ticks, assert debuff applied, assert block snapshot
      identical after cell end + cleanup (except documented, preventable cases).
- [ ] Soak test: 7 in-game days at 10× frequency on a Small ring; measure TPS/frame cost.

---

## 8. Phase 5 — Atlas & telescope

### 8.1 Personal atlas (not an item — D1, D2)
Design: `docs/design/Atlas-wireframe.png` + `docs/design/Atlas-wireframe-documentation.md` (2026-12-02).
The whole ring is shown at once: nothing is hidden until explored (D2 reworked 2026-12-02).
Done 2026-12-02 (`src/atlas/`), checked in game with one and two players: the ring drawn as a
scene of coloured faces (`draw_scene_with_quads`, no engine change), the map sampled on the server
with the far-terrain sampler (8-block cells, whole ring in about 26 s, sent at join so it is usually
there at the first opening; saved builds show), markers in a synced-by-payload player attachment,
Records and Link groups in `horizon-mod-data/ringworld/atlas.json`. As built: Atlas Records are made
by using a book on a cartography table (the table's own recipes can't take a book without an engine
change); the Atlas Link's recipe is a diamond and a compass; Records can be single-use with
`atlasRecordsSingleUse=true`; the band is drawn 2.5 times wider than it is so it reads beside the
radius; "Add marker" puts a ghost at the player. Not yet: auto structure markers (§8.4) for the
"structure markers only" merge choice.
- [x] Every player has one atlas, stored per player (player attachment or `ringworld:atlas/<uuid>` SavedData):
      their marker list and metadata. No discovery data.
- [x] Opened from an **Atlas button on the inventory screen** (`screen_init_post` on the inventory screen) and a
      **keybind** (default `M`, rebindable).
- [x] Map data: a low-resolution copy of the whole ring with real heights, player-built blocks included
      (terrain atlas §3.5 for unbuilt land, updated from saved/loaded chunks as players build). Sync to clients
      in tiles, on open and as tiles change.
- [x] **Atlas Records** item (`ringworld:atlas_records`): crafted in a cartography table (e.g. paper + book?),
      snapshots the crafting player's markers at that moment (data stored server-side by records id).
      Another player using it opens a **merge dialog** with checkboxes for markers (all / waypoints only /
      auto structure markers only / none), conflict handling for duplicate markers. The records item survives
      (can be handed around) unless config says single-use. Using your own records does nothing.
- [x] **Atlas Link** item (`ringworld:atlas_link`, crafted with a diamond + ?): links two (or more) players'
      atlases so markers sync **live**. Flow: player A uses link → it becomes bound to A; player B uses it → A and
      B join one link group. Unlink from the atlas screen. Groups persist.

### 8.2 Atlas screen (per the wireframe)
- [x] World map: a 3D rendering of the ring as seen from space, showing the low-resolution world with real
      block heights on the inner band (not a flat top-down image), player builds included.
- [x] Space background with small pixel-art stars far away that move as the ring is rotated about its axis.
- [x] Drag outside the ring: rotate the ring about its axis (like the earth spins).
- [x] Drag on the inner band: turn the band around itself (a wheel without spokes, seen from outside).
- [x] Only one rotation at a time.
- [x] Zoom: closest shows about 1/5 of the ring zoomed into a corner (as in the wireframe); farthest shows the
      whole ring.
- [x] Player: red dot on the inner band at their position, moving live; a small picture of their face (from
      their skin) with a V-shaped pointer pointing at the dot.
- [x] Button band along the bottom, full width, semi-translucent white/grey: **Exit** (left), **Add marker**,
      **Find self** (turns and zooms the view onto the player's dot).

### 8.3 Waypoints & markers (per the wireframe)
- [x] Click the inner band: a ghost marker appears there, with a name field above it and, between marker and
      name, a small read-only field with its x y z side by side; **Place marker** shows in the button band and
      places it. Name and coordinates stay shown on placed markers.
- [x] Click a placed marker: its name is editable again and **Remove marker** shows in the button band; it asks
      for confirmation, and **Yes, remove** removes the marker.
- [x] Markers are per player, stored in the player's atlas; shared via Atlas Records / Atlas Link (§8.1).
- [ ] Later (not in the wireframe): icons and colours, "show in world" beam / compass HUD, death marker (config).

### 8.4 Automatic structure markers
- [ ] When a player first comes near a structure (from the structure index §5), or surveys it with a telescope,
      add an auto marker to their atlas with the structure's icon and hover text ("Desert Pyramid",
      "Village (Savanna)", …). Auto markers can be hidden but not deleted (toggle per type).
- [ ] Icons per structure type (all from §5 list) + teleport receivers + volcano + biome labels (optional).
- [ ] Respect "mirage" fake markers (§7.6) — they appear as shimmering and vanish once the real area is surveyed.

### 8.5 Telescope block
- [ ] `ringworld:telescope` block (brass tube on tripod, rotates to view direction). Recipe e.g. copper ingots +
      spyglass + glass.
- [ ] Use (right-click) → telescope view: camera locked to block, mouse aims, scroll zooms (FOV down to ~1°,
      `compute_fov`/`zoom` hooks), vignette overlay, reticle shows target biome & distance along ring.
- [ ] Targeting: ray-cast from telescope against the ring geometry (curved, using the terrain atlas heightfield,
      since far terrain is not loaded chunks). Line-of-sight: telescope needs open sky above; target must be on
      the visible ring arc (not hidden behind near terrain or rim walls).
- [ ] Surveying: hold aim on a spot → progress ring fills (time scales with distance and inversely with zoom);
      marks the structures there in the user's atlas (§8.4). Weather at the target
      (fog, sandstorm, deluge, ash) slows or blocks surveying — ties the two systems together.
- [ ] Discovered structures from telescope surveys get auto markers (§8.4).
- [ ] Multiplayer: one user per telescope at a time.

---

## 9. Phase 6 — Content, assets & polish
- [ ] Textures/models: pads (3 states each), disc (per mode), atlas GUI (star sprites, button band, marker and player-pointer sprites, inventory button), Atlas Records + Atlas Link items, telescope (block + item),
      marker icon sheet (structures, waypoints), ephemeral blocks, weather particles & overlays, sky/aurora textures.
- [ ] Sounds: pad hum/charge/arrival, telescope creak, each weather kind's ambience, volcano rumble/eruption.
- [ ] Lang (en_us + nl_nl), advancements (visit all biomes "Full Circle", link first pad, survive each disaster,
      map the whole ring, find every structure).
- [ ] Real hull underside to match the Atlas: build the ring's bottom (the outer face under the band) in the
      world to mimic the Atlas hull texture (`assets/ringworld/textures/block/atlas_hull.png`): wide steel
      plates in staggered rows (longer along the ring), riveted seams, a heavy rib along the ring at regular
      intervals, and the odd grille and hatch, so the map and the real ring look alike from below.
- [ ] Recipe book categories, creative tab `ringworld`.
- [ ] Config screen (mod settings) for client & server options.
- [ ] Documentation: `README.md` (player guide), `docs/` (architecture, mixin map, formats).

## 10. Performance budgets
- [ ] Seam/fold logic: < 0.1 ms/tick server overhead on Medium with 50 entities near seam.
- [ ] Curved render: ≤ 10 % frame cost vs flat at 16 chunks.
- [ ] Weather: ≤ 0.5 ms/tick server with 30 active cells; far rendering ≤ 1 ms GPU.
- [ ] Atlas screen: 60 fps panning on full ring; map tile sync ≤ 1 KiB/s per player typical.
- [ ] Use Horizon's profiling tools (`docs/profiling.md`, `measuring-mod-calls`).

## 11. Testing strategy
- Pure Rust unit tests: geometry, mappings, settings codecs/migrations, climate path coverage, weather cell maths,
  map tiles, marker codecs.
- Game tests (`register_game_tests`): seam crossing, block entities, portals, rims, pads, ephemeral-block cleanup,
  weather debuffs, structure plan validity.
- Manual checklist per phase (rendering, UI, LAN, dedicated server) — rendering & sync cannot be proven by tests.

## 12. Upstream (Horizon) asks — drafts in `docs/upstream/README.md` (branch `ringworld/upstream-drafts`)
- [ ] **When horizon-rust/horizon is reachable again** (down since 2026-11-24 18:00, spam rate limit): post the
      #20417 review replies, PR comment and description edits drafted in `E:\pr-ready-logs17-replies.md`
      (resolve each thread by id); push local `76e6c5ac6d` (coordinate-map hook moved to
      `worldgen::coordinate_map`) to #20416 with pr_ready rerun + a short comment; merge `origin/main` into
      `ringworld/world-warp` (jitter `pack` conflict, resolution in that file) and rerun clippy + render tests.
- [~] **U1** Noise coordinate map (`CoordinateMap`, replaceable `coordinate_map_for`) — drafted, tests pass.
      Follow-up: carver seeding by canonical chunk X.
- [~] **U2** Periodic-X levels — NEXT, plan `docs/design/seamless-seam.md`; design doc `docs/design/periodic-levels.md`; needs a maintainer-agreed proposal
      before code. Until then: Tier-A seam in the mod.
- [~] **U3** World warp (`WorldWarp`, `Game::frame_world_warp`, warped CPU culling) — drafted, tests pass.
      Follow-up: clouds, weather columns, border, outlines, GPU culling under a warp.
- [~] **U4** `#[replaceable]` on stronghold `ring_searches` (moved from `ring_positions`, which only a test calls) — PR horizon-rust/horizon#20415 (ready for review). Random-spread placement for the
      guaranteed-structure planner uses `StructureCandidateSelector` from horizon-rust/horizon#20398 once it lands.
- [x] ~~U5/U6~~ dropped: `entity_place`, `bucket_empty`, `crop_grow_pre`, `is_fertile` hooks already cover them.
- [ ] Open issues (claim), split branches, run `tools/pr_ready.py`, open PRs — **needs your go-ahead** (posts publicly).

## 13. Milestone order (suggested)
1. **M0** Phase 0 scaffolding + spikes S1–S9 → revise this file.
2. **M1** Geometry + settings + rims + noise mapping (flat render) — walkable ring with seam fold.
3. **M2** Full seam gameplay parity (§3.4) + networking handshake.
4. **M3** Curved rendering, sky, fog, clouds + far-ring terrain atlas.
5. **M4** Create-world UI, RingWorld Map, commands, F3 → **parity release (v1.0)**.
6. **M5** Biome belt + guaranteed structures + structure index.
7. **M6** Teleport pads + receivers in worldgen.
8. **M7** Atlas item, screen, markers, auto structure markers.
9. **M8** Telescope.
10. **M9** Weather core (cells, sync, local vanilla weather, toolbox, ephemeral blocks) + shared phenomena.
11. **M10** Biome-unique phenomena + volcano + far-visibility rendering.
12. **M11** Assets/sounds/advancements polish, performance pass, docs → v2.0.

# Horizon-Ringworld — what we have, what we decided, what's next

A native Horizon (Minecraft Java 26.4.1 in Rust) mod that turns the Overworld into a ringworld: a band that
wraps around, closes overhead and is walled on both rims, with an atlas of the whole ring. All of its code
is our own (since 2026-12-07: the ring model, terrain-noise map and walls were rewritten from scratch).
Inspired by [RingWorld by Delaser](https://github.com/Delaser/RingWorld); the mod's description says so.
Localised weather and disasters were dropped on 2026-12-03.

Legend: `[ ]` todo · `[~]` in progress · `[x]` done · **UPSTREAM** = needs a change in Horizon itself.

---

## 1. Decisions

- **Mod type: native** (`[native]` in `horizon-mod.toml`, pinned to an exact Horizon build): the ring needs
  mixins into worldgen, chunk storage and rendering. Hooks, Parts and attachments wherever they fit.
- **Mod id** `ringworld`. **Licence AGPL-3.0**. Never copy other mods' code or Horizon source (LGPL-3.0) into
  the mod.
- **The ring is the Overworld of a ring world**; Nether and End stay vanilla. Non-ring worlds are untouched
  (every mixin early-outs when the level isn't a ring).
- **Coordinates:** X wraps with period C (the circumference), Z runs across the band (−W/2 … W/2−1), Y is
  vanilla. Gravity stays vanilla; the curve overhead is drawn, not simulated.
- **Default ring:** 16384 × 256, walls 213 high from the world's bottom (top block at Y 148) — the ring we have
  built and tested with. **The wall's blocks
  stay as they are now** (no palette or pattern choices); its height is an option (§4.2).
- **Building outside the band is allowed** (2026-11-26).
- **Atlas:** not an item. Every player has one (inventory button + `M`), the whole ring is shown at once with
  nothing to explore (2026-12-02). Shared with **Atlas Records** (made from a book on a cartography table;
  using someone else's opens a merge dialog; single-use with `atlasRecordsSingleUse=true`) and **Atlas Link**
  (diamond + compass; joins players' atlases so markers sync live; unlink from the atlas screen).
- **Villages:** by default only the plains village, in plains (2026-12-03; replaces "plains and snowy
  plains"); other villages default to never. See §4.2.
- **One mod, the ring.** Teleport pads and the telescope become separate mods, `ringworld-teleports` and
  `ringworld-telescope` (§5), that need this one.
- **Teleport pads** (§5.1): transmitter recipe 8 diamonds around an Eye of Ender; pads may send
  across dimensions; a disc moves players by default, re-crafted for mobs or items (one mode per disc), a
  receiver accepts any number and mode of discs.

---

## 2. Done

### 2.1 Project
- [x] Native mod scaffold, build route and test route: `docs/DEVELOPMENT.md` (developer engine build,
      prebuilt SDK, `native-build`, `horizon-ctl` driving, two-player LAN recipe).
- [x] Ring model (`src/ring/layout.rs`: radius C/2π, wrapping, band bounds, size checks) with unit tests.
- [x] Settings: a world's ring is its saved `<world>/horizon-mod-data/ringworld/options.properties` plus the
      world seed. Rings from before that file (3 December 2026) no longer open: the title screen says why and
      nothing in the world is written (2026-12-23, `src/mixins/refuse_old*.rs`; checked in game, 233 files the same).
      `config/ringworld.properties` holds the sizes for new worlds without an options screen (a dedicated
      server) and `atlasRecordsSingleUse`; `/ringworld info`.

### 2.2 Terrain and walls
- [x] Annular noise mapping: terrain repeats every C (engine coordinate-map hook, mod mixin;
      `src/ring/noise_map.rs`).
- [x] Our own wall (2026-12-07, `src/ring/wall.rs`): hull plating of polished basalt pillars round bays of
      about 32 blocks, tuff ribs, deepslate plates about 4 wide to 3 tall in staggered courses 10–14 tall
      (plain or mottled), stray basalt, tuff and cracked blocks strewn through them, scattered sea
      lanterns; pillars and ribs (lightly worn) run to the top, a cap of mixed blocks between them, whole
      but for small chips at its edges. Buttresses on the inner faces were considered and dropped.
      Replaced the ported wall; existing worlds get the new pattern only in chunks generated from now on.
- [x] World warp: the ring closes overhead once (engine, mod mixin).
- [x] Chunks are shaped as the generator finishes them (engine chunk-shaper hook): void outside the band,
      walls on both rims, a solid floor; no flashes, no after-load pass.
- [x] `final_density` bounded by the mod's `ringworld:ceiling` / `ringworld:floor` nodes; mountains fade
      toward the walls (`ringworld:fade`); tree crowns over a rim cleared; spring water on the walls cleared.
- [x] Far terrain (LOD) drawn as the ring: columns outside the band empty, rims as wall, tiles outside the band
      answered as void without sampling; steep columns sampled on their own so walls don't bleed.

### 2.3 The seamless seam
- [x] Engine periodic levels (`ringworld/periodic-levels`): walking, mobs, items, water, block entities,
      ticks, structures, loot, portals, compasses, maps, raids, leashes, bees, minecarts, multiplayer
      tracking — all across the seam and on copies a lap away. Status and checks:
      [`docs/design/seamless-seam.md`](docs/design/seamless-seam.md).

### 2.4 Atlas (`src/atlas/`, design `docs/design/Atlas-wireframe*`)
- [x] Per-player atlas, inventory button and `M` keybind; Records and Link as in §1; checked with one and
      two players.
- [x] The ring drawn in 3D from space with real heights and builds (`draw_scene_with_quads`), sampled on the
      server from the far-terrain sampler and sent at join; biome-tinted grass, foliage and water, hill shading.
- [x] Stars that turn with the ring; drag outside the ring spins it, drag on the band turns the wheel, one at a
      time; right/middle drag pans (in blocks, so zooming out stays near the ring); scroll zooms from the whole
      ring to deep close-ups.
- [x] Textures: brick wall faces without pillars or ledge bar, brick wall tops, plated steel hull; one wall
      texture scale at every zoom.
- [x] **Quality** slider (1–3): block detail of the whole-ring level and of two finer levels shown past zoom 1;
      finer tiles streamed from a server worker, only for what's on screen.
- [x] Fast drawing: back faces culled, flat tops merged, faces kept while the view is still, per-face depth
      order (no seeing inside the terrain).
- [x] Button band: Exit; centred Add marker / Find self / Reset view (Reset view resets zoom and centres the
      ring above the band); Markers and Player toggles.
- [x] Markers: click the band for a ghost with name and x y z; it is saved on the first letter typed; click a
      marker to rename or remove it (with confirmation).

---

## 3. Known issues

- [x] Seed 97 village on the wall top: fixed by `ab8ade2` (pieces reaching into a rim are left out), made after
      that world. Checked in game 2026-12-23 with seed 97, villages "By chance": the village at x 144 z 96, 10 blocks
      from the wall, stops at it; no foreign block in or on either wall there or beside ten other structures.
- [x] LAN guests learn the ring from the host when they join (2026-12-23, the Atlas's hello): the bend, and compasses
      the short way round. Checked with a bot that got the ring on joining, and with a client made to ignore its own
      ring; not with two real game clients at once.
- [x] Far terrain shows what players built outside the band (2026-12-23, `src/ring/builds.rs`), in columns up to 16
      blocks wide; and what they built past the seam, on every lap. The second was an
      engine bug, [#27408](https://github.com/horizon-rust/horizon/issues/27408), fixed in our
      [PR #27503](https://github.com/horizon-rust/horizon/pull/27503); the mod's workaround went on 2026-12-24.
- [x] A real dedicated server (2026-12-23): `level-type=ringworld:ringworld` with the sizes of `config/ringworld.properties`
      made an 8192 × 192 ring, and a player who joined saw it overhead with `horizon-lod-distance` 512. An old ring is
      refused there too. `docs/DEVELOPMENT.md` says how to run one.
- [x] Far terrain ends half a lap away (2026-12-23, `src/mixins/far_reach.rs`). On rings smaller than the default, LOD
      Distance 512 went round past the far side, and the next lap was drawn over the land and walls near the player.
- [x] The same with the render distance (2026-12-24, `src/mixins/near_reach.rs`): over half a lap, a chunk was wanted both ahead
      and behind, and the land round the player went missing for good. It ends two chunks short of half a lap now.
- [x] The Atlas showed the land of the ring opened before (2026-12-24, `src/atlas/server.rs`).
- [x] A player who teleported to another lap lost sight of the players near them (2026-12-24, `keep_to_players_laps`).
- [x] Two players side by side on different laps saw each other but couldn't hit each other, and got twice the monsters
      (2026-12-26, `src/laps_native.rs`, `src/ring/view.rs`). The server now moves who comes near another onto their lap, and
      who is alone back to the first. The player's own game goes on counting X as it did: no jump, no chunk sent again. Checked
      with [`docs/LAP-TESTS.md`](docs/LAP-TESTS.md). This also cured signs that lost their text, conduits without effect and
      silent pistons, note blocks and sculk sensors on every lap but the first.
- [ ] The same four are still wrong for a player who stands within 16 blocks past the seam, or near someone on the other side of
      it: Horizon issue #29136.
- [x] The first player to join a brand-new server waited a minute or more (2026-12-26, `src/mixins/spawn_area.rs`): Horizon let
      finished chunks round the spawn unload while the others were made, over and over (issue #29248). 1.2 s now.
- [ ] A player's wind charge flies through other players: Horizon's, and mended there after the nightly of 2026-12-23. Goes
      away with the next move to a newer nightly.
- [x] A ring opened while its player was in the Nether didn't know it was one until reopened (2026-12-23): no structure
      index, no death markers. The seed is now read from any open level.
- [x] Wardens on a copy (2026-12-23): two laps on, a warden heard a player across the seam, walked over it and killed
      them; from behind glass its sonic boom crossed the seam (10 damage and a push away).
- [x] Crops past the seam (2026-12-24): changes logged at a stored position now reach players on other laps, since
      Horizon PR #27014. The mods moved to the nightly of 2026-12-23 (`4d72ee1`); 9 of 9 crops grew on screen there.
- [x] Minecraft updates (2026-12-24): biomes and structures the mod has never heard of get their box (on), group, stretch or
      start, Atlas name and marker from the game's data. Worlds saved before keep their ring as it was. A unit test names what
      is new after an update, and `docs/MINECRAFT-UPDATES.md` lists what to decide then. 26.4.1 brought Ice Caves only.
- [x] Abandoned camps follow their biome's box (2026-12-22): those of the trimmed biomes are off by default.

---

## 4. NEXT — Ringworld world type and creation options (proposal, 2026-12-03)

### 4.1 Ringworld as its own world type, selected by default
- [x] A `ringworld:ringworld` world preset (`data/ringworld/worldgen/world_preset/ringworld.json`, vanilla's
      Default dimensions) listed **first** in the `#minecraft:normal` world-preset tag and **selected** when
      Create New World opens (`ring-default-preset` mixin at the head of the title's per-frame request drain:
      `Title` sits below the game crate). Checked in game 2026-12-03: the screen opens on Ringworld, the
      button cycles Ringworld → Default → Superflat → Large Biomes → AMPLIFIED → Single Biome, and it opens on
      Ringworld again on the next visit.
- [x] Choosing Ringworld makes the world a ring; choosing anything else gives a plain vanilla world (Horizon
      records the preset as `horizon:world_preset` in `world_gen_settings`; the `ring-final-density` mixin
      hands it to `src/preset.rs`). Checked in game: a Ringworld world is a 16384 × 256 ring, a Default world
      is vanilla. `enabledForNewWorlds` is gone.
- [x] Dedicated servers: `level-type=ringworld:ringworld` in `server.properties` (Horizon's server records no
      data-pack preset, so the mod reads the key itself). Run 2026-12-23: a ring of the size in the config, overhead for
      a player who joins with `horizon-lod-distance` set.
- [x] A **Customize** button beside World Type opens the Ringworld options (§4.2), drawn by the mod over the
      Create World screen (screen hooks on `world_create`, as the atlas draws its own screen). The choices are
      written to the new world's `options.properties` at creation and are fixed afterwards.

### 4.2 The options screen
Pages or sections, each with a short line of help. A **Reset to defaults** button puts every option back.
Every slider has a **mark at its default**, and every option's default is written in its hover text.

**Ring**
| Option | Kind | Default | Range / choices |
|---|---|---|---|
| Ring size | presets | **Default** | Small 8192 × 128 (half of Default each way) · **Default 16384 × 256** · Large 32768 × 512 (double each way) · Custom |
| Circumference (Custom) | slider + number | 16384 | 2048 … 65536, multiples of 16 |
| Width (Custom) | slider + number | 256 | 128 … 1024, multiples of 16 |
| Wall height | slider | **213** (top block at Y 148) | 128 … 376 blocks from the world's bottom (top block at Y 63 … 311; 376 keeps the clouds 8 above the wall, under Y 320) |
| Spawn biome | dropdown | **Random** | Random, or any biome set to ✓ |
| Ring river | toggle | **Off** | one continuous river all the way round the band; nothing else depends on it |

- [x] **Ring options built and checked in game (2026-12-03):** size buttons (chosen one framed), sliders with
      gold default marks (circumference on a log scale in steps of 256, width in 16s held under what the
      circumference allows, wall height), spawn biome list (Random + the game's Overworld biomes), ring river
      toggle (stored; no river yet), Reset to defaults, hover text with each default. Choices go into the
      Overworld stem (`ringworld:options`), so Done keeps and Cancel drops them; the new world is made at the
      chosen size and keeps them in `horizon-mod-data/ringworld/options.properties`. A 24320 × 768 custom
      ring with Cherry Grove spawn came out as chosen. The old terrain-atlas size cap (16.7 M one-block
      cells) is only a warning now: this mod's Atlas samples 8-block cells.
- [x] **Size preview** beside the Ring options, updated live as sizes change: a 2D drawing to scale — the ring
      seen from the side (a circle with its diameter) and the band's cross-section (width, wall height, floor)
      — so nothing has to render the whole ring. Under it: radius, lap time on foot, band area, and a warning
      when the ring is too small for the **✓** biomes (§4.3).
- [x] **Seed preview** (button "Preview seed"): the ring for the current seed and options drawn like the 3D
      atlas — spinnable, zoomable, biome-coloured, with the walls — sampled from the generator on a background
      thread at coarse cells (no chunks generated), with a progress bar. Regenerates when the seed or an
      option that changes terrain changes.
      Done (2026-12-03): the Ring tab's **Preview seed** opens the view in the
      options screen (drag turns, scroll zooms; the editor's own Done and Cancel stay live under it: Cancel
      returns to the options, Done closes the editor). The game crate's `seed-preview`
      module (`src/seed_preview_native.rs`) builds an Overworld generator over
      `generator::preview_entries` (the ring's final_density, climate, depth and terrain overrides for the
      options; no structures, no data packs) with the ring's noise map set for that thread only
      (`with_preview_noise`), and worker threads sample `surface_sample` at 16-block cells (coarser past
      40 000 cells), coloured like the Atlas (`atlas::map::cell_of`) and drawn with the Atlas's faces. The
      key is the seed plus every option but the structures. With the seed box empty it previews a random stand-in
      seed and Done reads **Use seed**: it puts that seed in the box and closes the editor (2026-12-07; Back
      dropped, it did what Cancel does). Until then Done and Cancel were dead under the preview, which
      swallowed every click.
      Checked on seed 97: the generator in a few seconds, the ring in ~20 s; the preview matches the
      created world's Atlas stretch for stretch; turning, zooming, Back and the empty-seed stand-in work.

Each biome and structure has a **three-way box** that cycles on click: **✓ always** (placed at least once,
guaranteed), **🎲 by chance** (vanilla generation decides, nothing guaranteed), **✗ never** (left out). The
box shows a checkmark, a die or a cross; hover text says which and what the default is.

**Spawn biomes**
- [x] One three-way box **per Overworld biome**, all **✓ always** by default, read from the biome registry at
      startup (so new biomes appear on their own), grouped: cold, temperate, warm, dry, ocean, cave. Each group
      has "set all to ✓ / 🎲 / ✗". **✓** biomes get a minimum area on the belt (§4.3); **✗** biomes are kept
      out of the belt and painted over by a neighbour if the climate makes one anyway.
- [x] **Cave biomes pull in their land:** a cave biome set to ✓ forces the surface biome it lies under to ✓;
      that box is greyed out with the hint "Needed by Deep Dark" (etc.) until the cave biome is changed.
      Proposed pairs (vanilla places these caves under such land):
      | Cave biome | Forces |
      |---|---|
      | Deep Dark | Jagged Peaks (mountains, low erosion) |
      | Dripstone Caves | Windswept Hills (high continentalness) |
      | Lush Caves | Jungle (high humidity) |

**Spawn structures**
- [x] One three-way box **per Overworld structure**, read from the structure registry. Defaults: everything
      **✓ always**, except villages: **plains village ✓**, the desert, savanna, snowy and taiga villages
      **✗ never**. Igloos have their own box (✓), so snowy plains keeps one without its village.
- [x] A **✓** structure is guaranteed only where its biome exists on the ring: a **✓** structure whose biomes are
      all **✗** shows a warning on the screen (its name turns red; the warning is in its hover text). **🎲** structures generate the vanilla way; **✗** structures
      never generate.

- [x] **Boxes built and checked in game (2026-12-03):** tabs Ring / Spawn biomes / Spawn structures; scrollable
      grouped lists (biomes: cold, temperate, warm, dry, mountains, ocean, cave; structures: villages, surface,
      abandoned camps, ruined portals, ocean, underground) with "Set all" boxes per group; a legend, hover text
      with each default; the land under a ✓ cave greyed with "needed by …". Structures and their biomes are
      read from the game's data folder (`worldgen/structure`, biome tags resolved). The spawn biome list offers
      only ✓ biomes and falls back to Random when its biome stops being ✓. Saved with the world as
      `biome.<id>=` / `structure.<id>=` lines (non-defaults only). Nothing acts on them until §4.3.

### 4.3 Making the guarantees happen
- [x] **Planner, ✗ structures and the void outside the band — built and checked in game (2026-12-03),
      `src/planner.rs`:** one extra structure set per ✓ structure (`ringworld:planned/<name>`), a
      `random_spread` whose spacing is the ring's circumference in chunks (one candidate per lap); the
      planner searches the salt that puts the candidate (the game's own java.util.Random formula) on a chunk
      of the band's centre line inside a core of a fitting biome segment, at least two chunks from the seam,
      starts of one layer (surface / underground) kept 3–6 chunks apart. 43 of 43 ✓ structures planned for
      the default options; `/locate` finds them where `/ringworld structures` says. ✗ structures leave
      vanilla's sets (a set left empty gets frequency 0). Everything outside the band is pinned to a climate
      only `minecraft:the_void` answers (two extra entries in the Overworld's table), so no structure starts
      outside the band any more: before, `/locate` sent players to strongholds and igloos in the void.
- [x] **Fixed: Lush Caves on the surface** (seed `1708721819518559300`, default options; world kept as
      `LushSurfaceBug` in `ringworld-dev`): at spawn, on Jagged Peaks 60 blocks from the wall, a Lush Caves
      surface with water. Two causes: (1) the walls' fade pressed terrain down in the final density while the
      biome source kept vanilla's depth, so pressed ground read as underground; worlds made with the options
      now press through `minecraft:overworld/depth` (`ringworld:fade_depth`), which terrain and biomes share
      (older rings keep the old fade); (2) the core's climate point sat 0.05 from Lush Caves' humidity, and
      vanilla picks the nearest entry, so any valley 0.2 deep turned to Lush Caves. Core points now keep
      clear of unwanted caves, and the audit checks each core biome still wins in a valley 0.3 deep.
- [x] **Fixed (2026-12-07): borders ran straight across the band; cliffs round plateaus.**
      - *Borders:* the belt is read at x pushed along the ring by a noise over x and z (`Belt::warp`, up to
        110 blocks, cells 256/128/64 along the ring and 96/48/24 across it, repeating every lap, nothing in a
        core), so a border winds across the band and now and then leaves a pocket of the neighbour.
      - *Cliffs then a plateau:* the core points sit wherever they are safest from cave biomes, which for
        most land (plains, forests, savanna, badlands…) is erosion ≈ −0.84; vanilla's terrain lifts such
        ground into a plateau, and the ramp to a neighbour at erosion +0.5 became a cliff. The terrain's
        erosion copy now aims each core at erosion 0 as near as one of its biome's entries allows
        (`TERRAIN_EROSION`; peaks keep −0.375, windswept +0.45); the biome still reads the pinned point.
        Same-seed comparison: cliffs and ravines gone.
      - *Too much water at borders:* vanilla's continentalness came in at 0.75 there and is below the
        coast about half the time, so borders between two land biomes sank. Continentalness now takes at
        most 0.35 (`CONTINENT_NOISE`); ocean segments are still full oceans.
- [x] **Fixed (2026-12-03): play-test feedback** on seed `-5956986707286621066`:
      - *Biomes started and stopped abruptly, cores were flat.* Cores are now 30 % of a segment (at least
        40 blocks either side of its centre) and keep as much of vanilla's noise as their biome's entry has
        room for; from the core's edge vanilla's share grows to 0.75 at the border, where the climate is
        `(1 − w)·belt + w·vanilla`, so neighbours run into each other with patches of other biomes. The
        terrain reads its own copies of erosion and weirdness (`ringworld:terrain/erosion`, `…/ridges`, at
        least 0.45 vanilla; `offset`, `factor`, `jaggedness` and `ridges_folded` point at them), so cores
        get hills and valleys while the biome stays certain (the savanna's flat hill now rolls to the sea).
      - *Bare stone with ore along the walls* (and round the savanna): the surface rules only run above
        `preliminary_surface_level`, which spelled out vanilla's depth and missed the walls' press; the
        ring's names the pressed `minecraft:overworld/depth`, so pressed ground gets its biome's surface.
      - *No far terrain (LODs):* far sampling asks above the world top, where `ringworld:fade_depth` went
        past its declared range and the engine's check panicked the far-sampling thread. The press now stops
        at the top. (Fresh Default worlds were fine before and after.)
      - *Caves above ground:* no Lush Caves at the surface round seed `-5956986707286621066`'s Jungle stretch
        any more (1426 surface samples); Dripstone and Sulfur Caves show at ~1 % of surface samples, in
        ravine floors, as in vanilla.
- [x] **Biome belt:** drive the climate parameters (temperature, humidity, continentalness, erosion,
      weirdness) as smooth functions of X around the ring (plus variation across the band and noise for natural
      borders), so the path through climate space visits every **✓** biome and avoids the **✗** ones; terrain uses the same
      continentalness/erosion so mountains sit under peak biomes and oceans under ocean biomes. Order cold →
      temperate → warm → hot and back, oceans by matching coasts, rivers between, cave biomes under fitting
      surfaces (deep dark under mountains, lush caves under humid land). Segment length scales with the
      circumference; a minimum area per biome.
- [x] **Biome audit** after the ring is sampled: any **✓** biome missing or too small, or a **✗** biome that slipped in, gets painted in before
      its chunks generate. Shown in `/ringworld biomes`.
- [x] **Structure planner:** for each **✓** structure, a deterministic start in a fitting biome segment, **clear
      of the seam and the walls** (fixes §3's village on the wall), saved with the world. Vanilla
      random placement still runs on top; the planner only guarantees the minimum. Width check for big
      footprints (mansion, monument) on narrow rings.
- [x] Random (🎲) structures are also kept off the walls: pieces that would reach into a rim are dropped, and a
      start whose first piece would is dropped whole (engine: `ChunkShaper::keeps_piece` on
      `ringworld/chunk-shaper`, the generator trims every new start; mod: the ring's shaper refuses pieces
      outside the interior). Checked on seed 97: mineshaft corridors at the wall faces 0 blocks (78 without
      the trim), the mineshaft itself still there.
- [x] ~~Random mineshafts don't show up~~ — they do (seed 97: chest carts of a random one at x≈4365, the
      planned one is at 224). `/locate` only ever reports the planned start: like vanilla's
      `findNearestMapStructure` it stops at the first search ring with a hit, counted in each set's own
      spacing, and the planned set's spacing spans the whole ring, so its start hits at ring 0.
- [x] `/ringworld structures nearest <id>` finds the nearest of a type, random or planned (2026-12-22); vanilla's
      `/locate` names the planned start even when a random one is nearer.
- [x] **✗ never** is enforced for random placement too (the structure set or its biome tags are filtered),
      so e.g. no desert village appears by chance.
- [x] **Structure index** (2026-12-22, `src/structures.rs`): every start seen, planned and random, with its box, saved
      with the world; feeds `/ringworld structures`. `take_newly_near` is ready for the atlas's automatic markers.
- [x] **Spawn:** Random picks a spot on land in any biome (vanilla's spawn search, inside the band); a chosen
      biome puts spawn near that biome segment's centre.
- [x] **Belt built and checked in game (2026-12-03), `src/belt.rs`:** the five climate density entries
      (temperature, vegetation, continents, erosion, ridges) become `belt(x) + weight(x) · vanilla` with two
      density nodes (`ringworld:belt`, `ringworld:belt_weight`); terrain reads the same entries. One segment
      per ✓ surface biome (rivers, beaches and shores half length), ordered by temperature band and
      continentalness, laid out up-and-back so the seam joins like the rest; a seed turns where it starts.
      Each segment's middle 45 % is its **core**: a climate point inside that biome's entry of the game's
      parameter table and no noise, so the biome fills the whole band there; between cores the belt eases
      over and vanilla's noise returns (up to 0.35), so borders wander and 🎲 biomes turn up. ✓ caves ride on
      a land segment whose point is inside both entries (the three fixed pairs, and any other cave such as
      Sulfur Caves on the land that overlaps it most). ✗ biomes are taken out of the Overworld's biome table
      (an inline multi-noise stem), so a neighbour fills in; `/locate biome` finds none. The audit is
      exact rather than a repaint: `/ringworld biomes` lists the segments and checks each ✓ biome (and cave)
      at its core. Spawn: the chosen biome's core, or for Random a land segment's core picked by the seed
      (the first test spawn landed in the sea and drowned). Rings made before the options keep vanilla's
      climate.
- [x] Unit tests: sample the biome source round the ring for many seeds × the three sizes → every **✓** biome
      present and no **✗** biome; planned structures inside the band and off the rims
      (`belt::tests`, `planner::tests`; with `RINGWORLD_BIOME_PARAMETERS=<resources>/biome-parameters/overworld.json` they also
      check the game's own tables). The structure half (2026-12-23) found that half
      the planned monuments touched a wall on Small rings and were dropped; the planner now takes the row that fits.
- [x] Every planned structure stands (2026-12-24): the planner asks the game's own generator where one really starts, and the
      plan is saved with the world (`horizon-mod-data/ringworld/plan.json`). 37 of 37 in the saved chunks of a default ring and
      of a dedicated server's; on 8192 × 128 one seed in ten has no spot for a desert pyramid.

### Decided (2026-12-03)
- Biomes and structures use the three-way box (✓ always / 🎲 by chance / ✗ never); defaults as above.
- The options are fixed once the world is made (the layout is baked into its chunks).
- Igloos are their own box and stay ✓ with the snowy village ✗.
- Size presets are built from Default (16384 × 256): Small half, Large double each way; wall height defaults
  to 213 (top block at Y 148) at every size.
- Ringworld is selected by default on Create New World.
- Reset to defaults button; default marks on sliders; defaults written down for every option.
- 2D size preview while editing sizes; 3D atlas-style seed preview.
- Biome order as in §4.3; cave biomes guaranteed and pulling in their land.
- Structures stay clear of the seam and the walls.
- Spawn biome dropdown, default Random. Ring river off by default.

---

## 4b. Publishing (2026-12-24)

All three repositories are public, AGPL-3.0. Players get mods from [Horizon's registry](https://github.com/horizon-rust/horizon-mods):
a GitHub release with the `.hmod`, then a pull request there with `mods/<id>.toml` and an icon. A reviewer reads the source; bugs
don't block a listing. `cargo horizon-mod build` packs each mod and `check` passes on all three (checker of `4d72ee1`, not yet the registry's own).

**Left, by hand**
- [ ] An icon for each mod: a square PNG, 64-1024 pixels, at most 256 KiB.
- [ ] The pull request on horizon-mods: `docs/publishing/README.md` has the steps, and an entry ready to copy for each mod.

**Done (2026-12-24)**
- [x] Pages, pictures and build proofs; releases `v0.1.0` of the three mods.
- [x] All three together on the nightly of 2026-12-23: a new default ring, a 2048 one, two players in split screen, and a
      dedicated server with one player, stopped and started again.
- [x] Before that: guaranteed structures (section 4.3), the render distance on small rings (section 3), pictures in the READMEs,
      no Horizon patches left in `docs/upstream`.

**After**
- [ ] The ring and the telescope use mixins, so they fit one Horizon build only: each nightly players move to needs a new version.
      The teleporters carry over by themselves.

## 5. Later

### 5.1 Companion mod `ringworld-teleports` (separate mod, needs `ringworld`)
Done 2026-12-23, in its own repository beside this one; its README says how it plays.

- [x] `receiver_pad`: sci-fi pad level with the floor, glowing cyan inlay, indestructible; **one per biome** on a small landmark (ocean:
      floating platform; cave biome: chamber with a shaft). Right-click gives a disc linked to it. All 36 of a Small
      ring were built and gave a disc.
- [x] `transmitter_pad`: amber inlay, mineable, one disc slot. Standing on a linked one charges 1.5 s, then teleports
      (a safe spot beside a blocked receiver, 3 s before the next). From any dimension, across the seam, and on a
      dedicated server.
- [x] `teleport_disc`: linked receiver, biome, mode (players / mobs / items, re-crafted to switch).
- [x] Receivers on the atlas (through the base mod's marker API).
- [x] Models, textures, sounds, its own advancements, 15 unit tests.
- [x] Base mod side: a small public API (`src/api.rs`: biome segments, structure index, atlas markers).

### 5.2 Companion mod `ringworld-telescope` (separate mod, needs `ringworld`)
Done 2026-12-23, in its own repository beside this one; its README says how it plays.

- [x] Telescope block: camera locked to it, mouse aims, scroll zooms to 1°; ray-cast against the ring's heightfield; open
      sky needed. Holding still surveys a spot and adds its structures to the atlas as automatic markers. Its own
      advancements, model, sounds, 11 unit tests. Also on a dedicated server.
- [x] The spot it rests on shows its real blocks, however far away: the server streams the chunks there in place of the
      player's own (`set_view_center`), out to the render distance, within some 5 seconds for land nobody visited. Round
      it is far terrain. The player is weightless meanwhile, since their own chunk isn't on their client.

### 5.3 Atlas follow-ups
- [x] Automatic structure markers (2026-12-23, `src/atlas/found.rs`): added when a player first comes near (64
      blocks; 16 for what lies underground, 4 for buried treasure), 13 kinds with their own icon and colour, a
      button on the atlas hides each kind, name on hover, not editable. Checked in game with a reload, and
      2026-12-23 with two linked players (host and a bot): each one's finds reached the other, none before linking.
- [x] Marker icons (10) and the 16 dye colours; biome names along the band with a Biomes toggle (2026-12-22). A
      linked guest gets the icons and colours (2026-12-23).
- [x] A compass HUD toward the tracked marker (Atlas: click a marker, Track; client setting) and a death marker
      (`deathMarkers` in `ringworld.properties`). Checked in game 2026-12-23.

### 5.4 Polish
- [x] **Hull under the band** (2026-12-22, `src/ring/hull.rs`), new chunks only: plating at Y -63 with lamps, ribs
      standing out at Y -64 (no light is kept below it), no bedrock: players can dig out (user's choice). Coarse far terrain doesn't show it.
- [x] **Advancements** tab, creative tab and lang file (2026-12-22, `src/advancements.rs`). Checked in game: Ringworld,
      On the Wall, Beyond the Wall, And Even Further Beyond, Cartographer, and Seen It All's progress.
- [x] Full Circle (one lap on the wall top, X 100 to 16484) and Seen It All to the end (all 37 planned kinds): checked in
      game 2026-12-23, as were the creative tab and the camps' defaults in the options screen.
- [x] Settings page (Options > Mods > Ringworld > Config, `src/settings.rs`): the Atlas's settings, and the
      switches of `ringworld.properties` for worlds you host. Ring sizes stay with the Create World screen.
- [x] README player guide (2026-12-23).
- [ ] Ring river: nothing makes a river yet, so the option is hidden since 2026-12-23 (still stored as off).

---

## 6. Upstream (Horizon)

Our engine work moved back to GitHub on 2026-12-10 (GitHub had come back with the same `main`; maintainers
port GitLab MRs there too). The GitLab MRs and issues are closed with a pointer. State in
`docs/upstream/SUBMIT.md`, the split plan in `docs/upstream/hook-split.md`. Open and ready on GitHub: #20415
structure markers, #20416 coordinate map, #20417 world warp (reworked: the bend is the mod's), #21334 chunk
shaper, #21335 far lattice, #21336 chunk alias (H1a), #21337 `server_packet_send` (H2), #21338
`move_entity_by` (H3), #21339 H1b, #21340 H1c, #21341 H4. GitLab !21386 periodic levels is closed, replaced by
the split. Below, `!N` are the old GitLab MR numbers.

- [x] Parity harness on structure-markers, coordinate-map, chunk-shaper, chunk-alias and clientbound-rewriter
      (2026-12-08, all pass; `management_protocol` fails on `main` too), results in the MR bodies; far-lattice
      in-game proof on !21384. Parity needs a short TEMP (`E:/ptmp`): with the 8.3 path the vanilla oracle
      can't open its loopback pipe.
- [x] H1b (GitHub #21339, issue #21329; was !21460) (ready; until !21395 merges it carries H1a's commits, H1b is `ffa1311918f`). pr_ready 27 min; its two Rust failures were main's at the base, fixed by !21417/!21420.
- [x] H1c (GitHub #21340, issue #21330; was !21476), ready, on !21460 (`ringworld/worldgen-alias`, H1c is `644d3b4e0ce`): starts only at
  stored chunks, beardifier and a structures-only pass across an aliased edge, decoration with neighbours at their
  aliases, /locate from the aliases, far terrain via `streaming/alias_lod.rs`. pr_ready 15 min; 10 worldgen
  harnesses pass.
- [x] H4 (GitHub #21341, issue #21333; was !21482), ready, on !21460 (`ringworld/alias-nearest`, H4 is `93b0a4a4490`, main merged in at
  `48c76054590`): `ChunkAlias::nearest` at due ticks, block entity ticks, pistons, sculk, portal search, entity
  tracking and the compass. Offered ahead of rdbtCVS's agreement; note on #20413 2026-12-08. 14 of 15 harnesses pass;
  `redstone` fails identically on main.
- WSL builds: disk 250 GB, sccache, 6 jobs (`tools/pr-ready-wsl.sh`). pr_ready's cargo stops at the first failing
  binary (client-lib, main's two broken tests at base `1178e25e2`): rerun later crates with `--no-fail-fast`.
- [x] Review round 2026-12-10: every CodeRabbit comment on #21334, #21336–#21341 fixed or answered (H1a merged
      into H1b, H1b into H1c and H4); the old #20417 comments answered (the rework had fixed them). `ChunkAlias`
      now says the neighbourhood moves along (`stored(c + d) == stored(stored(c) + d)`): a ring or torus
      qualifies, one chunk mapped alone or two regions linked at a seam don't.
- [x] H1c follow-up: structures across an aliased edge are found when the game asks which structure a spot is in. The
      engine does it since #21340. Checked in game 2026-12-23 on laps 0, 1, 2 and −1: a mineshaft corridor over the
      seam is found on both sides of it, and nothing just outside it.
- [x] The mod's loop runs on main's hooks (2026-12-22, main `0775370`, Minecraft 26.4.1): the chunk alias
      (`src/mixins/chunk_alias.rs`), `clientbound_rewriter_for` (`src/ring/view.rs`) and `EntityRef::move_by`.

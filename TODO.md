# Horizon-Ringworld — what we have, what we decided, what's next

A native Horizon (Minecraft Java 26.3 in Rust) mod that turns the Overworld into a ringworld: a band that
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
- **Teleport pads** (planned, §5.1): transmitter recipe 8 diamonds around an Eye of Ender; pads may send
  across dimensions; a disc moves players by default, re-crafted for mobs or items (one mode per disc), a
  receiver accepts any number and mode of discs.

---

## 2. Done

### 2.1 Project
- [x] Native mod scaffold, build route and test route: `docs/DEVELOPMENT.md` (developer engine build,
      prebuilt SDK, `native-build`, `horizon-ctl` driving, two-player LAN recipe).
- [x] Ring model (`src/ring/layout.rs`: radius C/2π, wrapping, band bounds, size checks) with unit tests.
- [x] Settings: a world's ring is its saved `<world>/horizon-mod-data/ringworld/options.properties` plus the
      world seed; worlds from before that file read their sizes from the old `settings.properties`.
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

- [ ] **Seed 97 village on the wall top** (width 256, C 16384; world `ArtCheck` in `ringworld-dev`): a village
      street near x 30 z 45 overhangs the inner wall's top with a villager and golem on it. Structures are
      placed with the generator's heights, which don't know the walls; pieces reaching into a rim should be
      cut off or the structure moved off the rim. Folds into §4.3's structure planner.
- [ ] **LAN guests never learn the ring period** (needs a host-to-guest message): their compasses and anything
      else client-side that needs the period use the stored copy.
- [ ] Far terrain outside the band doesn't show what players built there (keep skipping untouched void).
- [ ] A dedicated server's far terrain (`lod_net`) isn't wrapped as the ring yet.
- [ ] Worlds made before 2026-11-25 can show far terrain unshaped where half-generated chunks were saved.
- [ ] Wardens on a copy untested.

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
- [~] Dedicated servers: `level-type=ringworld:ringworld` in `server.properties` (Horizon's server records no
      data-pack preset, so the mod reads the key itself). Not yet run: needs a server folder with the EULA
      accepted.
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
- [ ] `/locate` for a ✓ structure that also places randomly (mineshaft, ruined portal, …) names the planned
      start even when a random one is nearer. Vanilla behaviour for overlapping sets; maybe have
      `/ringworld structures` list the nearest of either (§5.2 structure index).
- [x] **✗ never** is enforced for random placement too (the structure set or its biome tags are filtered),
      so e.g. no desert village appears by chance.
- [ ] **Structure index:** every structure start (planned and random) recorded with type, box and centre —
      feeds `/ringworld structures` and the atlas's automatic markers (§5.2).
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
- [~] Unit tests: sample the biome source round the ring for many seeds × the three sizes → every **✓** biome
      present and no **✗** biome; planned structures inside the band and off the rims. Biome half done
      (`belt::tests`; with `RINGWORLD_BIOME_PARAMETERS=<resources>/biome-parameters/overworld.json` they also
      check the game's own table, 20 seeds × 3 sizes).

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

## 5. Later

### 5.1 Companion mod `ringworld-teleports` (separate mod, needs `ringworld`)
- [ ] `receiver_pad`: thin sci-fi pad, glowing cyan inlay, indestructible; **one per biome**, placed on a small
      landmark (ocean: floating platform; cave biome: chamber with a shaft) using the base mod's biome belt.
      Right-click gives a disc linked to it.
- [ ] `transmitter_pad`: amber inlay, mineable, one disc slot (GUI). Standing on a linked one charges 1.5 s,
      then teleports to the receiver (safe-spot search, arrival cooldown). Cross-dimension.
- [ ] `teleport_disc`: linked receiver, biome, mode (players / mobs / items, re-crafted to switch).
- [ ] Receivers on the atlas (through the base mod's marker API).
- [ ] Models and textures (pad states, disc per mode), sounds, game tests, its own advancements.
- [ ] Base mod side: a small public API (biome segments, structure index, add an atlas marker) for companion
      mods.

### 5.2 Companion mod `ringworld-telescope` (separate mod, needs `ringworld`)
- [ ] Telescope block: camera locked to it, mouse aims, scroll zooms to ~1°; ray-cast against the ring's
      heightfield; open sky needed. Holding aim surveys a spot and adds its structures to the atlas as automatic
      markers (§5.3). Its own advancements.

### 5.3 Atlas follow-ups
- [ ] Automatic structure markers from the structure index when a player first comes near a structure (or
      surveys it with the telescope mod); icons per type; hideable per type, not deletable. Also enables the
      merge dialog's "structure markers only".
- [ ] Marker icons and colours, a beam or compass HUD toward a marker, a death marker (config).
- [ ] Biome labels on the atlas.

### 5.4 Polish
- [ ] **Real hull underside to match the Atlas:** build the ring's outer face under the band in the world to
      look like `assets/ringworld/textures/block/atlas_hull.png` (wide staggered steel plates, riveted seams, a
      heavy rib every so often, the odd grille and hatch).
- [ ] English lang file, creative tab.
- [ ] **Advancements** (proposal, tab "Ringworld"):
      | Advancement | How |
      |---|---|
      | **Ringworld** (tab root) | Enter a ring world |
      | **On the Wall** | Stand on top of a rim wall |
      | **Beyond the Wall** | Stand outside the band |
      | **And Even Further Beyond** | Stand 150 blocks outside a wall |
      | **Cartographer** | Place your first atlas marker |
      | **Full Circle** | Walk (or ride) one whole lap of the ring |
      | **Seen It All** | Come near every structure type set to ✓ in your world (challenge) |
- [ ] Mod settings screen for client and server options; README player guide.

---

## 6. Upstream (Horizon)

Horizon is on GitLab now (`gitlab.com/horizon-rust/horizon`). State in `docs/upstream/SUBMIT.md`. Draft MRs
from the fork `Joey-Einerhand/horizon`, opened 2026-12-07 with main merged: !21380 structure markers, !21381
coordinate map, !21382 world warp (these replace !20415–!20417, whose source branches couldn't be updated),
!21383 chunk shaper (#21342), !21384 far lattice (#21343). !21386 periodic levels (#21344, implementing the
proposal #20413). Each draft is marked ready once its `pr_ready` block is in.

# When Minecraft updates

New biomes and structures work without a change to the mod: it reads both from the game's own data. This is what to look at
all the same, and what only a person can decide.

**Start with the unit tests** against the new version's data, once the pin has moved (`DEVELOPMENT.md`, "Moving the pin"):

```
RINGWORLD_BIOME_PARAMETERS=<game data>/biome-parameters/overworld.json bash tools/test.sh
```

`the_games_biomes_and_structures_have_been_gone_through` names everything that came or went since the last time. When it
passes there is nothing new, and only "Every update" below is left. When you are done, add a row for the version to
`src/create/known.rs`; the first row stays as it is, since the oldest saved worlds are read by it.

## What happens by itself

| New | Where | What it gets |
|---|---|---|
| Biome | Options screen | A box, on, in a group told by its data: Cave (no surface entry), Ocean and Mountains (tags), else by temperature and rain |
| | Ring | A stretch of its own; a cave biome goes under the land whose climate suits it best |
| | Atlas | Its name on the band, its own grass, leaf and water colours |
| | Teleports | A receiver, and a disc with its name |
| Structure | Options screen | A box, on, under Underground or Surface |
| | Ring | One planned start in a biome it can stand in; left out when it belongs to the Nether or End |
| | Atlas | A marker with its name when a player comes near, under "Other structures"; from 16 blocks when it is buried, else 64 |
| | Telescope | Found when it isn't buried |
| Abandoned camp | Options screen | Follows the box of the biome its name says |

Worlds made before the update keep their ring as it was (`RingOptions::decode_saved`): a new biome is off there, because a
stretch for it would move every other one, and a new structure comes by chance in land not generated yet.

## New biomes: decide

- [ ] Should it be off by default? Only if it is a variant with nothing of its own: `TRIMMED_BIOMES` in `src/create/options.rs`.
- [ ] Is its group on the options screen right? Otherwise name it in `named_biome_group`, `src/create/catalog.rs`.
- [ ] A cave biome: is the land it lies under a good match, and should turning the cave on force that land? `CAVE_LAND` in
      `src/create/options.rs`. `/ringworld biomes` lists it
      under "Not where planned" when no land suits it.
- [ ] A river, beach or shore whose name has none of `ocean`, `river`, `beach`: `share` (half a stretch) and `is_land` (no
      spawning there) in `src/belt.rs`.
- [ ] Stand in it on a new world: the land isn't a plateau or under water, and it looks right on the Atlas and in far terrain.

## New structures: decide

- [ ] Should it be off by default? `default_structure` in `src/create/options.rs`. **A new village is off by itself**: only the
      plains village is on.
- [ ] Its group on the options screen: `named_structure_group` in `src/create/catalog.rs`.
- [ ] Its marker: a kind in `KINDS`, `src/atlas/found.rs` (icon and colour together must be unique), so it can be hidden by itself.
      A test fails until each structure in `known.rs` has one.
- [ ] Add it to `data/ringworld/advancement/seen_it_all.json` (a test compares it with `known.rs`). If it always lies deep, also
      to `DEEP` in `src/advancements.rs`.
- [ ] Is it large? `clearance` (chunks to its neighbours) and `reach` (its first piece must stay off the walls) in `src/planner.rs`.
- [ ] Is it buried but the data doesn't say so (like strongholds before `terrain_adaptation`)? `BURIED` in `src/create/catalog.rs`.
- [ ] Placed in a new way (not `random_spread` or `concentric_rings`)? `Sets::parse` in `src/structures.rs`.
- [ ] `/ringworld structures nearest <id>`, go there, and see that it is whole and its marker appears.

## Every update

- [ ] World generation: do `belt::DENSITIES`, and `FINAL_DENSITY`, `DEPTH`, `PRELIMINARY` and `TERRAIN_READERS` in
      `src/generator.rs`, still exist under those names in `worldgen/densities.json`? Missing ones make a vanilla climate, which
      `/ringworld info` reports.
- [ ] Has the biome table changed for biomes that were there already? Old worlds then get other borders in new land: say so in
      the release notes. Compare `biome-parameters/overworld.json` of both versions.
- [ ] World height and sea level unchanged? `WORLD_MIN_Y` and the wall heights in `src/ring/layout.rs`.
- [ ] Blocks the mod builds with still exist: `src/ring/hull.rs`, `src/ring/wall.rs`, `landmark.rs` in the teleports mod.
- [ ] New plants, trees or ground blocks: does the teleports mod take one for a building by its name (`built` in its `src/sites.rs`)?.
- [ ] New mobs, vehicles or projectiles cross the seam (ride or lead one over it), and compasses and maps still work there.
- [ ] A dedicated server starts a ring, and a world from the version before opens unchanged. Copy it first: an upgraded world
      can't go back.
- [ ] The tests of all three mods, then a new ring: walk over the seam, look up, open the Atlas, use a disc and the telescope.
- [ ] The version named in `README.md`, `TODO.md` and `game = "…"` in the three `horizon-mod.toml`.

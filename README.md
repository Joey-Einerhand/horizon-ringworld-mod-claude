# Ringworld

A mod for [Horizon](https://github.com/horizon-rust/horizon) (Minecraft Java 26.4.1) that turns the Overworld into a
ringworld: a band of land with a wall along each edge, that closes on itself. Look up and you see the rest of the
world curving overhead. Walk far enough and you are back where you started.

![A cherry grove on the ring, with the rest of the world rising up ahead](docs/pictures/ring.jpg)

The Nether and the End stay as they are, and so does every world that isn't a ring.

Inspired by [RingWorld by Delaser](https://github.com/Delaser/RingWorld).

## Installing

1. Download `ringworld-0.1.1.hmod` from the [latest release](https://github.com/Joey-Einerhand/horizon-ringworld-mod-claude/releases/latest)
   and put it in the `horizon-native-mods` folder of your game folder (the one that holds `options.txt`).
2. Turn it on on the launcher's **Mods** page. The launcher builds it, which takes a while the first time.

It is made for one Horizon build, the nightly of 2026-12-23. On another one the launcher may refuse to build it: look for a newer
release then.

Everyone who joins a ring world needs the mod too, in the same version.

## Making a ring

On **Create New World**, World Type is already **Ringworld**. The **Customize** button beside it opens the options.
They are fixed once the world is made.

| Option | Default | Choices |
| --- | --- | --- |
| Ring size | Default, 16384 × 256 blocks | Small 8192 × 128, Large 32768 × 512, or Custom |
| Wall height | 213, its top at Y 148 | 128 to 376 blocks from the bottom of the world |
| Spawn biome | Random | Any biome set to ✓ |

**Preview seed** shows the ring a seed gives before you make the world.

On the **Spawn biomes** and **Spawn structures** pages, click a box to change it:

- **✓ always**: on the ring at least once, as far as there is a place it can stand. Making the world looks for one, which takes a few
  seconds; the rare structure without any is left out.
- **🎲 by chance**: wherever normal world generation puts it, or nowhere.
- **✗ never**: left out.

A cave biome set to ✓ also turns on the land it lies under. More biomes on ✓ means a shorter stretch for each, so a
small ring is best with fewer of them.

## Living on the ring

- The seam where the ring closes can't be seen or felt. Builds, mobs, redstone, water and maps carry on across it.
- X keeps counting up as you go round: on the default ring, X 100 and X 16484 are the same place.
- Compasses point the short way round.
- Players meet normally however many times each has gone round: they can fight, trade and share mobs, and nothing spawns
  double for them.
- You can climb the walls, build on them, go over them, and dig out through the bottom. Outside is only the void.
- Far terrain shows the whole ring, with what players built on it and just outside it.
- On a ring under 4096 blocks round, the render distance stops just short of half a lap.

## The Atlas

Press **M**, or the button in your inventory, for a map of the whole ring. There is nothing to explore first. The key
can be changed in Controls.

![The Atlas over an autumn forest](docs/pictures/atlas.jpg)

- **Drag** the space around the ring to spin it, or drag the band to turn it like a wheel. **Right-drag** moves the view,
  and **scroll** zooms from the whole ring down to single builds.
- **Add marker**, then click the band and type a name. Each marker can have its own icon and colour.
- **Click a marker** to rename, track or remove it.
- **Track** puts a compass at the top of the screen that points to that marker and shows how far it is.
- **Structures** are marked when you come near one: 64 blocks, 16 for those underground, 4 for buried treasure. The
  buttons on the right hide each kind.
- **Your last death** on the ring is marked with a skull. The next death moves it.

### Sharing it

- **Atlas Records**: use a book on a cartography table. It becomes a copy of your markers. Another player using it
  chooses which ones to add to their own Atlas.
- **Atlas Link**: craft a diamond and a compass together. Use it once to bind it to yourself, then have another player
  use it. From then on you share all markers, also those either of you adds later. **Unlink** in the Atlas ends it.

## Settings

**Options > Mods > Ringworld > Config** has the Atlas's map quality, what it shows, and the marker compass. Two more are for
worlds you host: death markers, and whether Atlas Records are used up when someone merges them.

## Commands

| Command | Shows |
| --- | --- |
| `/ringworld info` | The size of this ring |
| `/ringworld biomes` | The stretches of biome round the ring |
| `/ringworld structures` | The structures on the ring |
| `/ringworld structures nearest <structure>` | The nearest one of a kind |

`/locate` also works, but it can name the one ✓ promised you when another is nearer.

## Advancements

The Ringworld tab has seven, among them **Full Circle** (walk or ride one whole lap; flying and teleporting don't count)
and **Seen It All** (come near every kind of structure your ring was made to hold).

## Dedicated servers

Players join with this mod installed. They need nothing else: the server tells them the ring's size.

1. Set the world type before the world is made: `level_type = "ringworld:ringworld"` in Horizon's `server.toml`, or
   `level-type=ringworld:ringworld` in `server.properties`.
2. Set the ring's size in `config/ringworld.properties`: `circumferenceBlocks`, `widthBlocks` and `wallHeightBlocks`.
   It is read when the world is made; an existing world keeps its size.
3. For the ring overhead, set `horizon-lod-distance` to how far players may see, in chunks: under `[properties]` in
   `server.toml`, or in `server.properties`. It is 0, off, unless you set it. 512 reaches all the way round the default ring.
   Players also need a high enough LOD Distance in their own Video Settings.

On its first start the server logs `Failed to parse level-type ringworld:ringworld, defaulting to minecraft:normal`. That is
harmless: Horizon doesn't know the mod's world type there, and the mod makes the ring anyway. `/ringworld info` shows it.

`deathMarkers` and `atlasRecordsSingleUse` in `config/ringworld.properties` are the two switches from the settings page.

A world opened to LAN never sends far terrain to guests, so they see the land near them but not the ring overhead.
That is how Horizon works for every world.

## Addons

- [Teleporters](https://github.com/Joey-Einerhand/horizon-ringworld-addon-teleporters): pads and discs that take you round the ring.
- [Telescope](https://github.com/Joey-Einerhand/horizon-ringworld-addon-telescope): look at the far side, and put what you find on your Atlas.

## For mod authors

A mod that lists `ringworld` under `[dependencies]` in its `horizon-mod.toml` can call [`ringworld::api`](src/api.rs): the
ring's measures, its biome segments, the structures it knows (and surveying for more), and markers on a player's atlas.

## More

[`TODO.md`](TODO.md) has what is done and what is next, and [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) says how to build
and test the mod. AGPL-3.0, © 2026 Joey Einerhand.

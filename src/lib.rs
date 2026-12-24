//! Horizon-Ringworld: the Overworld as a ring. The launcher compiles this crate against the pinned
//! game and calls the hooks below (docs/modding/src/start/writing-hooks.md in the Horizon repo).
//!
//! `ring` is the pure model; `state` holds what the running
//! game has loaded; this file connects them to the game.

use mod_api::{
    self, ClientHost, ClientTickPreEvent, KeyConflictContext, KeyRegistration, RenderFrameEvent,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent, AttachmentCodec, RightClickBlockEvent, RightClickItemEvent, AttachmentError, AttachmentType, BlockEdit, BlockRun, BlockState,
    ChunkLoadEvent, Command, Compound, Config, ConfigKind, ConfigLoadingEvent, ConfigPath,
    ConfigReloadingEvent, CreateSpawnPositionEvent, Flow, Heightmap, Holder, Hooks,
    HostBlockStates, HostSide, LevelLoadEvent, PlayerLoggedInEvent, RegisterCommandsEvent,
    RegisterConfigsEvent, Registrar, RegistrationContext, RunModCommandEvent, ServerHost,
    ServerStartedEvent, ServerStoppedEvent, ServerTickEvent, ServerTickPhase, StateConstraint,
    StatePredicate, Tag, Text, PresetEditor, RegisterPresetEditorsEvent,
    ClientPlayerLoggingOutEvent, GuiLayerPostEvent, LivingDeathPostEvent, SettingChangedEvent, CommandArgumentValue, ServerStoppingEvent, WorldSavedEvent,
};

pub mod advancements;
pub mod api;
pub mod atlas;
pub mod belt;
pub mod create;
pub mod deep;
pub mod generator;
pub mod planner;
pub mod preset;
pub mod ring;
mod state;
pub mod settings;
pub mod structures;
pub mod warp;

use ring::{Ring, RingError, wall::Walls};

pub const MOD_ID: &str = "ringworld";
/// The mod's version, as in `horizon-mod.toml` and `Cargo.toml` (the launcher's rustc sets no
/// `CARGO_PKG_VERSION`; a test keeps the three equal).
pub const VERSION: &str = "0.1.0";
const OVERWORLD: &str = "minecraft:overworld";
/// Ticks before an exterior chunk is cleared once more (water flowing in from neighbours).
const RECLEAR_DELAY_TICKS: u64 = 100;

/// Saved on each Overworld chunk once it has its ring shape, so a chunk that unloaded before its turn
/// (or was generated before the ring existed) gets it on its next load, and none gets it twice.
static SHAPED: AttachmentType<bool> = AttachmentType {
    namespace: MOD_ID,
    name: "shaped",
    default: || false,
    codec: Some(AttachmentCodec {
        encode: |shaped| Ok([("shaped".into(), Tag::Int(i32::from(*shaped)))].into()),
        decode: |data: &Compound| match data.get(&"shaped".into()) {
            Some(Tag::Int(v)) => Ok(*v != 0),
            _ => Err(AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};
/// How many new chunks get their ring shape per server tick: those by a wall or outside the band
/// (they show the generator's terrain until then), and the inner ones (only their floor changes).
const URGENT_CHUNKS_PER_TICK: usize = 64;
const CHUNKS_PER_TICK: usize = 8;
/// The Overworld's sea level: spring water left over the walls' faces is cleared above it.
const SEA_LEVEL: i32 = 63;

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl Hooks for Mod {
    /// The density nodes the `ring-final-density` mixin bounds the Overworld's terrain with.
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        registrar.register_density_function_type(generator::CEILING, generator::BoundType::CEILING);
        registrar.register_density_function_type(generator::FLOOR, generator::BoundType::FLOOR);
        registrar.register_density_function_type(generator::FADE_DEPTH, generator::BoundType::FADE_DEPTH);
        registrar.register_density_function_type(deep::DEEP, deep::DeepType);
        registrar.register_density_function_type(belt::VALUE, belt::BeltType::VALUE);
        registrar.register_density_function_type(belt::WEIGHT, belt::BeltType::WEIGHT);
        atlas::net::register(registrar);
        settings::register(registrar);
        registrar.register_key_mapping(
            KeyRegistration::new(atlas::client::KEY, "key.keyboard.m")
                .label("key.ringworld.atlas")
                .category("key.categories.ringworld")
                .context(KeyConflictContext::InGame),
        );
    }

    /// `config/ringworld.properties`, the sizes for new worlds nobody picks options for, written
    /// with the defaults when missing.
    fn register_configs(&self, _: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        let default = ring::config::Config::default().to_properties();
        event
            .configs
            .push(Config::new(MOD_ID, ConfigKind::Common, &default).file(ring::config::FILE_NAME));
    }

    fn config_loading(&self, _: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == MOD_ID {
            state::set_config(ring::config::Config::parse(&event.config.text));
        }
    }

    fn config_reloading(&self, _: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        if event.config.mod_id == MOD_ID {
            state::set_config(ring::config::Config::parse(&event.config.text));
        }
    }

    /// Vanilla picks a spawn only for a new world: the moment to decide whether it is a ring, and to
    /// save its settings for good.
    fn create_spawn_position(
        &self,
        host: &mut dyn ServerHost,
        event: &mut CreateSpawnPositionEvent<'_>,
    ) -> Flow {
        state::debug::bump(&state::debug::SPAWN_HOOK, 1);
        let world = create_world_settings(host);
        let ring = matches!(world, state::World::Ring(_));
        state::set_world(world);
        if !ring {
            // The chunks held while it was undecided stay vanilla.
            state::clear_chunks();
            return Flow::Continue;
        }
        // Vanilla's spawn search could settle outside the band, over the void: spawn on the band's centre
        // line instead. New players still land on a safe surface around it.
        // With a biome belt: the chosen spawn biome's segment, or a land segment for Random.
        let spawn_x = belt::current().and_then(|(belt, _)| {
            let config = state::config().ok()?;
            let options = crate::preset::new_world(None)?;
            let chosen = crate::preset::options_for(&config, options.as_deref());
            let seed = host.level(OVERWORLD).and_then(|level| level.seed(&*host)).unwrap_or(0);
            belt.spawn_x(chosen.spawn_biome.as_deref(), seed)
        });
        *event.position = [spawn_x.unwrap_or(0), 64, 0];
        state::debug::set_spawn(*event.position);
        state::set_spawn_to_surface(true);
        Flow::Cancel
    }

    /// The Overworld opened, before any of its chunks: read its saved settings, if it is a ring, so the
    /// chunks generated around the spawn get their rim pass too.
    fn level_load(&self, host: &mut dyn ServerHost, event: &mut LevelLoadEvent<'_>) {
        if event.dimension == OVERWORLD && !state::world_known() {
            state::set_world(match load_world_settings(host) {
                // No settings yet: a new world may still become a ring when its spawn is chosen.
                state::World::NotARing => state::World::Undecided,
                world => world,
            });
        }
    }

    /// Whatever opened without an Overworld load first, such as a world whose player left it in the
    /// Nether, still gets its settings.
    fn server_started(&self, host: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        match state::world() {
            state::World::Unknown => state::set_world(load_world_settings(host)),
            // Opened, no spawn was chosen (not a new world), and no settings: vanilla.
            state::World::Undecided => {
                state::set_world(state::World::NotARing);
                state::clear_chunks();
            }
            _ => {}
        }
        if state::spawn_to_surface() {
            spawn_on_surface(host);
        }
    }

    /// The structure index is saved with the world, and once more as it closes.
    fn world_saved(&self, host: &mut dyn ServerHost, _: &mut WorldSavedEvent) {
        structures::save(host);
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        structures::save(host);
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        state::clear_world();
        ring::view::clear();
        SHOWN_AGAIN.lock().unwrap_or_else(|e| e.into_inner()).clear();
        atlas::server::clear();
    }

    // --- The Atlas screen (client) ---

    fn living_death_post(&self, host: &mut dyn ServerHost, event: &mut LivingDeathPostEvent<'_>) {
        if matches!(state::world(), state::World::Ring(_))
            && state::config().is_ok_and(|c| c.death_markers)
        {
            atlas::death::died(host, event.entity);
        }
    }

    fn gui_layer_post(&self, host: &dyn ClientHost, event: &mut GuiLayerPostEvent<'_>) {
        if event.layer == atlas::hud::LAYER {
            atlas::hud::draw(host, &mut *event.draw);
        }
    }

    fn client_player_logging_out(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingOutEvent) {
        atlas::client::left();
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut SettingChangedEvent<'_>) {
        settings::changed(host, event.key);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        settings::sync(host);
        atlas::client::CLIENT.tick(host);
    }

    /// While the Atlas is open the world isn't drawn behind it.
    fn render_frame(&self, host: &dyn ClientHost, _: &mut RenderFrameEvent) -> Flow {
        if host.mod_screen() == Some(MOD_ID) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// Customize on the Ringworld world type opens the mod's options screen.
    fn register_preset_editors(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterPresetEditorsEvent<'_>,
    ) {
        event.editors.push(PresetEditor {
            preset: preset::ID.into(),
            screen: create::options::SCREEN.into(),
        });
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let mouse = event.screen.mouse;
        create::screen::render(host, &mut *event.draw, event.screen.id, event.screen.rect, mouse);
        if atlas::client::is_inventory(event.screen.id) {
            atlas::client::draw_inventory_button(host, &mut *event.draw, event.screen.rect, mouse);
        }
        atlas::client::CLIENT.render(host, &mut *event.draw, mouse);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        let at = event.screen.mouse;
        if create::screen::mouse_pressed(host, event.screen.id, event.screen.rect, at, event.button)
            == Flow::Cancel
        {
            return Flow::Cancel;
        }
        if atlas::client::is_inventory(event.screen.id)
            && event.button == 0
            && atlas::client::inventory_button_hit(event.screen.rect, at)
        {
            atlas::client::CLIENT.request_open();
            return Flow::Cancel;
        }
        atlas::client::CLIENT.mouse_pressed(host, at, event.button, event.modifiers)
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        if create::screen::mouse_released(host, event.screen.id) == Flow::Cancel {
            return Flow::Cancel;
        }
        atlas::client::CLIENT.mouse_released(host, event.screen.mouse, event.button)
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        if create::screen::mouse_dragged(host, event.screen.id, event.screen.rect, event.screen.mouse)
            == Flow::Cancel
        {
            return Flow::Cancel;
        }
        atlas::client::CLIENT.mouse_dragged(host, event.screen.mouse, event.button, event.delta)
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        if create::screen::mouse_scrolled(host, event.screen.id, event.screen.rect, event.scroll)
            == Flow::Cancel
        {
            return Flow::Cancel;
        }
        atlas::client::CLIENT.mouse_scrolled(host, event.scroll)
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if create::screen::key_pressed(host, event.screen.id, event.key) == Flow::Cancel {
            return Flow::Cancel;
        }
        atlas::client::CLIENT.key_pressed(host, event.key, event.modifiers)
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        atlas::client::CLIENT.char_typed(host, event.c)
    }

    /// A new Overworld chunk of a ring world: queued, its blocks are only safe to change next tick.
    fn chunk_load(&self, host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        use state::debug::*;
        bump(&CHUNK_EVENTS, 1);
        dimension(event.dimension);
        if event.dimension != OVERWORLD {
            return;
        }
        if event.new {
            bump(&NEW_OVERWORLD_CHUNKS, 1);
        }
        if matches!(state::world(), state::World::Ring(_) | state::World::Undecided) {
            structures::chunk_loaded(event.chunk);
        }
        let wanted = match state::world() {
            // Any chunk of a ring that has no shape yet: new, or saved before its pass ran.
            state::World::Ring(_) => !SHAPED
                .has(host, Holder::Chunk(event.chunk))
                .unwrap_or(false),
            // Before a new world knows it is a ring, its new chunks are held.
            state::World::Undecided => event.new,
            _ => false,
        };
        if wanted {
            bump(&QUEUED, 1);
            let urgent = match state::world() {
                state::World::Ring(r) => !Walls::new(r).is_inner_chunk(event.chunk[1]),
                _ => true,
            };
            state::queue_chunk(event.chunk, urgent);
        }
    }

    /// Give the chunks generated last tick their ring shape: void outside the band, the rims.
    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        atlas::server::tick(host);
        let state::World::Ring(ring) = state::world() else {
            return;
        };
        keep_to_players_laps(host, ring.circumference);
        structures::tick(host, &ring);
        let now = state::tick();
        if now % advancements::CHECK_TICKS == 0 {
            advancements::check(host, ring);
        }
        if now % atlas::found::CHECK_TICKS == 0 {
            atlas::found::check(host, &ring);
        }
        let reclears = state::due_reclears(now);
        let chunks = state::take_chunks(URGENT_CHUNKS_PER_TICK, CHUNKS_PER_TICK);
        if chunks.is_empty() && reclears.is_empty() {
            return;
        }
        let spec = Walls::new(ring);
        for chunk in reclears {
            // Only while it is loaded: a chunk that left was saved as it was and is shaped already.
            let runs = spec.plan_chunk(chunk[0], chunk[1]);
            if let Ok(edit) = block_edit(host, &runs) {
                let _ = host.edit_blocks(OVERWORLD, &edit);
            }
        }
        for chunk in chunks {
            use state::debug::*;
            bump(&PROCESSED, 1);
            // Marking first tells a loaded chunk from one that already left (no holder to mark).
            if let Err(e) = SHAPED.set(host, Holder::Chunk(chunk), true) {
                error(format!(
                    "chunk {chunk:?}: not marked ({e:?}); shaped on its next load"
                ));
                continue;
            }
            let runs = spec.plan_chunk(chunk[0], chunk[1]);
            match block_edit(host, &runs) {
                Ok(edit) => match host.edit_blocks(OVERWORLD, &edit) {
                    Ok(changed) => {
                        bump(&EDITS_OK, 1);
                        bump(&BLOCKS_CHANGED, changed);
                        let cells = spec.spring_cells(chunk[0], chunk[1], SEA_LEVEL);
                        if !cells.is_empty() {
                            match flowing_water_edit(host, &cells).and_then(|edit| {
                                host.edit_blocks(OVERWORLD, &edit)
                                    .map_err(|e| e.to_string())
                            }) {
                                Ok(cleared) => bump(&BLOCKS_CHANGED, cleared),
                                Err(e) => error(format!("chunk {chunk:?}: spring water: {e}")),
                            }
                        }
                        if spec.is_exterior_chunk(chunk[1]) {
                            state::reclear_at(now + RECLEAR_DELAY_TICKS, chunk);
                        }
                    }
                    Err(e) => {
                        let _ = SHAPED.set(host, Holder::Chunk(chunk), false);
                        error(format!("chunk {chunk:?}: edit_blocks: {e}"));
                    }
                },
                Err(e) => {
                    let _ = SHAPED.set(host, Holder::Chunk(chunk), false);
                    error(format!("chunk {chunk:?}: {e}"));
                }
            }
        }
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::new("ringworld info"));
        event.commands.push(Command::new("ringworld biomes"));
        event.commands.push(Command::new("ringworld structures"));
        // It has the game look for starts, as /locate does, so it takes the same level.
        event.commands.push(Command::op(
            "ringworld structures nearest <structure:resource:minecraft:worldgen/structure>",
            2,
        ));
        event.commands.push(Command::op("ringworld debug", 2));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let literals: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        match literals.as_slice() {
            ["ringworld", "info"] => {
                for line in info_lines() {
                    let _ = host.commands().feedback(Text::literal(line));
                }
                Flow::Cancel
            }
            ["ringworld", "structures"] => {
                for line in structures::list_lines(command_position(host, event)) {
                    let _ = host.commands().feedback(Text::literal(line));
                }
                Flow::Cancel
            }
            ["ringworld", "structures", "nearest"] => {
                let line = match (state::world(), event.command.argument("structure")) {
                    (state::World::Ring(ring), Some(CommandArgumentValue::Id(id))) => {
                        let pos = command_position(host, event);
                        structures::nearest_line(host, &ring, &id.to_string(), pos)
                    }
                    _ => "This world is not a ring.".to_owned(),
                };
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
            ["ringworld", "biomes"] => {
                for line in biome_lines() {
                    let _ = host.commands().feedback(Text::literal(line));
                }
                Flow::Cancel
            }
            ["ringworld", "debug"] => {
                for line in debug_lines() {
                    let _ = host.commands().feedback(Text::literal(line));
                }
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    /// A player joined the server: their Atlas gets ready.
    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            atlas::link::login(host, player);
            // The map starts on its way at once, so it is usually there when the Atlas first opens.
            atlas::server::joined(player);
        }
    }

    /// A book used on a cartography table becomes Atlas Records.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let Some(stack) = click.stack else {
            return Flow::Continue;
        };
        if stack.item().id(&*host) != "minecraft:book" {
            return Flow::Continue;
        }
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(name) = player.name(&*host) else {
            return Flow::Continue;
        };
        let [x, y, z] = click.pos;
        let table = host.commands()
            .run_command_with_output(&format!(
                "execute as {name} at @s if block {x} {y} {z} minecraft:cartography_table"
            ))
            .success;
        if !table {
            return Flow::Continue;
        }
        atlas::records::make(host, player, &name);
        Flow::Cancel
    }

    /// Using Atlas Records or an Atlas Link.
    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let item = click.stack.item().id(&*host);
        let records = item == atlas::records::RECORDS_ITEM;
        let link = item == atlas::records::LINK_ITEM;
        if !records && !link {
            return Flow::Continue;
        }
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        if records {
            match atlas::records::custom_long(click.stack, atlas::records::RECORDS_KEY) {
                Some(id) => atlas::records::use_records(host, player, id),
                None => {
                    let _ = player.tell(host, Text::literal("These Atlas Records are blank."));
                }
            }
        } else if let Some(name) = player.name(&*host) {
            let bound = atlas::records::custom_long(click.stack, atlas::records::LINK_KEY);
            atlas::link::use_link(host, player, &name, click.hand, bound);
        }
        Flow::Cancel
    }
}

/// Lift a new ring world's spawn from the centre line's placeholder height onto the ground there, so
/// nobody spawns inside a hill or under the sea floor.
fn spawn_on_surface(host: &mut dyn ServerHost) {
    let x = state::debug::spawn().map_or(0, |p| p[0]);
    let heights = host.surface_heights(OVERWORLD, &[(x, 0)], Heightmap::MotionBlocking);
    match heights.ok().and_then(|h| h.first().copied().flatten()) {
        Some(y) => {
            if host
                .commands()
                .run_command(&format!("setworldspawn {x} {y} 0"))
            {
                state::debug::set_spawn([x, y, 0]);
                state::set_spawn_to_surface(false);
            } else {
                state::debug::error("setworldspawn refused".to_owned());
            }
        }
        // Not loaded yet: try again when the next server start or tick has it.
        None => state::debug::error(format!("spawn column ({x}, 0) not loaded")),
    }
}

/// Where a command counts distances from: where it runs, or the ring's X 0 from another dimension.
fn command_position(host: &dyn ServerHost, event: &RunModCommandEvent<'_>) -> [f64; 3] {
    if host.level(OVERWORLD).map(|level| level.dimension()) == Some(event.command.dimension) {
        event.command.position
    } else {
        [0.0, 64.0, 0.0]
    }
}

/// `/ringworld biomes`: the belt round the ring and whether each guaranteed biome is really there.
fn biome_lines() -> Vec<String> {
    let Some((belt, table)) = belt::current() else {
        return vec![format!("No biome belt in this world ({}).", state::debug::belt())];
    };
    let audit = belt.audit(&table);
    let missing: Vec<&str> = audit.iter().filter(|(_, ok)| !ok).map(|(b, _)| b.as_str()).collect();
    let mut lines = vec![format!(
        "Biome belt: {} segments round {} blocks; {} of {} guaranteed biomes check out.",
        belt.segments.len(),
        belt.circumference,
        audit.len() - missing.len(),
        audit.len()
    )];
    for s in &belt.segments {
        let cave = s.cave.as_deref().map(|c| format!(" (over {})", create::options::pretty(c))).unwrap_or_default();
        let x = s.centre().rem_euclid(belt.circumference);
        lines.push(format!("  x {x:>6}: {}{cave}", create::options::pretty(&s.biome)));
    }
    if !missing.is_empty() {
        lines.push(format!("Not where planned: {}", missing.join(", ")));
    }
    lines
}

fn create_world_settings(host: &mut dyn ServerHost) -> state::World {
    let config = match state::config() {
        Ok(config) => config,
        Err(error) => return state::World::Failed(format!("config/ringworld.properties: {error}")),
    };
    let Some(options) = crate::preset::new_world(None) else {
        return state::World::NotARing;
    };
    let made = (|| -> Result<Ring, RingError> {
        let chosen = crate::preset::options_for(&config, options.as_deref());
        let seed = world_seed(host).ok_or_else(|| RingError::new("the Overworld has no seed yet"))?;
        let ring = Ring::new(chosen.circumference, chosen.width, chosen.wall_height, seed)?;
        // The options it was made with (sizes, spawn biome…), fixed from now on.
        let path = ConfigPath::new(crate::preset::OPTIONS_FILE).map_err(|e| RingError::new(format!("{e:?}")))?;
        host.world_data_files()
            .write(&path, chosen.encode().as_bytes())
            .map_err(|e| RingError::new(format!("could not save the ring's options: {e:?}")))?;
        if let Some(plan) = planner::current() {
            let path = ConfigPath::new(planner::PLAN_FILE).map_err(|e| RingError::new(format!("{e:?}")))?;
            host.world_data_files()
                .write(&path, plan.encode().as_bytes())
                .map_err(|e| RingError::new(format!("could not save the ring's structures: {e:?}")))?;
        }
        Ok(ring)
    })();
    match made {
        Ok(ring) => state::World::Ring(ring),
        Err(error) => state::World::Failed(error.to_string()),
    }
}

/// What a player who teleported to another lap is not shown for one tick, so their client gets it again
/// in the lap they are in now.
static SHOWN_AGAIN: std::sync::Mutex<Vec<(mod_api::EntityRef, mod_api::PlayerRef)>> =
    std::sync::Mutex::new(Vec::new());

/// Farther than the game shows any entity: players, 32 chunks.
const SHOWN_WITHIN: f64 = 600.0;

/// Tells each player's connection where they stand on the ring, and moves every mob, item and vehicle
/// over half a lap from all of them to the nearest player's lap (`ring::view`), with what it is tied
/// to: the level is stored once, so there it is in the same chunk as before.
fn keep_to_players_laps(host: &mut dyn ServerHost, circumference: i32) {
    let Some(level) = host.level(OVERWORLD) else {
        return;
    };
    // Shown again: the tick since has taken them off the player's client.
    for (entity, viewer) in std::mem::take(&mut *SHOWN_AGAIN.lock().unwrap_or_else(|e| e.into_inner())) {
        let _ = entity.set_visible_to(host, viewer, true);
    }
    let mut players = Vec::new();
    let mut jumped = Vec::new();
    for player in level.online_players(host).unwrap_or_default() {
        let entity = player.entity();
        if let (Some([x, ..]), Some(uuid)) = (entity.position(host), entity.uuid(host)) {
            if ring::view::moved(uuid, x.floor() as i32, circumference) {
                jumped.push((player, uuid, x));
            }
            players.push(x);
        }
    }
    if players.is_empty() {
        return;
    }
    let entities = level.all_entities(host).unwrap_or_default();
    for (viewer, uuid, at) in jumped {
        for &entity in &entities {
            let near = entity
                .position(host)
                .is_some_and(|[x, ..]| ring::view::apart(x, at, circumference) < SHOWN_WITHIN);
            // Only what no other mod hides from them.
            if near
                && entity.uuid(host) != Some(uuid)
                // What they ride goes with them.
                && viewer.entity().root_vehicle(host) != Some(entity)
                && entity.set_visible_to(host, viewer, false) == Ok(true)
            {
                SHOWN_AGAIN.lock().unwrap_or_else(|e| e.into_inner()).push((entity, viewer));
            }
        }
    }
    for entity in entities {
        let Some([x, ..]) = entity.position(host) else {
            continue;
        };
        let shift = ring::view::lap_of_players(x, &players, circumference);
        // Refused for players and for riders, who go with what they ride.
        if shift != 0 {
            entity.move_by(host, [shift, 0, 0]);
        }
    }
}

/// The world's seed, which each of its levels has: the Overworld isn't open while everyone is elsewhere.
fn world_seed(host: &dyn ServerHost) -> Option<i64> {
    [OVERWORLD, "minecraft:the_nether", "minecraft:the_end"]
        .into_iter()
        .find_map(|dimension| host.level(dimension)?.seed(host))
}

/// An existing world's ring, from its saved files; none means the world is not a ring. `Unknown` when no
/// level is open yet to tell the seed: the Overworld asks again as it loads.
fn load_world_settings(host: &mut dyn ServerHost) -> state::World {
    let name = crate::preset::OPTIONS_FILE;
    let path = match ConfigPath::new(name) {
        Ok(path) => path,
        Err(error) => return state::World::Failed(format!("{error:?}")),
    };
    let options = match host.world_data_files().read(&path) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => return state::World::Failed(format!("{name}: not UTF-8")),
        },
        Err(mod_api::ConfigFileError::NotFound) => return state::World::NotARing,
        Err(error) => return state::World::Failed(format!("could not read {name}: {error:?}")),
    };
    let Some(seed) = world_seed(host) else { return state::World::Unknown };
    match crate::preset::saved_ring(&options, seed) {
        Ok(ring) => state::World::Ring(ring),
        Err(error) => state::World::Failed(format!("saved ring: {error}")),
    }
}

/// What `/ringworld info` says.
fn info_lines() -> Vec<String> {
    match state::world() {
        state::World::Unknown => vec!["Ringworld: no world is open".to_owned()],
        state::World::Undecided => {
            vec!["Ringworld: this world's ring status is not decided yet".to_owned()]
        }
        state::World::NotARing => vec![
            "Ringworld: this world is not a ring.".to_owned(),
            "New worlds become rings when made with the Ringworld world type."
                .to_owned(),
        ],
        state::World::Failed(error) => vec![format!(
            "Ringworld: this world's ring could not be set up: {error}"
        )],
        state::World::Ring(r) => vec![
            format!(
                "Ringworld: {} × {} blocks ({} chunks round), radius {:.1}",
                r.circumference,
                r.width,
                r.chunks_around(),
                r.radius()
            ),
            format!(
                "Band Z {}..{}, walls {} thick, wall top Y {}",
                r.min_z(),
                r.max_z(),
                ring::layout::THICKNESS,
                r.wall_top() - 1
            ),
            format!("A walking lap takes {:.1} min", r.lap_minutes()),
        ],
    }
}

/// Air over the flowing water (levels 1 to 15; never a source, so lakes stay) in `cells`.
fn flowing_water_edit(
    host: &mut dyn ServerHost,
    cells: &[(i32, i32, i32, u32)],
) -> Result<BlockEdit, String> {
    let water = host
        .block_key("minecraft:water")
        .ok_or("unknown block minecraft:water")?;
    let air = host
        .block_key(ring::wall::AIR)
        .ok_or("unknown block minecraft:air")?;
    let mut edit = BlockEdit::default();
    edit.palette
        .push(BlockState::of(&host.block_states(), air, &[]).map_err(|e| format!("air: {e:?}"))?);
    for level in 1..=15 {
        edit.filters.push(
            StatePredicate::block(
                &host.block_states(),
                water,
                &[StateConstraint::new("level", level.to_string())],
            )
            .map_err(|e| format!("water level {level}: {e:?}"))?,
        );
    }
    for &(x, z, y, height) in cells {
        for filter in 0..15 {
            edit.runs.push(BlockRun {
                x,
                z,
                y,
                height,
                surface: None,
                block: 0,
                only: Some(filter),
            });
        }
    }
    Ok(edit)
}

/// A plan's runs as one bulk edit, each block resolved once.
fn block_edit(host: &mut dyn ServerHost, runs: &[ring::wall::Run]) -> Result<BlockEdit, String> {
    let mut edit = BlockEdit::default();
    let mut names: Vec<&'static str> = Vec::new();
    let key_of = |host: &dyn ServerHost, name: &str| {
        host.block_key(name)
            .ok_or_else(|| format!("unknown block {name}"))
    };
    for run in runs {
        let index = match names.iter().position(|n| *n == run.block) {
            Some(i) => i,
            None => {
                let key = key_of(&*host, run.block)?;
                edit.palette.push(
                    BlockState::of(&host.block_states(), key, &[])
                        .map_err(|e| format!("{}: {e:?}", run.block))?,
                );
                names.push(run.block);
                names.len() - 1
            }
        };
        edit.runs.push(BlockRun {
            x: run.x,
            z: run.z,
            y: run.y,
            height: run.height,
            surface: None,
            block: index as u32,
            only: None,
        });
    }
    Ok(edit)
}

/// What `/ringworld debug` says: where the ring pass got to.
fn debug_lines() -> Vec<String> {
    use state::debug::*;
    let world = match state::world() {
        state::World::Unknown => "unknown".to_owned(),
        state::World::Undecided => "undecided".to_owned(),
        state::World::NotARing => "not a ring".to_owned(),
        state::World::Ring(_) => "ring".to_owned(),
        state::World::Failed(e) => format!("failed: {e}"),
    };
    vec![
        format!("Horizon-Ringworld {VERSION}"),
        format!(
            "world: {world}; spawn hook fired {} time(s), spawn set to {:?}",
            get(&SPAWN_HOOK),
            spawn()
        ),
        format!(
            "chunk loads: {} ({} new in the Overworld), queued {}, processed {}",
            get(&CHUNK_EVENTS),
            get(&NEW_OVERWORLD_CHUNKS),
            get(&QUEUED),
            get(&PROCESSED)
        ),
        format!(
            "edits: {} ok, {} blocks changed, {} failed",
            get(&EDITS_OK),
            get(&BLOCKS_CHANGED),
            get(&EDIT_ERRORS)
        ),
        format!("generator: {}", generator()),
        format!("last error: {}", last_error()),
        format!("dimensions seen: {}", dimensions().join(", ")),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_version_matches_both_manifests() {
        assert_eq!(super::VERSION, env!("CARGO_PKG_VERSION"));
        let manifest = include_str!("../horizon-mod.toml");
        assert!(manifest.contains(&format!("version = \"{}\"", super::VERSION)));
    }
}

fn ring_player_view(uuid: u128) -> Option<std::sync::Arc<dyn horizon_protocol::connection::ClientboundRewriter>> {
    use horizon_protocol::ids::play::clientbound::*;
    use horizon_protocol::packets::play::Clientbound;
    use horizon_protocol::places::{Place, places_mut};
    // Which level the client is in and where the server puts its player: on the client's own lap.
    const FOLLOWED: [i32; 3] = [LOGIN, RESPAWN, PLAYER_POSITION];
    // The packets that name a place in the player's level. Not here: the world border, and the death
    // position, which may be another level's.
    const MOVED: &[i32] = &[
        ADD_ENTITY,
        ADD_TRANSIENT_BLOCK,
        BLOCK_DESTRUCTION,
        BLOCK_ENTITY_DATA,
        BLOCK_EVENT,
        BLOCK_UPDATE,
        CHUNKS_BIOMES,
        DAMAGE_EVENT,
        ENTITY_POSITION_SYNC,
        EXPLODE,
        FORGET_LEVEL_CHUNK,
        LEVEL_CHUNK_WITH_LIGHT,
        LEVEL_EVENT,
        LEVEL_PARTICLES,
        LIGHT_UPDATE,
        MOVE_MINECART_ALONG_TRACK,
        MOVE_VEHICLE,
        OPEN_SIGN_EDITOR,
        PLAYER_LOOK_AT,
        SECTION_BLOCKS_UPDATE,
        SET_CHUNK_CACHE_CENTER,
        SET_DEFAULT_SPAWN_POSITION,
        SOUND,
        TELEPORT_ENTITY,
        WAYPOINT,
    ];
    struct View(std::sync::Arc<mod_ringworld::ring::view::Viewer>);
    impl horizon_protocol::connection::ClientboundRewriter for View {
        // Every connection has a view (a world may become a ring after it opened), so off the ring
        // nothing but the followed packets is decoded.
        fn wants(&self, id: i32) -> bool {
            FOLLOWED.contains(&id)
                || (MOVED.contains(&id) && self.lap().is_some())
        }
        fn rewrite(&self, packet: &mut Clientbound) -> bool {
            match packet {
                Clientbound::Login(p) => self.0.enter(p.spawn.dimension == "minecraft:overworld"),
                Clientbound::Respawn(p) => self.0.enter(p.spawn.dimension == "minecraft:overworld"),
                // Moved to another lap in a vehicle: to the client nothing moved.
                Clientbound::TeleportEntity(p) if p.relatives == 0 && self.0.hushed(Some(p.id), p.position[0]) => {
                    return false;
                }
                Clientbound::PlayerPosition(p) => {
                    if p.relatives & 1 == 0 {
                        if self.0.hushed(None, p.position[0]) {
                            return false;
                        }
                        p.position[0] = self.0.arrive(p.position[0], mod_ringworld::generator::ring_circumference());
                    }
                }
                _ => {
                    if let Some(lap) = self.lap() {
                        places_mut(packet, |place| match place {
                            Place::Block(p) => lap.block(&mut p[0]),
                            Place::Exact(p) => lap.exact(&mut p[0]),
                            Place::Chunk { x, .. } => lap.chunk(x),
                            Place::Section(p) => lap.chunk(&mut p[0]),
                            Place::Ground { x, .. } => lap.exact(x),
                            Place::Eighths { x, .. } => lap.eighths(x),
                            // One move for a whole path, so its steps stay together.
                            Place::Path(steps) => {
                                if let Some(first) = steps.first() {
                                    let shift = lap.shift(first[0].floor() as i64) as f64;
                                    for step in steps {
                                        step[0] += shift;
                                    }
                                }
                            }
                        });
                    }
                }
            }
            true
        }
    }
    impl View {
        fn lap(&self) -> Option<mod_ringworld::ring::view::Lap> {
            self.0.lap(mod_ringworld::generator::ring_circumference()?)
        }
    }
    Some(std::sync::Arc::new(View(mod_ringworld::ring::view::connect(uuid))))
}

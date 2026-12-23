fn ring_compass_level(value: LevelState) -> LevelState {
    let mut value = value;
    if value.dimension == "minecraft:overworld"
        && !value.alias.is_some()
        && let Some(circumference) = mod_ringworld::generator::client_circumference()
    {
        value.alias = horizon_core::chunk_alias::LevelAlias::new(Some(std::sync::Arc::new(
            horizon_core::chunk_alias::RepeatX(circumference / 16),
        )));
    }
    value
}

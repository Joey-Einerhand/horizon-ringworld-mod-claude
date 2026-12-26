fn laps_passed(game: &mut Game<'_>, conn: u32) -> ::core::ops::ControlFlow<()> {
    if crate::game::native_entity_moves::rw_laps::passed(game, conn) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}

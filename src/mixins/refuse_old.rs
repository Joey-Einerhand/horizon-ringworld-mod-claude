// A ring in the format from before 2026-12-03 is refused before the game writes anything to it.
fn refuse_old(world: &std::path::Path) -> ::core::ops::ControlFlow<Result<()>> {
    match mod_ringworld::preset::refusal(world) {
        Some(why) => ::core::ops::ControlFlow::Break(Err(why.into())),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}

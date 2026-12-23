// The title screen says why a ring in the format from before 2026-12-03 doesn't open, and stays up: an
// error from the opening itself would close the game.
fn refuse_old_title(game: &mut Game<'_>, folder: &str) -> ::core::ops::ControlFlow<Result<()>> {
    let why = std::env::current_dir()
        .ok()
        .and_then(|dir| mod_ringworld::preset::refusal(&dir.join("saves").join(folder)));
    match (why, game.title.as_mut()) {
        (Some(why), Some(title)) => {
            title.failed(why);
            ::core::ops::ControlFlow::Break(Ok(()))
        }
        _ => ::core::ops::ControlFlow::Continue(()),
    }
}

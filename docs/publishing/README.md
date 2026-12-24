# Listing the mods

Players find mods in the launcher through [horizon-mods](https://github.com/horizon-rust/horizon-mods). Each mod needs an entry
there, an icon, and its `.hmod` on a GitHub release, which is done. One pull request can carry all three (a run takes 3 files).

1. Fork `horizon-rust/horizon-mods` and make a branch.
2. Copy `ringworld.toml.txt`, `ringworld_telescope.toml.txt` and `ringworld_teleports.toml.txt` from this folder to `mods/`, without
   the `.txt` (it is there because a mod's folder may hold no other `.toml` files).
3. Put the icons in `icons/` as `ringworld.png`, `ringworld_telescope.png` and `ringworld_teleports.png`: square, 64 to 1024 pixels,
   at most 256 KiB.
4. Copy the pictures from each mod's `docs/pictures/` to `screenshots/<mod id>/`, under the same names.
5. Open the pull request. Its description needs:
   - the links to the three files:
     `https://github.com/Joey-Einerhand/horizon-ringworld-mod-claude/releases/download/v0.1.0/ringworld-0.1.0.hmod`
     `https://github.com/Joey-Einerhand/horizon-ringworld-addon-telescope/releases/download/v0.1.0/ringworld_telescope-0.1.0.hmod`
     `https://github.com/Joey-Einerhand/horizon-ringworld-addon-teleporters/releases/download/v0.1.0/ringworld_teleports-0.1.0.hmod`
   - the build proof: `build-proof.txt` on each of those releases;
   - the form's ticks. `cargo horizon-mod check` passed on all three, with the registry's own version of it.

A file never changes once it is listed: a fix is a new version, with its own release and a new `[[versions]]` record on top.

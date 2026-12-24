# Development process (Horizon-Ringworld)

How this mod is built, tested and taken upstream. Keep it current: it is the hand-over note when a work
session's context is lost. Checked against the disk on 2026-12-24.

## Machines and paths

| What | Where |
|---|---|
| This mod | `D:\Code\GitAndGithub\Horizon-Ringworld` (git, AGPL-3.0); remote `origin` = Joey-Einerhand/horizon-ringworld-mod-claude (public; the history from before 2026-12-24 is in the private `horizon-ringworld-mod-claude-private-backup`), branch `main` |
| Engine checkout | `E:\horizon`, branch `ringworld/nightly-2026-12-23` = the pinned nightly's commit, `4d72ee1`. Its built tools are in `target\fast\` (`horizon-ctl.exe`), its game data in `.local\horizon-client\26.4.1` |
| Reference checkout, port ledger | `D:\Code\GitAndGithub\horizon` (origin = horizon-rust/horizon, fork = Joey-Einerhand/horizon over HTTPS); its `.local` is Minecraft 26.3's |
| Build folder | `E:\horizon-builds`: `prebuilt-*` (SDKs made here for commits without a nightly; not used now), `prebuilt-root` (their target dir), `mc-26.4.1` (Minecraft's files), `mod-src` (what `tools/build.sh` exports), `mod-test` (the unit tests' target dir), `mod-test-src` (what they test), `mainshots` (screenshots), `server` (test servers), `pr-logs`, `pr-media` |
| Older prebuilt games | `E:\horizon-builds\prebuilt-87c2178` (the `ringworld-dev` instance's) and `prebuilt-a1b8c3e` |
| Horizon in WSL (PR checks) | distro `horizon-build` (Ubuntu 22.04) at `E:\WSL\horizon-build`, disk capped at 250 GB; `~/horizon`, Python 3.12 at `~/bin/python3` (uv), Rust in `~/.cargo` |
| Launcher | `%LOCALAPPDATA%\Programs\Horizon Launcher\horizon-launcher.exe` (not on PATH), 0.2.111 or newer |
| Launcher's versions | `%APPDATA%\horizon-launcher\versions`: `nightly-2026-12-23-4d72ee1` is the pinned engine; every build adds a `native-4d72ee1-<hash>` (~0.7 GB) |
| Instances | `ringworld-main`: tests. `ringworld-dev`: the user's own worlds on Minecraft 26.3 (`native-87c2178-…`); **never** build into it, start it or open its worlds, a 26.3 world opened in 26.4.1 is probably upgraded for good |

D: is a slow SMR hard drive; E: is NVMe. `E:\horizon-builds`, `E:\horizon`, `~\.cargo`, `~\.rustup` and
`C:\msys64\mingw64\bin` are in Malwarebytes' allow list; process launches elsewhere take 170–205 ms.

## The mod

- Native mod (`[native]` in `horizon-mod.toml`), pinned to an exact Horizon commit. The version players can use must be a
  nightly or release: since 2026-12-24 it is the nightly of 2026-12-23 (`4d72ee1`).
- **Unit tests:** `bash tools/test.sh [mod folder] [test]` (~15 s, 6 jobs; `JOBS=` changes it). It tests a copy in
  `E:\horizon-builds\mod-test-src`, with `horizon-mod-api` pointed at `E:/horizon`. With the game's own biome table it also runs the `the_games_…` tests. Pure modules
  (geometry, settings, planner, noise mapping) must stay testable without the game.
- **Build:** commit, then `bash tools/build.sh` (~70 s): it builds the committed HEAD into `ringworld-main` and prints the
  version's name. The detail is in `%APPDATA%\horizon-launcher\native\build.log`. Several mods go together: `bash tools/build.sh "$PWD" <companion folder>…`,
  each from its own committed HEAD. `tools/dev-build.ps1` is the older script for `ringworld-dev`; don't use it for this pin.
- **Play for a test:** `bash tools/play.sh native-4d72ee1-<hash> [--world NAME]`, always **by name** (without `--version` the
  launcher started the base without the mod), then drive it with `E:\horizon\target\fast\horizon-ctl.exe` (`status`,
  `state`, `command`, `click-at`, `screenshot`…; `--help` lists all). One game at a time.
- `horizon-ctl open` makes normal worlds; rings are made through Create New World. Clicks are in GUI pixels: a third of
  a screenshot's. `lodDistance:512` in the instance's `horizon-graphics.txt` turns the far ring on (a new instance starts at 0).

### Companion mods

`ringworld-teleports` and `ringworld-telescope` are repositories of their own beside this one, on GitHub (public, AGPL-3.0, branch `master`) as `horizon-ringworld-addon-teleporters` and `horizon-ringworld-addon-telescope`. They name
`ringworld` under `[dependencies]` in `horizon-mod.toml` only; the build then gives them this mod as the crate `ringworld`,
and they use `ringworld::api` (`src/api.rs`) and nothing else of it. A mod id can't have a dash (`ringworld_teleports`).

### Mixins

- A `[[native.mixin]]` reaches any non-generic function of the game crate `horizon_client`
  (`crates/horizon-client/src/game/`) that is in `functions.json` (any `prebuilt-*`, or the nightly's `sdk-<commit>` release). The library modules (`vanillagen`,
  `lod`, `save`, …) are `horizon_client_lib` and mostly not there; lower crates need
  `#[horizon_mod_api_macros::replaceable]` upstream. A function that takes `self` by value can't be targeted.
- A RETURN mixin can't sit on a body with `?` or closures; OVERWRITE the body instead when it is small.
- A cancellable HEAD helper returns `::core::ops::ControlFlow<R>`, `R` spelled exactly as the target spells its return type.
- Helpers may not carry doc comments or attributes (`E_INVALID_HELPER`): use `//` comments.
- Every OVERWRITE pins `fingerprint = "<sha256 of the target function's span>"`. Put 64 zeros, build, and copy the `got …`
  value from the E_FINGERPRINT error (one row per build).
- A mixin copy of a lower-crate replaceable function takes its file's imports: the target's module must import only
  public items.
- Find the Rust port of a vanilla method with `python tools/port_ledger.py where Class.method` in the Horizon checkout.

### How a world becomes a ring

- **World type:** data-pack preset `data/ringworld/worldgen/world_preset/ringworld.json`, listed first through
  the `minecraft:normal` world-preset tag. Horizon writes the chosen preset into
  `<world>/data/minecraft/world_gen_settings.dat` (`horizon:world_preset`); `src/preset.rs` reads it, or a
  dedicated server's `level-type` in `server.properties`. The `ring-default-preset` mixin selects Ringworld once per visit
  to Create New World and hands the biome registry and the game's data folder to `create::catalog`.
- **Options screen:** `register_preset_editors` → Horizon's `world_preset_editor` (Done/Cancel in the bottom
  33 px); `src/create/screen.rs` draws the tabs. Options travel as properties text under `ringworld:options` in the
  Overworld stem and are saved at creation to `<world>/horizon-mod-data/ringworld/options.properties`.
- A world with only the older `settings.properties` (before 2026-12-03) is refused (`src/mixins/refuse_old*.rs`).

### A dedicated server for tests

`E:\horizon-builds\server\ring` is one (8192 × 192, seed 4242), bound to 127.0.0.1:25599 in offline mode, with
`horizon-lod-distance = 512`. Run it with the build's own `horizon-server.exe --dir E:\horizon-builds\server\ring run`
(`cmd "…"`, `status`, `stop`), and join with `SKIP=<server pid> bash tools/play.sh <version> --server 127.0.0.1:25599`. The
engine it runs is the built game itself, with `--dedicated`. The launcher's `native-build … --server-output DIR` needs a
dedicated-server SDK, which nightlies publish and our local prebuilt doesn't have.

## Moving the pin

To a **nightly** (took minutes for `4d72ee1`):

1. `horizon-launcher install nightly-…`, then `horizon-launcher prepare --minecraft E:\horizon-builds\mc-<version> --version nightly-…`.
2. `[native] horizon` in all three mods' `horizon-mod.toml`, `ENGINE` in `tools/build.sh`, and `E:\horizon` on that commit (the unit
   tests use its API). `mixins` only when `REV` in `crates/horizon-mod-package/src/mixins_tool.rs` changed.
3. `tools/test.sh` for each mod, commit, `tools/build.sh`. The launcher fetches the nightly's SDK (~300 MB). An E_FINGERPRINT error
   means an overwritten function changed: read it again before pinning the new value.
4. A new Minecraft version too? Go through [MINECRAFT-UPDATES.md](MINECRAFT-UPDATES.md).

To a **commit of main** without a nightly (how `0775370` was made; needs s&box closed, ~1.5 h):

1. In `E:\horizon`: a branch at that commit, clean. `E:\horizon-builds\build-dev3.sh` builds the game, tools, `horizon-ctl`,
   wasm-std, exporters (JDK 25 on PATH) and the prebuilt SDK: about 55 min, then 35 min. Change its commit names first.
2. The prebuilt game must be built with the **windows-gnu** toolchain at `tools/ci/rust-version` (1.99.1) and MinGW gcc from
   MSYS2 (`C:\msys64\mingw64\bin` first on PATH), into a new, empty folder in `E:\horizon-builds`, with a patched copy of
   `tools/prebuilt_game.py`: `ROOT` pinned to `E:/horizon`, `-Zthreads=8`, no `-D warnings`, and the build-script output read
   from `run/stdout` when `output` is missing. `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16` makes it much faster. It builds
   `git archive HEAD`, not the working tree. Moving the target folder makes cargo reuse build scripts with the old path in
   them: delete the workspace crates' folders under `release/build` after any move.
3. Minecraft's files, if the version changed: `horizon-prepare --prepare --root E:/horizon --version-json … --client-jar …
   --server-jar … --libraries-dir … --assets-dir …` (from `mc-26.4.1`), then `compile-exporters`, then copy the printed folder
   into `exporters/`.
4. `horizon-launcher developer-install E:\horizon --program E:\horizon\target\fast\horizon-client.exe --trust-unsigned`. From
   PowerShell it returns at once and goes on in the background: wait for `horizon-launcher.exe` to end. Then
   `horizon-launcher prepare --minecraft E:\horizon-builds\mc-26.4.1 --version developer-<hash>`.
5. For a commit GitHub doesn't have, fill the launcher's source cache: `git -c core.autocrlf=false -c core.eol=lf archive
   --format=tar <sha>` unpacked into `%APPDATA%\horizon-launcher\native\source\<sha>`, plus a `.horizon-revision` file holding
   the sha.
6. New `ENGINE` and `SDK` defaults in `tools/build.sh`.

## Upstream changes (horizon-rust/horizon)

Horizon's upstream is GitHub again for our work (`github.com/horizon-rust/horizon`; moved back 2026-12-10).
GitLab (`gitlab.com/horizon-rust/horizon`, project 89912221) mirrors the same `main` and is where `origin`
points in `E:\horizon`; fetching from either is fine. Our branches push to the GitHub fork, remote `fork` =
`github.com/Joey-Einerhand/horizon`, and PRs are opened with `gh pr create -R horizon-rust/horizon --head
Joey-Einerhand:<branch>`. GitHub and GitLab numbers overlap: a `#N`/`!N` copied from GitLab must be remapped
or written as a full GitLab URL. The GitLab fork (remote `gl`, project 89992218) and `glab` stay for the old
MRs' history.

Status and texts: `docs/upstream/SUBMIT.md`. Rules from Horizon's CONTRIBUTING/AGENTS:

1. Open an issue (or use one), comment `🤖 Agent: /claim`. A proposal (`proposal(...)`) is not claimed.
2. One change per branch off `origin/main`, under ~3000 lines. Titles `kind(area): what changes`
   (`extra(mods,…)` for mod API additions).
3. Run `python tools/pr_ready.py --base origin/main` and paste its block in the PR's Self-check. A Windows run
   (`tools/pr-ready.sh <worktree suffix …>` in Git Bash, one `E:\horizon-<suffix>` worktree at a time, logs in
   `E:\horizon-builds\pr-logs\<suffix>.txt`; the worktrees of the merged PRs are gone, make a new one per branch) gets through rustfmt, clippy and the Python checks, but its workspace
   and doc tests can't link (rule 8). The full block needs Linux: `MSYS_NO_PATHCONV=1 wsl.exe -d horizon-build -e bash
   /mnt/d/Code/GitAndGithub/Horizon-Ringworld/tools/pr-ready-wsl.sh <branch names>` runs the branches one after
   another in `~/horizon` (one shared target dir, `CARGO_BUILD_JOBS=3`, `CARGO_INCREMENTAL=0`; the incremental
   cache was 27 GB of a 56 GB target). The distro's disk is on E: (NVMe) and capped at 250 GB;
   on D: (the old `Ubuntu`) the slow disk left WSL too busy to answer. At 6 jobs the
   workspace test links (~3 GB each) filled WSL's 22 GB and the VM stopped answering; at 3 jobs it held 4–7 GB.
   Never export `RUSTFLAGS`: it replaces Horizon's `-Zthreads=8` config and leaks into Python tests that run
   cargo outside the repo (where `-Z` is refused), failing them.
   Failures that also occur on `main` are pre-existing: say so in the PR with the evidence. Compare on `main`
   in a checkout that has the prepared data (`.local/horizon-client/<version>`, copied into `~/horizon`): the skin
   GPU and plant-survive tests fail with it and pass without. Before pushing an engine branch, also check:
   - `python tools/ci/format_scan.py`, not only `cargo fmt`. It formats the derived gameplay modules, which
     `cargo fmt` doesn't reach.
   - No CRLF: Windows Python's text-mode writes turn LF files into CRLF. Write bytes, or check
     `git diff --stat` for whole-file rewrites.
   - `launcher/Cargo.lock` follows any new dependency of a crate the launcher uses (`horizon-world`):
     `cd launcher && cargo metadata --locked`.
   - Each new `#[ignore = "daily"]` test needs a row in `tools/ci/ignored-tests/daily-*.txt`.
   - Never `git checkout -B` a branch that another worktree has checked out. Its index goes stale.
4. Push to the fork (`git push gl <branch>`), open a draft MR (`Fixes #N`, template filled, "Allow commits from members"), mark it ready
   once the block is in. Never rebase or force-push after a maintainer pushes; `git merge origin/main` instead.
5. Agent posts start with `🤖 Agent:`; PR bodies end with `🤖 Agent: <model> via <tool>: <what>`. No
   `Co-Authored-By` for the agent in commits.
6. Don't mention the mod in other people's threads unless it matters there.
7. CI on a fork's MR runs once a maintainer has read the change.
8. Checking several engine worktrees on Windows: give each its own `CARGO_TARGET_DIR`. A shared one let cargo
   reuse another worktree's `horizon-core` and report errors that weren't there (2026-12-07).
   A full pr_ready leaves 20–50 GB in its target dir: delete a branch's target dir once its run is done. On
   2026-12-07 four of them filled E: to 0 bytes.
   On Windows the workspace and doc tests don't link (MSVC refuses the unresolved `__horizon_mod_hooks`
   that Linux linkers accept), so a Windows pr_ready fails those steps on every branch.

## Safety notes

- Never `git worktree remove --force` a worktree that holds a junction: it deletes the junction's target.
  Copy data into worktrees instead of linking (it happened once to `horizon\.local`).
- `play-offline.bat` / `.ps1` in the Horizon checkout are the user's untracked files: never commit them.
- Engine pushes go to the GitHub fork, authenticated through `gh`:
  `git -c credential.helper= -c "credential.helper=!'/c/Program Files/GitHub CLI/gh.exe' auth git-credential" push fork <branch>`,
  with `GIT_TERMINAL_PROMPT=0` so a failure doesn't hang on a prompt.
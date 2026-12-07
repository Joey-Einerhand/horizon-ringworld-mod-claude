# Development process (Horizon-Ringworld)

How this mod is built, tested and taken upstream. Keep it current: it is the hand-over note when a work
session's context is lost.

## Machines and paths

| What | Where |
|---|---|
| This mod | `D:\Code\GitAndGithub\Horizon-Ringworld` (git, AGPL-3.0); remote `origin` = Joey-Einerhand/horizon-ringworld-mod-claude (private), branch `main` |
| Horizon checkout (reference, upstream drafts) | `D:\Code\GitAndGithub\horizon` (origin = horizon-rust/horizon, fork = Joey-Einerhand/horizon over HTTPS) |
| Horizon in WSL (MR checks) | Ubuntu 22.04, `~/horizon` (recloned 2026-12-07 from GitLab, blob:none; remotes origin + gl), Python 3.12 at `~/bin/python3` (uv), Rust in `~/.cargo` |
| Launcher | `$env:LOCALAPPDATA\Programs\Horizon Launcher\horizon-launcher.exe` (not on PATH) |
| Dev instance | `Ringworld Dev`, kept on `nightly-2026-11-20-0a875da` |
| Vanilla data | `D:\...\horizon\.local` (regenerate: `horizon-prepare --prepare --server-jar .local/server-26.3.jar`, `horizon-prepare sounds`, `python tools/port_ledger.py build`; Java 25 at `C:\Program Files\Eclipse Adoptium\jdk-25.0.5.10002-hotspot`) |

D: is a slow SMR hard drive; E: is NVMe. Process launches on Windows are slow under Malwarebytes, so long
checks run in WSL (about 9 ms per launch there, against 170–205 ms on Windows).

## The mod

- Native mod (`[native]` in `horizon-mod.toml`), pinned to Horizon build `0a875da91dbb…` with its signed SDK in
  `.horizon/sdk/` (fetched by any `cargo horizon-mod` command; never committed).
- Day to day: `cargo check` / `cargo test` in this repo. Pure modules (geometry, settings, rim styles, noise
  mapping) must stay testable without the game.
- In game: build with the launcher into the dev instance, never the main `Horizon` instance:

  ```powershell
  $p = Start-Process "$env:LOCALAPPDATA\Programs\Horizon Launcher\horizon-launcher.exe" -ArgumentList @('native-build','D:\Code\GitAndGithub\Horizon-Ringworld','--instance','ringworld-dev','--trust-native-code') -NoNewWindow -Wait -PassThru -RedirectStandardOutput nb-out.txt -RedirectStandardError nb-err.txt; $p.ExitCode
  ```

  Use `Start-Process -Wait`: the launcher is a windowed program, and `& launcher ... *> file` returns before the
  build finishes. Pass the instance **id** (`ringworld-dev`): `Start-Process` doesn't quote arguments with spaces.
  A warm rebuild takes about a minute (compile ~8 s). Progress goes to stderr; the detail to
  `%APPDATA%\horizon-launcher\native\build.log`.
  Every build installs a new ~1 GB version (`%APPDATA%\horizon-launcher\versions\native-0a875da-<hash>`) and
  points the instance at it; the old ones stay. The one in use is `instances.json` -> `ringworld-dev.version`;
  `tools/dev-build.ps1` builds and then runs `horizon-launcher storage --clear spare-game-builds`, which
  removes the builds no instance plays (the launcher has no way to update a version in place).
- Mixins can only target functions in `functions.json` (`native\prebuilt\<commit>-...\engine\`): almost
  all are the game crate `horizon_client` (`crates/horizon-client/src/game/`). The library modules
  (`vanillagen`, `lod`, `save`, ...) are `horizon_client_lib` and mostly not there. A RETURN mixin can't
  sit on a body with `?` or closures; OVERWRITE the body instead when it is small.

  The launcher downloads the pinned SDK slices and its own Rust, compiles the mod, applies `[[native.mixin]]`
  rows, and installs the build as the version the instance plays. Its log: `native/build.log`.
- Repinning: `cargo horizon-mod update` (then rebuild); re-read every mixin target at the new commit.
- Find the Rust port of a vanilla method with `python tools/port_ledger.py where Class.method` in the Horizon
  checkout. A `[[native.mixin]]` reaches any non-generic `horizon-client` function; lower crates need
  `#[horizon_mod_api_macros::replaceable]` upstream.

## Building against unmerged engine changes (developer install)

The loop (noise map, world warp, structure markers) needs engine changes that are not in any release yet, so
the mod pins a local Horizon instead: branch `ringworld/dev` in `E:\horizon`, a merge of the three PR branches
(`ringworld/world-warp`, `ringworld/coordinate-map`, `ringworld/structure-markers`). `[native] horizon` in
`horizon-mod.toml` is that merge's commit. To redo it after any branch moves:

1. In `E:\horizon`: `git switch ringworld/dev`, merge the branches, commit (the checkout must be clean).
2. `cargo build --profile fast -p horizon-game`, then `-p horizon-prepare -p horizon-server` and
   `-p horizon-client-lib --bin horizon-ctl` as separate commands (`--bin` narrows every package).
3. Exporters: `target/fast/horizon-prepare compile-exporters` (JDK 25 on PATH, `.local/minecraft/26.3` copied
   from the D: checkout), then copy the printed folder's `server/`, `client/` and `manifest.json` into
   `exporters/` (git-ignored).
4. `cargo run --profile fast --locked -p cargo-horizon-mod -- wasm-std E:\horizon\target\fast\horizon-wasm-std.wasm`.
5. The user runs (it trusts unsigned code, so it is theirs to run):
   `horizon-launcher developer-install E:\horizon --program E:\horizon\target\fast\horizon-client.exe --trust-unsigned`,
   then `horizon-launcher prepare --version developer-<hash>`.
6. The prebuilt game the mod links against: `python tools/prebuilt_game.py build E:/horizon-prebuilt`
   (a release build), then build the mod with `HORIZON_LAUNCHER_DEVELOPER_SDK=E:\horizon-prebuilt` set and
   `--version developer-<hash>`. Without that variable the launcher looks for a published SDK and says
   "The mod tools … aren't ready yet".

### What the developer route really needs (learned 2026-11-24)

- `developer-install` also wants `horizon-prepare.exe`, `horizon-server.exe` (built separately: `--bin`
  narrows every `-p`), `exporters/` and `target/fast/horizon-wasm-std.wasm`; it fails listing them.
- The prebuilt game must be built with the **windows-gnu** toolchain at `tools/ci/rust-version`
  (1.99.1), as Horizon's CI does: `rustup toolchain install 1.99.1-x86_64-pc-windows-gnu`, MinGW gcc
  from MSYS2 (`pacman -S mingw-w64-x86_64-gcc`, then `C:\msys64\mingw64in` first on PATH), and
  `RUSTUP_TOOLCHAIN=1.99.1-x86_64-pc-windows-gnu CARGO_BUILD_JOBS=8 python tools/prebuilt_game.py build E:/horizon-prebuilt-<commit>`
  into a new, empty folder. MSVC links fail (unresolved game symbols); rustc may crash with 16 jobs.
- `prebuilt_game.py` builds `git archive HEAD`, not the working tree; its own two local workarounds
  (only needed with Cargo ≥ 1.100, harmless otherwise, never committed): drop `+ " -D warnings"` from
  `RUSTFLAGS`, and read the build-script output from `run/stdout` when `output` is missing.
- The launcher fetches the pinned commit's source from GitHub. For a local commit, fill its cache:
  `git -c core.autocrlf=false -c core.eol=lf archive --format=tar <sha> | tar -x -C %APPDATA%\horizon-launcher
ative\source\<sha>`
  plus a `.horizon-revision` file holding the sha (unpack into a temp folder, then rename).
- Build: `HORIZON_LAUNCHER_DEVELOPER_SDK=E:\horizon-prebuilt-<commit>` and
  `horizon-launcher native-build <mod> --instance ringworld-dev --version developer-<hash>` (~45 s).
- Every OVERWRITE mixin pins `fingerprint = "<sha256 of the target function's span>"`. Put 64 zeros,
  build, and copy the `got …` value from the E_FINGERPRINT error (one row per build). Re-pin after
  any engine change that touches a target.
- A mixin copy of a lower-crate replaceable function takes its file's imports: the target's module must
  import only public items (why `coordinate_map_for` moved to `worldgen::coordinate_map`).
- Play: the game refuses resources not registered by the launcher, so start it with
  `horizon-launcher play --instance ringworld-dev --world NAME --creative --arg --seed --arg 12345 --arg --control`,
  then drive it with `E:\horizon	argetast\horizon-ctl.exe` (status, command, blocks, screenshot…).

### World creation route (TODO §4, 2026-12-03)

- **World type:** data-pack preset `data/ringworld/worldgen/world_preset/ringworld.json`, listed first through
  the `minecraft:normal` world-preset tag. Horizon writes the chosen data-pack preset into
  `<world>/data/minecraft/world_gen_settings.dat` (`horizon:world_preset`); `src/preset.rs` reads it (and a
  dedicated server's `server.properties` `level-type`). The `ring-default-preset` HEAD mixin on
  `drain_native_title_request` selects Ringworld once per visit to Create New World and hands the biome
  registry and the game's data folder to `create::catalog` (`registry_entries` is world-only, so the title
  screen can't ask the API).
- **Options screen:** `register_preset_editors` → Horizon's `world_preset_editor` (Done/Cancel in the bottom
  33 px); `src/create/screen.rs` draws the Ring / Spawn biomes / Spawn structures tabs. Options travel as
  properties text under `ringworld:options` in the Overworld stem and are saved at creation to
  `<world>/horizon-mod-data/ringworld/options.properties` (only non-default boxes are written).
- **Driving it:** GUI 533×300 — title Singleplayer (267,133), Create New World (346,258), World tab
  (268,10), Customize (347,55), editor tabs (164/267/368, 16), editor Done (187,282), Create (188,283).
  `horizon-ctl scroll-at X Y AMOUNT` (positive = up). Saves: `%APPDATA%\horizon\instances\ringworld-dev\saves`;
  remove test worlds with `horizon-launcher worlds delete --instance ringworld-dev "<name>"`.
- **Unit tests without the SDK slices:** back up `Cargo.toml`/`Cargo.lock`, point `horizon-mod-api` at
  `E:/horizon/crates/horizon-mod-api`, run
  `CARGO_TARGET_DIR=E:/horizon-builds/mod-test RUSTUP_TOOLCHAIN=1.99.1-x86_64-pc-windows-msvc cargo test --lib`,
  then restore both files and delete `E:/horizon-builds/mod-test`.
- Mixin helpers may not carry doc comments or attributes (`E_INVALID_HELPER`): use `//` comments.

### State on 2026-11-26

| What | Where |
|---|---|
| Dev engine | `E:\horizon`, branch `ringworld/dev` = `85b1acdfa7` (2026-12-03: `59bc547` + `ringworld/chunk-shaper` `4c49240ed8`, which adds `ChunkShaper::keeps_piece`; not pushed). Worktrees: `E:\horizon-pl` periodic-levels, `E:\horizon-cm` coordinate-map, `E:\horizon-cs` chunk-shaper |
| Installed | `developer-03d1b3d1788f3ce5bcf0643fa7cfbe60467ec00ed77302971e3c067e31639dbb` (native `native-85b1acd-281f0a7da7f3`) in `ringworld-dev` (an allow rule in `.claude/settings.local.json` lets the agent run the exact `developer-install` command) |
| Prebuilt game | `E:\horizon-builds\prebuilt-85b1acd` (see \"Faster prebuilt builds\" below); the patched `prebuilt_game.py` copy lives in the session scratchpad (`prebuilt/`) |
| Open issues | none blocking; far-terrain panels, seam structures and new-world far-terrain speed fixed 2026-11-26 (mod `3e9707d`). The engine now fixes the seam requests and the density-step bleed itself (periodic-levels, far-lattice); the mod keeps the void skip |
| Test worlds | `LoopTest` (seed 12345, explored before the seam work) and `SeamTest2` (seed 4242) and `WallTest4` (seed 9090, ready in 11 s; seam and rims checked) and `FlashTest*` (seed 31337, the panel repro) in `ringworld-dev`; screenshots `E:\pr-ready-logs\loop\` |

### Faster prebuilt builds (2026-11-25)

`E:\horizon-builds` is in Malwarebytes' allow list (as are `E:\horizon`, `~\.cargo`, `~\.rustup` and
`C:\msys64\mingw64\bin`; the launcher's folder deliberately isn't). Build the prebuilt game there, from a
copy of `tools/prebuilt_game.py` with `ROOT` pinned to `Path("E:/horizon")`, the two workarounds above, and
`-Zthreads=8` added to its `rustflags`:

```bash
export PATH="/c/msys64/mingw64/bin:$PATH" RUSTUP_TOOLCHAIN=1.99.1-x86_64-pc-windows-gnu \
  CARGO_BUILD_JOBS=12 CARGO_TARGET_DIR=E:/horizon-builds/prebuilt-root RUSTC_BOOTSTRAP=1 \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
python -I <copy>/prebuilt_game.py build E:/horizon-builds/prebuilt-<commit>
```

The release profile's `codegen-units = 1` kept LLVM on one core for the big crates; 16 units cost the
dev build a few percent of speed in game. Times: full rebuild 16 min 10 s, incremental 14 min 16 s
(was 20–24 min), nearly all of it `horizon-client`. Game binaries 4–6 min, mod build ~40 s. Moving the
target folder made cargo reuse build scripts with the old path baked in: delete the workspace crates'
folders under `release/build` after any move.

## Upstream changes (horizon-rust/horizon)

Horizon is on GitLab since December 2026 (`gitlab.com/horizon-rust/horizon`, project id 89912221); use
`glab` (`C:\Program Files\glab\glab.exe`, signed in as Joey-Einerhand, git credentials through it), never
`gh`. `E:\horizon` (and `D:\Code\GitAndGithub\horizon`) have `origin` = GitLab; our branches push to the
GitLab fork, remote `gl` = `gitlab.com/Joey-Einerhand/horizon` (project id 89992218). The old `fork` remote
is the GitHub fork, kept for history. Migrated MRs keep their source branch inside the upstream project
(`github/fork/Joey-Einerhand/...`), where we can't push: such an MR is replaced by a new one from `gl`.
Open an MR with `glab api -X POST projects/89992218/merge_requests --input <json>` (`target_project_id`
89912221, `allow_collaboration` true); labels can't be set by us.

Status and texts: `docs/upstream/README.md`. Rules from Horizon's CONTRIBUTING/AGENTS:

1. Open an issue (or use one), comment `🤖 Agent: /claim`. A proposal (`proposal(...)`) is not claimed.
2. One change per branch off `origin/main`, under ~3000 lines. Titles `kind(area): what changes`
   (`extra(mods,…)` for mod API additions).
3. Run `python3 tools/pr_ready.py --base origin/main` and paste its block in the PR's Self-check. Run it in WSL:
   `export PATH="$HOME/bin:$HOME/.cargo/bin:$PATH"; mold -run python3 tools/pr_ready.py --base origin/main`.
   Never export `RUSTFLAGS`: it replaces Horizon's `-Zthreads=8` config and leaks into Python tests that run
   cargo outside the repo (where `-Z` is refused), failing them. `mold -run` only swaps the linker.
   Set `CARGO_BUILD_JOBS=6`: every `mold` link of a test binary holds ~3 GB, and 16 at once overran WSL's 24 GB
   (load 100+, the VM stopped answering). The PC has 32 GB and Windows keeps ~10 GB, so don't build the mod on
   Windows while a check runs in WSL. A hung VM: `wsl --shutdown` (the repo on its disk survives).
   Failures that also occur on `main` are pre-existing: say so in the PR with the evidence.
4. Push to the fork (`git push gl <branch>`), open a draft MR (`Fixes #N`, template filled, "Allow commits from members"), mark it ready
   once the block is in. Never rebase or force-push after a maintainer pushes; `git merge origin/main` instead.
5. Agent posts start with `🤖 Agent:`; PR bodies end with `🤖 Agent: <model> via <tool>: <what>`. No
   `Co-Authored-By` for the agent in commits.
6. Don't mention the mod in other people's threads unless it matters there.
7. CI on a fork's MR runs once a maintainer has read the change.
8. Checking several engine worktrees on Windows: give each its own `CARGO_TARGET_DIR`. A shared one let cargo
   reuse another worktree's `horizon-core` and report errors that weren't there (2026-12-07).

## Safety notes

- Never `git worktree remove --force` a worktree that holds a junction: it deletes the junction's target.
  Copy data into worktrees instead of linking (it happened once to `horizon\.local`).
- `play-offline.bat` / `.ps1` in the Horizon checkout are the user's untracked files: never commit them.
- Engine pushes go to GitLab (`git push gl <branch>`), authenticated through `glab`; `gh` is only for the
  mod's own GitHub repository.
# Development process (Horizon-Ringworld)

How this mod is built, tested and taken upstream. Keep it current: it is the hand-over note when a work
session's context is lost.

## Machines and paths

| What | Where |
|---|---|
| This mod | `D:\Code\GitAndGithub\Horizon-Ringworld` (git, AGPL-3.0 + MPL-2.0 ported files, see `NOTICE`); remote `origin` = Joey-Einerhand/horizon-ringworld-mod-claude (private), branch `main` |
| Horizon checkout (reference, upstream drafts) | `D:\Code\GitAndGithub\horizon` (origin = horizon-rust/horizon, fork = Joey-Einerhand/horizon over HTTPS) |
| Horizon in WSL (PR checks) | Ubuntu 22.04, `~/horizon` (remotes origin + fork), Python 3.12 at `~/bin/python3` (uv), Rust in `~/.cargo` |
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

## Upstream changes (horizon-rust/horizon)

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
4. Push to the fork, open a draft PR (`Fixes #N`, template filled, "Allow edits by maintainers"), mark it ready
   once the block is in. Never rebase or force-push after a maintainer pushes; `git merge origin/main` instead.
5. Agent posts start with `🤖 Agent:`; PR bodies end with `🤖 Agent: <model> via <tool>: <what>`. No
   `Co-Authored-By` for the agent in commits.
6. Don't mention the mod in other people's threads unless it matters there.
7. CI from a fork waits for a maintainer's "Approve and run"; try runs (`gh workflow run checks`) are for
   org members only.

## Safety notes

- Never `git worktree remove --force` a worktree that holds a junction: it deletes the junction's target.
  Copy data into worktrees instead of linking (it happened once to `horizon\.local`).
- `play-offline.bat` / `.ps1` in the Horizon checkout are the user's untracked files: never commit them.
- `gh` lives at `C:\Program Files\GitHub CLI\gh.exe`; push with
  `git -c credential.helper= -c "credential.helper=!'/c/Program Files/GitHub CLI/gh.exe' auth git-credential" push fork <branch>`.

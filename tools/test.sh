#!/bin/bash
# test.sh [mod folder] [test name]: the mod's unit tests against E:/horizon's API. Cargo files are restored on exit.
cd "${1:-/d/Code/GitAndGithub/Horizon-Ringworld}" || exit 1
T=$(mktemp -d); cp Cargo.toml Cargo.lock "$T/"; trap 'cp "$T/Cargo.toml" "$T/Cargo.lock" .; rm -r "$T"' EXIT
sed -i 's#path = ".horizon/sdk/api/crates/horizon-mod-api"#path = "E:/horizon/crates/horizon-mod-api"#' Cargo.toml
# The build folder is shared by several worktrees: newer files make cargo rebuild this one's tests.
find src data assets -type f -exec touch {} +
export RINGWORLD_BIOME_PARAMETERS="${RINGWORLD_BIOME_PARAMETERS:-E:/horizon/.local/horizon-client/26.4.1/biome-parameters/overworld.json}"
# Optimised (the salt searches), with the overflow and debug checks still on.
CARGO_PROFILE_TEST_OPT_LEVEL=2 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_BUILD_JOBS=${JOBS:-6} CARGO_TARGET_DIR=E:/horizon-builds/mod-test RUSTUP_TOOLCHAIN=1.99.1-x86_64-pc-windows-msvc cargo test --lib ${2:+-- $2} > "$T/out" 2>&1; code=$?
grep -E "^test result|FAILED|failed$|panicked|^error|^warning: unused" -A7 "$T/out" | head -${LINES_OUT:-60}
exit $code

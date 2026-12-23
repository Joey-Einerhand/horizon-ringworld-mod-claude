#!/bin/bash
# test.sh [mod folder] [test name]: the mod's unit tests against E:/horizon's API, in a copy of the mod. For a mod
# that builds on this one, this one is copied beside it, as the launcher does. Files keep their times, so only what changed is built.
HERE=$(cd "$(dirname "$0")/.." && pwd); MOD=$(cd "${1:-$HERE}" && pwd) || exit 1
D=/e/horizon-builds/mod-test-src; mkdir -p "$D"
for mod in "$HERE" "$MOD"; do
    to="$D/$(basename "$mod")"; rm -rf "${to:?}"; mkdir "$to"
    cp -rp "$mod"/{Cargo.toml,horizon-mod.toml,src,data,assets} "$to"; [ -f "$mod/Cargo.lock" ] && cp "$mod/Cargo.lock" "$to"
    sed -i 's#path = ".horizon/sdk/api/crates/horizon-mod-api"#path = "E:/horizon/crates/horizon-mod-api"#' "$to/Cargo.toml"
done
cd "$D/$(basename "$MOD")" || exit 1
[ "$MOD" != "$HERE" ] && sed -i "/^\[dependencies\]/a ringworld = { package = \"mod-ringworld\", path = \"../$(basename "$HERE")\" }" Cargo.toml
export RINGWORLD_BIOME_PARAMETERS="${RINGWORLD_BIOME_PARAMETERS:-E:/horizon/.local/horizon-client/26.4.1/biome-parameters/overworld.json}"
# Optimised (the salt searches), with the overflow and debug checks still on.
CARGO_PROFILE_TEST_OPT_LEVEL=2 CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_BUILD_JOBS=${JOBS:-6} CARGO_TARGET_DIR=E:/horizon-builds/mod-test RUSTUP_TOOLCHAIN=1.99.1-x86_64-pc-windows-msvc cargo test --lib ${2:+-- $2} > "$D/out" 2>&1; code=$?
grep -E "^test result|FAILED|failed$|panicked|^error|^warning: unused" -A7 "$D/out" | head -${LINES_OUT:-60}
exit $code

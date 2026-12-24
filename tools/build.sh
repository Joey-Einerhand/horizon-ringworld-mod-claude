#!/bin/bash
# build.sh [mod folder...]: build the mods' committed HEADs into the test instance (ringworld-main), on the
# pinned Horizon nightly. The first folder is this mod unless others are given.
# ENGINE (installed version), SDK (a prebuilt game made here, for a pin without a nightly) and INSTANCE can be set;
# docs/DEVELOPMENT.md says where they come from.
HERE=$(cd "$(dirname "$0")/.." && pwd)
D=/e/horizon-builds/mod-src; rm -rf "${D:?}"; mkdir -p "$D"
[ $# -eq 0 ] && set -- "$HERE"
for mod in "$@"; do
    name=$(basename "$mod"); mkdir "$D/$name"
    git -C "$mod" archive HEAD | tar -x -C "$D/$name" || exit 1
done
[ -n "$SDK" ] && export HORIZON_LAUNCHER_DEVELOPER_SDK="$SDK"
"$LOCALAPPDATA/Programs/Horizon Launcher/horizon-launcher.exe" native-build 'E:\horizon-builds\mod-src' \
    --instance "${INSTANCE:-ringworld-main}" --version "${ENGINE:-nightly-2026-12-23-4d72ee1}" \
    --trust-native-code 2>&1 | tail -40

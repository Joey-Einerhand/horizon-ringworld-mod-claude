#!/bin/bash
# build.sh [mod folder...]: build the mods' committed HEADs into the test instance (ringworld-main), on the
# developer build of the pinned Horizon. The first folder is this mod unless others are given.
# ENGINE (developer version), SDK (prebuilt game) and INSTANCE can be set; docs/DEVELOPMENT.md says where they come from.
HERE=$(cd "$(dirname "$0")/.." && pwd)
D=/e/horizon-builds/mod-src; rm -rf "${D:?}"; mkdir -p "$D"
[ $# -eq 0 ] && set -- "$HERE"
for mod in "$@"; do
    name=$(basename "$mod"); mkdir "$D/$name"
    git -C "$mod" archive HEAD | tar -x -C "$D/$name" || exit 1
done
HORIZON_LAUNCHER_DEVELOPER_SDK="${SDK:-E:\\horizon-builds\\prebuilt-0775370}" \
    "$LOCALAPPDATA/Programs/Horizon Launcher/horizon-launcher.exe" native-build 'E:\horizon-builds\mod-src' \
    --instance "${INSTANCE:-ringworld-main}" --version "${ENGINE:-developer-22cba993f4fbf6575a1268b8bb38edc150fd4e0f0ef3f3a8f5a131585c536a59}" \
    --trust-native-code 2>&1 | tail -40

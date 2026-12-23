#!/bin/bash
# play.sh <native version> [game args...]: start the test instance (ringworld-main) with no window on the desktop and the
# control socket on, for horizon-ctl. --world NAME opens a world, --server HOST:PORT joins a server.
# Refuses while a game runs; SKIP=<pid> leaves out one process, such as a test server's.
L="$LOCALAPPDATA/Programs/Horizon Launcher/horizon-launcher.exe"; C=/e/horizon/target/fast/horizon-ctl.exe
tasklist 2>/dev/null | grep -i "horizon-client.exe" | grep -qv " ${SKIP:-none} " && { echo "a game is already running"; exit 1; }
v=$1; shift; args=(); for a in --control --offscreen --width 1280 --height 720 --no-experimental-warning "$@"; do args+=(--arg "$a"); done
("$L" play --instance ringworld-main --version "$v" "${args[@]}" > /e/horizon-builds/play-main.log 2>&1 &)
for i in $(seq 1 45); do
    sleep 2; $C --timeout 3 screen >/dev/null 2>&1 && { echo "up after $((i*2)) s"; exit 0; }
    grep -q "crash report saved" /e/horizon-builds/play-main.log && break
done
echo "not up"; tail -5 /e/horizon-builds/play-main.log; exit 1

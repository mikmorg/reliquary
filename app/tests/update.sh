#!/bin/bash
# Does a running app update itself, and only with something signed with its
# own key? Builds three debug AppImages, so it takes several minutes.
#   xvfb-run -a dbus-run-session bash app/tests/update.sh
set -eu
cd "$(dirname "$0")/../.."
tmp=$(mktemp -d); pids=()
trap 'kill -9 "${pids[@]}" 2>/dev/null || true; pkill -9 -f "$tmp" 2>/dev/null || true; rm -rf "$tmp"; git checkout -q Cargo.toml Cargo.lock 2>/dev/null || true' EXIT
make() { RELIQUARY_PROFILE=debug RELIQUARY_KEYS="$tmp/$2" scripts/release.sh "$1" linux > "$tmp/build.log" 2>&1 || { tail -20 "$tmp/build.log"; exit 1; }; mkdir -p "$tmp/$3"; mv dist/app/* "$tmp/$3/"; }
make 0.1.0 ours old
make 0.1.1 ours new
make 0.1.2 theirs forged
data=$tmp/server; port=18495
r() { target/debug/reliquary --data "$data" "$@"; }
r init --url "http://127.0.0.1:$port" --organiser Mike >/dev/null
sed -i "s/127.0.0.1:8460/127.0.0.1:$port/; s/keep_free_gb = 50/keep_free_gb = 0/" "$data/reliquary.toml"
cp "$tmp"/forged/* "$data/app/"
r serve 2>/dev/null & pids+=($!)
sleep 1
code=$(r invite Maria | grep -o '/join/[0-9a-f]*' | head -1 | cut -d/ -f3)
mkdir -p "$tmp/home/Pictures"
img="$tmp/home/Family archive setup ($code at 127.0.0.1=$port).AppImage"
cp "$tmp/old/Reliquary.AppImage" "$img"; chmod +x "$img"
sum() { sha256sum "$1" | cut -d' ' -f1; }
HOME=$tmp/home XDG_CACHE_HOME=$tmp/home/.cache RELIQUARY_APP_DATA=$tmp/home/data RELIQUARY_HURRY=1 APPIMAGE_EXTRACT_AND_RUN=1 GDK_BACKEND=x11 "$img" --quiet > "$tmp/app.log" 2>&1 & pids+=($!)
version() { sqlite3 "$data/catalogue.sqlite" "SELECT version FROM computers" 2>/dev/null; }
for _ in $(seq 100); do [ -n "$(version)" ] && break; sleep .3; done
[ "$(version)" = 0.1.0 ] || { echo "FAILED: the app did not join"; tail "$tmp/app.log"; exit 1; }
for _ in $(seq 100); do grep -q "^update:" "$tmp/app.log" && break; sleep .3; done
grep "^update:" "$tmp/app.log" | head -1
[ "$(sum "$img")" = "$(sum "$tmp/old/Reliquary.AppImage")" ] || { echo "FAILED: a forged update was installed"; exit 1; }
cp "$tmp"/new/Reliquary* "$data/app/"; cp "$tmp/new/latest.json" "$data/app/"
for _ in $(seq 200); do [ "$(version)" = 0.1.1 ] && break; sleep .3; done
[ "$(version)" = 0.1.1 ] || { echo "FAILED: still $(version)"; tail "$tmp/app.log"; exit 1; }
[ "$(sum "$img")" = "$(sum "$tmp/new/Reliquary.AppImage")" ]
echo "update: refused the forged one, installed ours, and carried on by itself"

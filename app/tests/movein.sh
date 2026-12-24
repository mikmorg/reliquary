#!/bin/bash
# The released Linux app, the way a relative meets it: downloaded by invitation,
# started from Downloads, then the download is deleted.
#   scripts/release.sh 0.1.0 linux && xvfb-run -a dbus-run-session bash app/tests/movein.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
[ -f dist/app/Reliquary.AppImage ] || { echo "build it first: scripts/release.sh 0.1.0 linux"; exit 1; }
cargo build -q -p reliquary-server
w=$(mktemp -d); srv=
stop() { pkill -f "^$w/" 2>/dev/null || true; [ -z "$srv" ] || kill "$srv" 2>/dev/null || true; sleep 1; rm -rf "$w"; }
trap stop EXIT
fail() { echo "movein: $1"; cat "$w/log" 2>/dev/null | tail -20; exit 1; }
r="target/debug/reliquary --data $w/server"
$r init --url http://127.0.0.1:8467 --organiser Test >/dev/null
sed -i 's/^listen.*/listen = "127.0.0.1:8467"/' "$w/server/reliquary.toml"
cp dist/app/* "$w/server/app/"
RELIQUARY_LISTEN=127.0.0.1:8467 $r serve >"$w/server.log" 2>&1 & srv=$!
sleep 1
link=$($r invite Maria | grep -oE 'http://[^ ]+/join/[0-9a-f]+' | head -1)
mkdir -p "$w/home/Downloads" "$w/home/Pictures"
# the page offers the file under a name that carries the invitation
url=http://127.0.0.1:8467$(curl -sf -A "Mozilla/5.0 (X11; Linux x86_64)" "$link" | grep -oE "class=b href='[^']*'" | cut -d"'" -f2)
(cd "$w/home/Downloads" && curl -sfOJ "$url") || fail "could not download $url"
got=$(ls "$w/home/Downloads"); echo "downloaded: ${got//[0-9a-f]/x}"
chmod +x "$w/home/Downloads/$got"
# not through env(1): the "=" in the file name would look like a setting to it
run() { (
  export HOME="$w/home" XDG_DATA_HOME="$w/home/.local/share" XDG_CONFIG_HOME="$w/home/.config" XDG_CACHE_HOME="$w/home/.cache"
  export APPIMAGE_EXTRACT_AND_RUN=1 TMPDIR="$w" WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 LIBGL_ALWAYS_SOFTWARE=1
  exec "$@" >>"$w/log" 2>&1
) & }
run "$w/home/Downloads/$got"
home=$w/home/.local/share/app.reliquary.family/Reliquary.AppImage
for _ in $(seq 60); do $r status | grep -q "last in touch" && break; sleep 1; done
$r status | grep -q "last in touch" || fail "it did not join"
[ -x "$home" ] || fail "it did not move in"
rm "$w/home/Downloads/$got"
grep -q "Exec=\"$home\"" "$w/home/.local/share/applications/app.reliquary.family.desktop" || fail "no entry in the menu"
grep -rqs "app.reliquary.family/Reliquary.AppImage" "$w/home/.config/autostart" || fail "it would not start with the computer: $(cat "$w"/home/.config/autostart/* 2>/dev/null)"
[ -z "$(find "$w/home/Downloads" -type f)" ] || fail "something is left in Downloads"
echo "movein: joined from its own name, moved out of Downloads, in the menu, starts with the computer"

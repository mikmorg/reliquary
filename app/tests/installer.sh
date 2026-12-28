#!/bin/bash
# The Windows installer under Wine: silent install from a file named with an
# invitation, the app finds it, installing again over it works, and removing
# the program leaves the person's data alone.
#   xvfb-run -a bash app/tests/installer.sh
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d); trap 'env -i WINEPREFIX="$tmp/w" PATH=/usr/bin wineserver -k 2>/dev/null || true; rm -rf "$tmp" || true' EXIT
code=river-apple-seven-moon
w() { env -i HOME="$tmp" PATH=/usr/bin:/bin:/usr/lib/wine DISPLAY="$DISPLAY" XAUTHORITY="${XAUTHORITY:-}" WINEPREFIX="$tmp/w" WINEDEBUG=-all timeout 90 "$@" >/dev/null 2>&1; }
cp "$root"/target/x86_64-pc-windows-gnu/release/bundle/nsis/"Family archive"_*_x64-setup.exe "$tmp/Family archive setup ($code at photos.example.org) (1).exe"
# pretend that WebView2 is there, as it is on any current Windows
w wine64 reg add 'HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' /v pv /d 120.0.0.0 /f
w wine "$tmp/Family archive setup ($code at photos.example.org) (1).exe" /S
local_=$(echo "$tmp"/w/drive_c/users/*/AppData/Local | tr ' ' '\n' | grep -v Public)
app="$local_/Family archive/reliquary-app.exe"
for f in reliquary-app.exe WebView2Loader.dll uninstall.exe invite.txt; do [ -f "$local_/Family archive/$f" ] || { echo "FAILED: $f was not installed"; exit 1; }; done
# the closing message tells people to double-click this, by this name
ls "$tmp"/w/drive_c/users/*/Desktop/"Family archive.lnk" >/dev/null 2>&1 || { echo "FAILED: no \"Family archive\" on the desktop; there is: $(ls "$tmp"/w/drive_c/users/*/Desktop/ 2>/dev/null | tr '\n' ' ')"; exit 1; }
w wine64 "$app" --show-invitation
said=$(cat "$(find "$tmp/w/drive_c" -name reliquary-invitation.txt | head -1)")
[ "$said" = "Some((\"https://photos.example.org\", \"$code\"))" ] || { echo "FAILED: the app read $said"; exit 1; }
mkdir -p "$local_/app.reliquary.family/engine"; echo precious > "$local_/app.reliquary.family/engine/identity.json"
w wine "$tmp/Family archive setup ($code at photos.example.org) (1).exe" /S
[ -f "$app" ] || { echo "FAILED: installing again"; exit 1; }
w wine "$local_/Family archive/uninstall.exe" /S; sleep 4
[ ! -f "$app" ] || { echo "FAILED: still there after removing"; exit 1; }
[ "$(cat "$local_/app.reliquary.family/engine/identity.json")" = precious ] || { echo "FAILED: removing the program touched the data"; exit 1; }
# opened by hand: no pages and no questions, and the program is there. An entry
# that an earlier program left in the list of programs must not make this an
# update, which would leave nothing on the desktop to click.
desk=$(ls -d "$tmp"/w/drive_c/users/*/Desktop | grep -v Public | head -1)
rm -f "$desk/Family archive.lnk"
key='HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Family archive'
was="C:\\users\\$(basename "$(dirname "$desk")")\\AppData\\Local\\Family archive"
w wine64 reg add "$key" /v UninstallString /d "\"$was\\uninstall.exe\"" /f
w wine64 reg add "$key" /v InstallLocation /d "\"$was\"" /f
env -i HOME="$tmp" PATH=/usr/bin:/bin:/usr/lib/wine DISPLAY="$DISPLAY" XAUTHORITY="${XAUTHORITY:-}" WINEPREFIX="$tmp/w" WINEDEBUG=-all timeout 60 wine "$tmp/Family archive setup ($code at photos.example.org) (1).exe" >/dev/null 2>&1 &
for _ in $(seq 40); do [ -f "$local_/Family archive/invite.txt" ] && break; sleep 1; done
[ -f "$app" ] && [ -f "$local_/Family archive/invite.txt" ] || { echo "FAILED: opened by hand, it waits for somebody to press a button"; exit 1; }
for _ in $(seq 10); do [ -f "$desk/Family archive.lnk" ] && break; sleep 1; done
[ -f "$desk/Family archive.lnk" ] || { echo "FAILED: opened by hand over a left-over entry, it put nothing on the desktop"; exit 1; }
echo "installer: installs with and without a sound, asks nothing, carries the invitation, leaves data alone"

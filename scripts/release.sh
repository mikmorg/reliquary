#!/bin/bash
# Build and sign the app for Windows and Linux, ready to put on the server.
#
#   scripts/release.sh 0.2.0            both kinds
#   scripts/release.sh 0.2.0 windows    only one
#
# The first run makes the key that updates are signed with, in
# ~/.config/reliquary-release/. Every installed app trusts that key and no
# other: KEEP A COPY SOMEWHERE SAFE. Without it no app out there can ever be
# updated again, and whoever has it can put programs on the family's computers.
set -euo pipefail
cd "$(dirname "$0")/.."
version=${1:?usage: scripts/release.sh <version, e.g. 0.2.0> [windows|linux]}
only=${2:-}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "The version must look like 0.2.0"; exit 1; }
keys=${RELIQUARY_KEYS:-$HOME/.config/reliquary-release}
profile=${RELIQUARY_PROFILE:-release}          # "debug" is for the update test
flag=; [ "$profile" = debug ] && flag=--debug

[ -d app/node_modules ] || (cd app && npm ci --silent)
if [ ! -f "$keys/update.key" ]; then
  mkdir -p "$keys"; chmod 700 "$keys"
  (cd app && npx tauri signer generate --ci -p "" -w "$keys/update.key" >/dev/null)
  chmod 600 "$keys/update.key"
  echo "Made a new signing key in $keys. Keep a copy of it somewhere safe, now."
fi
export TAURI_SIGNING_PRIVATE_KEY=$(cat "$keys/update.key") TAURI_SIGNING_PRIVATE_KEY_PASSWORD=${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}
export RELIQUARY_UPDATE_KEY=$(cat "$keys/update.key.pub")
sed -i "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml
conf="{\"bundle\":{\"createUpdaterArtifacts\":true},\"plugins\":{\"updater\":{\"pubkey\":\"$RELIQUARY_UPDATE_KEY\"}}}"
out=dist/app; rm -rf "$out"; mkdir -p "$out"
platforms=()

if [ "$only" != linux ]; then
  (cd app && npx tauri build $flag --target x86_64-pc-windows-gnu --bundles nsis --config "$conf")
  f="target/x86_64-pc-windows-gnu/$profile/bundle/nsis/Family archive_${version}_x64-setup.exe"
  cp "$f" "$out/Reliquary-$version-setup.exe"; cp "$f" "$out/Reliquary-setup.exe"
  platforms+=("\"windows-x86_64\": {\"file\": \"Reliquary-$version-setup.exe\", \"signature\": \"$(cat "$f.sig")\"}")
fi
if [ "$only" != windows ]; then
  # an AppImage runs without FUSE when it is told to unpack itself
  (cd app && APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1 npx tauri build $flag --bundles appimage --config "$conf")
  f="target/$profile/bundle/appimage/Family archive_${version}_amd64.AppImage"
  cp "$f" "$out/Reliquary-$version.AppImage"; cp "$f" "$out/Reliquary.AppImage"
  platforms+=("\"linux-x86_64\": {\"file\": \"Reliquary-$version.AppImage\", \"signature\": \"$(cat "$f.sig")\"}")
fi
(IFS=,; echo "{\"version\": \"$version\", \"platforms\": {${platforms[*]}}}") > "$out/latest.json"
ls -la "$out"
echo
echo "Copy these into the \"app\" folder of the server's data, latest.json last:"
echo "    rsync -a --exclude latest.json $out/ server:/var/lib/reliquary/app/ && rsync -a $out/latest.json server:/var/lib/reliquary/app/"
echo "New relatives get this version from their invitation. Everyone else is updated by itself within a day."

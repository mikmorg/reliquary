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
#
# Two things can be set from outside:
#
#   RELIQUARY_OUT=/some/folder    where the result goes, instead of dist/app.
#                                 That folder is emptied first.
#   RELIQUARY_SIGN_COMMAND="/path/to/sign-windows %1"
#                                 a command that signs, in place, the Windows file
#                                 that %1 stands for (see scripts/sign-windows.example.sh
#                                 and docs/OPERATING.md, "The Windows warning").
#                                 Without it the installer is built unsigned.
#
# The sign command is run nine times for one Windows build: for the program, its
# loader, five helpers of the installer, the uninstaller and the installer
# itself. The uninstaller is handed over under a name without ".exe". The
# command is split at single spaces and may contain neither ' nor $, so make it
# the path of a small script of your own followed by %1. Passwords, PINs and
# the like belong inside that script, never in the variable: the build prints it.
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
conf="{\"bundle\":{\"createUpdaterArtifacts\":true},\"plugins\":{\"updater\":{\"pubkey\":\"$RELIQUARY_UPDATE_KEY\"}}}"
# Windows files are signed while they are built, not afterwards: the signature
# for updates is made over the finished installer, and a file changed after
# that would be refused by every installed app.
winconf=$conf
sign=${RELIQUARY_SIGN_COMMAND:-}
if [ -n "$sign" ]; then
  [[ " $sign " == *" %1 "* ]] || { echo "RELIQUARY_SIGN_COMMAND must contain %1 as a word of its own: it stands for the file to sign."; exit 1; }
  case $sign in *\'*|*\$*) echo "RELIQUARY_SIGN_COMMAND may contain neither ' nor \$. Put the details into a script and name that."; exit 1;; esac
  quoted=$(RELIQUARY_SIGN_COMMAND="$sign" node -e 'process.stdout.write(JSON.stringify(process.env.RELIQUARY_SIGN_COMMAND))')
  winconf="{\"bundle\":{\"createUpdaterArtifacts\":true,\"windows\":{\"signCommand\":$quoted}},\"plugins\":{\"updater\":{\"pubkey\":\"$RELIQUARY_UPDATE_KEY\"}}}"
fi
out=${RELIQUARY_OUT:-dist/app}
if [ -d "$out" ] && [ -n "$(ls -A "$out" | grep -Ev '^(latest\.json|.*\.(exe|AppImage|sig))$')" ]; then
  echo "$out has things in it that are not an earlier release. It would be emptied, so nothing was done."; exit 1
fi
sed -i "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml
rm -rf "$out"; mkdir -p "$out"
platforms=()

if [ "$only" != linux ]; then
  (cd app && npx tauri build $flag --target x86_64-pc-windows-gnu --bundles nsis --config "$winconf")
  f="target/x86_64-pc-windows-gnu/$profile/bundle/nsis/Family archive_${version}_x64-setup.exe"
  if [ -z "$sign" ]; then
    echo "The Windows installer is not signed. See docs/OPERATING.md, \"The Windows warning\"."
  elif command -v osslsigncode >/dev/null; then
    if osslsigncode verify -in "$f" 2>&1 | grep -q "No signature found"; then echo "The sign command ran but the installer carries no signature."; exit 1; fi
  else
    echo "osslsigncode is not installed, so whether the installer carries a signature was not checked."
  fi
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

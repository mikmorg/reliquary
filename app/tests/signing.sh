#!/bin/bash
# Does the release script sign the Windows installer when it is given a command
# to sign with? Uses a certificate made here and thrown away afterwards, so it
# proves the plumbing and nothing else: Windows treats such a signature as none.
# Builds the Windows app (debug) twice over, so the first run takes many
# minutes and several GB under target/.
#   bash app/tests/signing.sh
set -eu
cd "$(dirname "$0")/../.."
command -v osslsigncode >/dev/null || { echo "signing: SKIPPED, nothing was checked: osslsigncode is not installed (apt-get install osslsigncode)"; exit 0; }
tmp=$(mktemp -d)
cp Cargo.toml Cargo.lock "$tmp/"
trap 'cp "$tmp/Cargo.toml" "$tmp/Cargo.lock" . 2>/dev/null || true; rm -rf "$tmp"' EXIT
released() { ls -la --time-style=full-iso dist/app 2>&1 || true; }
before=$(released)

openssl req -x509 -newkey rsa:2048 -nodes -keyout "$tmp/key.pem" -out "$tmp/cert.pem" -days 2 -subj "/CN=Reliquary signing test" -addext "extendedKeyUsage=codeSigning" 2>/dev/null
cat > "$tmp/sign.sh" <<EOF
#!/bin/bash
set -eu
echo "\$1" >> "$tmp/signed.log"
osslsigncode sign -certs "$tmp/cert.pem" -key "$tmp/key.pem" -h sha256 -n "Family archive" -in "\$1" -out "\$1.signed~" >/dev/null
mv "\$1.signed~" "\$1"
touch "$tmp/last"
EOF
chmod +x "$tmp/sign.sh"
release() { RELIQUARY_PROFILE=debug RELIQUARY_KEYS="$tmp/keys" RELIQUARY_OUT="$tmp/$1" scripts/release.sh 0.0.1 windows > "$tmp/$1.log" 2>&1; }

# a command that could not sign anything is refused before anything is built
for bad in "$tmp/sign.sh" "$tmp/sign.sh '%1'" "$tmp/sign.sh \$HOME %1"; do
  if RELIQUARY_SIGN_COMMAND="$bad" release refused; then echo "FAILED: the release script accepted the sign command: $bad"; exit 1; fi
  grep -q "RELIQUARY_SIGN_COMMAND" "$tmp/refused.log" || { echo "FAILED: refusing \"$bad\", it did not say why"; tail -5 "$tmp/refused.log"; exit 1; }
  cmp -s Cargo.toml "$tmp/Cargo.toml" || { echo "FAILED: a refused sign command left the version changed"; exit 1; }
done

RELIQUARY_SIGN_COMMAND="$tmp/sign.sh %1" release out || { echo "FAILED: the signed build"; tail -30 "$tmp/out.log"; exit 1; }
for name in reliquary-app.exe x64-setup.exe; do grep -q "$name\$" "$tmp/signed.log" || { echo "FAILED: $name was not handed to the sign command, only:"; cat "$tmp/signed.log"; exit 1; }; done
osslsigncode verify -CAfile "$tmp/cert.pem" -in "$tmp/out/Reliquary-setup.exe" > "$tmp/verify.log" 2>&1 || { echo "FAILED: the installer does not carry a good signature"; tail -15 "$tmp/verify.log"; exit 1; }
# the signature for updates is made over the signed installer, not before
sig="target/x86_64-pc-windows-gnu/debug/bundle/nsis/Family archive_0.0.1_x64-setup.exe.sig"
[ -f "$sig" ] && [ ! "$tmp/last" -nt "$sig" ] || { echo "FAILED: the update signature is older than the last signing"; exit 1; }
grep -q "\"signature\": \"$(cat "$sig")\"" "$tmp/out/latest.json" || { echo "FAILED: latest.json does not carry that update signature"; exit 1; }
# what ends up on a relative's computer is signed too, not only the wrapping
inside=
if command -v 7z >/dev/null; then
  7z x -y -o"$tmp/in" "$tmp/out/Reliquary-setup.exe" >/dev/null
  for name in reliquary-app.exe uninstall.exe WebView2Loader.dll; do
    one=$(find "$tmp/in" -name "$name" | head -1)
    [ -n "$one" ] && osslsigncode verify -CAfile "$tmp/cert.pem" -in "$one" >/dev/null 2>&1 || { echo "FAILED: $name inside the installer is not signed"; exit 1; }
  done
  inside=", and so are the program, its loader and the uninstaller inside it"
fi
[ "$(released)" = "$before" ] || { echo "FAILED: a build for somewhere else changed dist/app"; exit 1; }

# and without a command everything is as it was: built, not signed, and said so
release plain || { echo "FAILED: the unsigned build"; tail -30 "$tmp/plain.log"; exit 1; }
osslsigncode verify -in "$tmp/plain/Reliquary-setup.exe" 2>&1 | grep -q "No signature found" || { echo "FAILED: without a sign command the installer should carry no signature"; exit 1; }
grep -q "The Windows installer is not signed" "$tmp/plain.log" || { echo "FAILED: the release script did not say that the installer is unsigned"; exit 1; }
[ "$(released)" = "$before" ] || { echo "FAILED: a build for somewhere else changed dist/app"; exit 1; }
echo "signing: with a sign command the installer is signed$inside; the update signature covers the signed file; without one it is built unsigned and says so ($(wc -l < "$tmp/signed.log") files were signed)"

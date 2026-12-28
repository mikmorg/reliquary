#!/bin/bash
# An example of the small script that signs one Windows file in place, for
#
#   RELIQUARY_SIGN_COMMAND="/path/to/sign-windows %1" scripts/release.sh 0.2.0
#
# Copy it out of this folder (beside the update key is a good place:
# ~/.config/reliquary-release/sign-windows), make the copy executable and fill
# in what your certificate needs. Keep the copy out of the repository: it says
# where your key is, and may hold a PIN.
#
# As it stands this script signs nothing: it stops, so that a build cannot
# seem signed when it is not. Nobody has tried it with a bought certificate yet.
#
# The release script hands over one file at a time, nine for each Windows
# build. One of them, the uninstaller, has a name without ".exe". The script
# must leave the signed file under the same name, and must end with an error
# when signing fails: the build then stops, instead of giving you an installer
# that is signed only in parts.
#
# Every signature needs a timestamp (-ts below). Without one, the installer
# stops counting as signed on the day the certificate runs out.
set -euo pipefail
f=${1:?usage: sign-windows <file to sign>}

echo "sign-windows: fill in the certificate first; see the comments in $0" >&2
exit 1

# --- A certificate on a token or card (YubiKey, Certum card), through PKCS#11.
# osslsigncode cannot write over the file it reads, hence the second name.
# Remove the two lines above, and put your own values where the <...> are.
osslsigncode sign \
  -pkcs11module </usr/lib/x86_64-linux-gnu/the module for your token.so> \
  -pkcs11cert '<pkcs11: address of the certificate>' \
  -key '<pkcs11: address of the key>' \
  -h sha256 -n "Family archive" \
  -ts http://timestamp.digicert.com \
  -in "$f" -out "$f.signed~"
mv "$f.signed~" "$f"

# --- A key that stays with the certificate's seller or with Microsoft: jsign
# (needs Java) signs in place and knows these services by name. Use it instead
# of the lines above. For example:
#
#   jsign --storetype TRUSTEDSIGNING --keystore <region>.codesigning.azure.net \
#         --storepass "<access token>" --alias <account>/<profile> "$f"
#   jsign --storetype ESIGNER --storepass "<user>|<password>" --alias <name> \
#         --tsaurl http://timestamp.digicert.com --tsmode RFC3161 "$f"
#   jsign --storetype CERTUMCLOUD --storepass "<email>|<seed>" --alias <name> \
#         --tsaurl http://timestamp.digicert.com --tsmode RFC3161 "$f"
#
# To see whether a file is signed:   osslsigncode verify -in "the file.exe"

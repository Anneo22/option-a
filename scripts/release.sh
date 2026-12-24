#!/bin/bash
# Builds, notarises and packs dist/Option-A.dmg, and dist/option-a: the same program without
# the app around it, which the Raycast extension uses.
# Needs SIGN_IDENTITY (a Developer ID Application certificate) and NOTARY_PROFILE (made
# with `xcrun notarytool store-credentials`).
set -euo pipefail
cd "$(dirname "$0")/.."
: "${SIGN_IDENTITY:?}" "${NOTARY_PROFILE:?}"

work="$(mktemp -d)"
scripts/build-app.sh "$work"
mkdir "$work/dmg"
cp -R "$work/Option A.app" "$work/dmg/"
ln -s /Applications "$work/dmg/Applications"
mkdir -p dist
cp "$work/Option A.app/Contents/MacOS/option-a" dist/option-a
codesign --force --options runtime --timestamp --identifier io.github.anneo22.option-a.cli --sign "$SIGN_IDENTITY" dist/option-a
ditto -c -k dist/option-a "$work/option-a.zip"
xcrun notarytool submit "$work/option-a.zip" --keychain-profile "$NOTARY_PROFILE" --wait
dmg=dist/Option-A.dmg
hdiutil create -quiet -ov -volname "Option A" -srcfolder "$work/dmg" -format UDZO "$dmg"
codesign --timestamp --sign "$SIGN_IDENTITY" "$dmg"
xcrun notarytool submit "$dmg" --keychain-profile "$NOTARY_PROFILE" --wait
xcrun stapler staple "$dmg"
spctl -a -vv -t open --context context:primary-signature "$dmg"
shasum -a 256 dist/option-a

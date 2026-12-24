#!/bin/bash
# Builds "Option A.app" for Apple silicon and Intel into the folder given (default: dist).
# Signs with the identity in SIGN_IDENTITY, or for this Mac only when it is not set.
set -euo pipefail
cd "$(dirname "$0")/.."

out="${1:-dist}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)"
app="$out/Option A.app"
target="${CARGO_TARGET_DIR:-target}"
export MACOSX_DEPLOYMENT_TARGET=13.0

for arch in aarch64 x86_64; do
  cargo build --release --quiet --target "$arch-apple-darwin"
done

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/option-a" "$target"/{aarch64,x86_64}-apple-darwin/release/option-a
swift icon/make-icon.swift "$out"
iconutil -c icns "$out/AppIcon.iconset" -o "$app/Contents/Resources/AppIcon.icns"
sed "s/VERSION/$version/" Info.plist > "$app/Contents/Info.plist"

if [ -n "${SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$app"
else
  codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"
echo "Built $app $version"

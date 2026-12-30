#!/usr/bin/env bash
# Build PDFount for Apple Silicon and pack it as dist/PDFount.dmg.
#
# The app is signed for local use only (no Apple developer account), so macOS asks once before it
# opens a downloaded copy. The README says how to allow it.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

# The version lives in one place: [workspace.package] version in the root Cargo.toml.
VERSION="$(awk '/^\[/ { p = ($0 == "[workspace.package]"); next } p && $1 == "version" { gsub(/[" ]/, "", $3); print $3; exit }' Cargo.toml)"
PDFCRAFT_BUILD_SHA="$(git rev-parse HEAD 2>/dev/null || true)"
PDFCRAFT_BUILD_DATE="$(date -u +%Y-%m-%d)"
export PDFCRAFT_BUILD_SHA PDFCRAFT_BUILD_DATE
# Keep in sync with LSMinimumSystemVersion in Info.plist.in.
export MACOSX_DEPLOYMENT_TARGET=11.0
TARGET=aarch64-apple-darwin
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
cargo build --release --locked --target "$TARGET" -p pdfcraft

STAGE="$ROOT/dist/dmg"
APP="$STAGE/PDFount.app"
rm -rf "$ROOT/dist"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET_DIR/$TARGET/release/pdfount" "$APP/Contents/MacOS/PDFount"
# Only a debugger reads the names of its functions.
strip -x "$APP/Contents/MacOS/PDFount"
cp assets/app-icon/pdfount.icns "$APP/Contents/Resources/PDFount.icns"
cp assets/app-icon/pdfount-document.icns "$APP/Contents/Resources/PDFountDocument.icns"
cp NOTICE LICENSE-MIT LICENSE-APACHE ATTRIBUTION.md "$APP/Contents/Resources/"
cargo xtask models "$APP/Contents/Resources/models"
sed -e "s/@VERSION@/${VERSION%%-*}/g" -e "s/@BUILD_SHA@/$PDFCRAFT_BUILD_SHA/g" packaging/macos/Info.plist.in > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"

codesign --force --sign - --timestamp=none "$APP"
codesign --verify --strict --verbose=2 "$APP"
lipo -archs "$APP/Contents/MacOS/PDFount"
# An Intel Mac can build this app, but not start it.
if [ "$(uname -m)" = arm64 ]; then "$APP/Contents/MacOS/PDFount" --version; fi

ln -s /Applications "$STAGE/Applications"
hdiutil create -volname PDFount -srcfolder "$STAGE" -ov -format UDZO "$ROOT/dist/PDFount.dmg"

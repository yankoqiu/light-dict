#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --release --locked --bin light-dict
app=target/LightDict.app
mkdir -p "$app/Contents/MacOS"
cp packaging/macos/Info.plist "$app/Contents/Info.plist"
cp target/release/light-dict "$app/Contents/MacOS/"
plutil -lint "$app/Contents/Info.plist"
if [ -n "${SIGN_IDENTITY:-}" ]; then
    codesign --force --timestamp --options runtime --sign "$SIGN_IDENTITY" "$app"
    codesign --verify --strict --verbose "$app"
fi

#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --release --locked --bin light-dict
app=target/LightDict.app
icons=target/LightDict.iconset
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/light-dict.png --out "$icons/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size*2))" "$((size*2))" assets/light-dict.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/LightDict.icns"
cp packaging/macos/Info.plist "$app/Contents/Info.plist"
cp target/release/light-dict "$app/Contents/MacOS/"
plutil -lint "$app/Contents/Info.plist"
if [ -n "${SIGN_IDENTITY:-}" ]; then
    codesign --force --timestamp --options runtime --sign "$SIGN_IDENTITY" "$app"
    codesign --verify --strict --verbose "$app"
fi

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
cp assets/providers/LICENSE.txt "$app/Contents/Resources/Provider-Icons-LICENSE.txt"
version=$(cargo pkgid | sed 's/.*[#@]//')
plist=$app/Contents/Info.plist
cp packaging/macos/Info.plist "$plist"
plutil -replace CFBundleShortVersionString -string "$version" "$plist"
plutil -replace CFBundleVersion -string "$version" "$plist"
cp target/release/light-dict "$app/Contents/MacOS/"
plutil -lint "$plist"
if [ -n "${SIGN_IDENTITY:-}" ]; then
    codesign --force --timestamp --options runtime --sign "$SIGN_IDENTITY" "$app"
else
    # Without at least an ad-hoc seal, macOS reports the downloaded app as damaged.
    codesign --force --sign - "$app"
fi
codesign --verify --strict --verbose "$app"

stage=$(mktemp -d)/LightDict
dmg=target/LightDict-$version-macos-$(uname -m).dmg
mkdir "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
# hdiutil sometimes fails with "Resource busy" on GitHub's macOS runners.
tries=1
until hdiutil create -volname LightDict -srcfolder "$stage" -ov -format UDZO "$dmg"; do
    [ "$tries" -lt 5 ] || exit 1
    tries=$((tries + 1))
    sleep 5
done

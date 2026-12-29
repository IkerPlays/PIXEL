#!/usr/bin/env bash
# macos.sh <app> <version> <x64|arm64> <binary> <outdir>
# Produces a DMG and a zipped .app (used by the updater). Ad-hoc signed unless
# APPLE_SIGNING_IDENTITY names a certificate in the keychain.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
. "$here/apps.sh"
app=$1 version=$2 arch=$3 binary=$4 out=$5
mkdir -p "$out"; out=$(cd "$out" && pwd)
label=$(app_label "$app"); name="PIXEL-$label-$version-macOS-$arch"
work=$(mktemp -d)
bundle="$work/PIXEL $label.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
install -m755 "$binary" "$bundle/Contents/MacOS/$app"

iconset="$work/icon.iconset"; mkdir "$iconset"
for size in 16 32 128 256 512; do
  sips -z $size $size "$root/shared/icons/$app-1024.png" --out "$iconset/icon_${size}x$size.png" >/dev/null
  sips -z $((size * 2)) $((size * 2)) "$root/shared/icons/$app-1024.png" --out "$iconset/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$bundle/Contents/Resources/icon.icns"

cat > "$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>PIXEL $label</string>
  <key>CFBundleIdentifier</key><string>studio.iker.pixel.$(echo "$label" | tr 'A-Z' 'a-z')</string>
  <key>CFBundleExecutable</key><string>$app</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version%%-*}</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>
PLIST
codesign --force --deep --sign "${APPLE_SIGNING_IDENTITY:--}" "$bundle"
ditto -c -k --keepParent "$bundle" "$out/$name.app.zip"
mkdir "$work/dmg"; cp -R "$bundle" "$work/dmg/"; ln -s /Applications "$work/dmg/Applications"
# On shared build machines hdiutil now and then finds the volume busy; try again.
for attempt in 1 2 3 4 5; do
  hdiutil create -volname "PIXEL $label" -srcfolder "$work/dmg" -format UDZO -ov "$out/$name.dmg" >/dev/null && break
  [ "$attempt" = 5 ] && { echo "could not create $name.dmg" >&2; exit 1; }
  sleep $((attempt * 3))
done

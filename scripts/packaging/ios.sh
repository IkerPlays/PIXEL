#!/usr/bin/env bash
# ios.sh <app> <version> <binary> <outdir>
# Produces an UNSIGNED IPA. It must be signed with an Apple account before installing.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
. "$here/apps.sh"
app=$1 version=$2 binary=$3 out=$4
mkdir -p "$out"; out=$(cd "$out" && pwd)
label=$(app_label "$app"); work=$(mktemp -d)
bundle="$work/Payload/$app.app"; mkdir -p "$bundle"
install -m755 "$binary" "$bundle/$app"
sips -z 180 180 "$root/shared/icons/$app-square.png" --out "$bundle/AppIcon60x60@3x.png" >/dev/null
cat > "$bundle/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>PIXEL $label</string>
  <key>CFBundleIdentifier</key><string>studio.iker.pixel.$(echo "$label" | tr 'A-Z' 'a-z')</string>
  <key>CFBundleExecutable</key><string>$app</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version%%-*}</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>CFBundleIconFiles</key><array><string>AppIcon60x60</string></array>
  <key>LSRequiresIPhoneOS</key><true/>
  <key>MinimumOSVersion</key><string>14.0</string>
  <key>UILaunchScreen</key><dict/>
  <key>UIFileSharingEnabled</key><true/>
  <key>UISupportedInterfaceOrientations</key><array>
    <string>UIInterfaceOrientationPortrait</string>
    <string>UIInterfaceOrientationLandscapeLeft</string>
    <string>UIInterfaceOrientationLandscapeRight</string>
  </array>
</dict></plist>
PLIST
(cd "$work" && zip -qr "$out/PIXEL-$label-$version-iOS-arm64.ipa" Payload)

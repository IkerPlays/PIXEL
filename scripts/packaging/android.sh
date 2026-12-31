#!/usr/bin/env bash
# android.sh <app> <version> <outdir>
# Builds an installable APK (and an AAB when BUNDLETOOL points to bundletool.jar).
# Needs ANDROID_HOME, ANDROID_NDK_HOME, a JDK and cargo-ndk.
# FFMPEG_ANDROID_DIR (from scripts/build/ffmpeg-android.sh) is needed by Video, Motion, 3D and Hub.
# Signing: ANDROID_KEYSTORE_BASE64, ANDROID_KEYSTORE_PASSWORD, ANDROID_KEY_ALIAS.
# Without them a throwaway debug key is generated: such builds install, but Android
# refuses to update one over another because the signatures differ.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
. "$here/apps.sh"
app=$1 version=$2 out=$3
mkdir -p "$out"; out=$(cd "$out" && pwd)
label=$(app_label "$app"); id=$(echo "$label" | tr 'A-Z' 'a-z'); lib=${app//-/_}
# A Java package segment cannot begin with a digit.
[[ $id == 3d ]] && id=threed
name="PIXEL-$label-$version-Android-arm64"
tools=$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
platform=$(ls -d "$ANDROID_HOME"/platforms/android-* | sort -V | tail -1)/android.jar
work=$(mktemp -d)

(cd "$root" && PIXEL_BUILD_VERSION="$version" cargo ndk -t arm64-v8a -P 26 -o "$work/jni" build --release -p "$app" --lib)
mkdir -p "$work/apk/lib/arm64-v8a" "$work/res/mipmap-xxxhdpi" "$work/classes"
cp "$work"/jni/arm64-v8a/*.so "$work/apk/lib/arm64-v8a/"
[[ -f "$work/apk/lib/arm64-v8a/lib$lib.so" ]] || { echo "lib$lib.so was not built" >&2; exit 1; }
if [[ $app == pixel-video || $app == pixel-motion || $app == pixel-3d || $app == pixel-hub ]]; then
  : "${FFMPEG_ANDROID_DIR:?FFmpeg for Android is required by $app}"
  cp "$FFMPEG_ANDROID_DIR"/lib{ffmpeg,ffprobe}.so "$work/apk/lib/arm64-v8a/"
  mkdir -p "$work/apk/assets"; cp "$FFMPEG_ANDROID_DIR/COPYING.LGPLv2.1" "$work/apk/assets/ffmpeg-license.txt"
fi
cp "$root/shared/icons/$app.png" "$work/res/mipmap-xxxhdpi/icon.png"
# Adaptive icon (Android 8+): the launcher cuts the layers to its own shape.
mkdir -p "$work/res/mipmap-anydpi-v26"
for layer in foreground background; do
  cp "$root/shared/icons/$app-$layer.png" "$work/res/mipmap-xxxhdpi/icon_$layer.png"
done
cat > "$work/res/mipmap-anydpi-v26/icon.xml" <<XML
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@mipmap/icon_background" />
    <foreground android:drawable="@mipmap/icon_foreground" />
</adaptive-icon>
XML
# Only the Hub offers to open files. Android has no type for .pixel, so file managers
# report it as plain binary data.
view=""
if [[ $app == pixel-hub ]]; then
  view='<intent-filter><action android:name="android.intent.action.VIEW" /><category android:name="android.intent.category.DEFAULT" /><data android:scheme="content" android:mimeType="application/octet-stream" /><data android:mimeType="application/x-pixel-project" /></intent-filter>'
fi
# Only the applications that capture the screen ask for what that takes.
permissions="" service=""
if [[ $app == pixel-hub || $app == pixel-recorder || $app == pixel-live ]]; then
  for permission in RECORD_AUDIO CAMERA SYSTEM_ALERT_WINDOW POST_NOTIFICATIONS FOREGROUND_SERVICE \
    FOREGROUND_SERVICE_MEDIA_PROJECTION FOREGROUND_SERVICE_MICROPHONE FOREGROUND_SERVICE_CAMERA; do
    permissions+="<uses-permission android:name=\"android.permission.$permission\" />"
  done
  permissions+='<uses-feature android:name="android.hardware.camera" android:required="false" />'
  permissions+='<uses-feature android:name="android.hardware.microphone" android:required="false" />'
  service='<service android:name="studio.iker.pixel.CaptureService" android:process=":capture" android:exported="false" android:foregroundServiceType="mediaProjection|microphone|camera" />'
fi
sed "s/@ID@/$id/; s/@LABEL@/$label/; s/@LIB@/$lib/; s|@VIEW@|$view|; s#@PERMISSIONS@#$permissions#; s#@SERVICE@#$service#" "$here/android/AndroidManifest.xml" > "$work/AndroidManifest.xml"

javac -nowarn --release 11 -classpath "$platform" -d "$work/classes" "$here"/android/*.java
"$tools/d8" --lib "$platform" --min-api 26 --output "$work/apk" "$work"/classes/studio/iker/pixel/*.class

# Grows with time so that newer builds are always accepted as updates.
code=$(($(date +%s) / 60))
"$tools/aapt2" compile --dir "$work/res" -o "$work/res.zip"
link=(-I "$platform" --manifest "$work/AndroidManifest.xml" "$work/res.zip" --version-code "$code" --version-name "$version")
"$tools/aapt2" link "${link[@]}" -o "$work/base.apk"
(cd "$work/apk" && zip -qr "$work/base.apk" classes.dex lib $(ls -d assets 2>/dev/null))
"$tools/zipalign" -f -p 4 "$work/base.apk" "$work/aligned.apk"

if [[ -n "${ANDROID_KEYSTORE_BASE64:-}" ]]; then
  echo "$ANDROID_KEYSTORE_BASE64" | base64 -d > "$work/key.jks"
  password=$ANDROID_KEYSTORE_PASSWORD alias=${ANDROID_KEY_ALIAS:-pixel}
else
  echo "::warning title=Android signing::No signing key is configured, so this APK cannot update an installed one. See docs/releases."
  password=android alias=androiddebugkey
  keytool -genkeypair -keystore "$work/key.jks" -storepass $password -keypass $password -alias $alias \
    -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug" >/dev/null 2>&1
fi
# No v4 signature file: it is only used for adb incremental installs.
"$tools/apksigner" sign --ks "$work/key.jks" --ks-pass "pass:$password" --ks-key-alias "$alias" \
  --v4-signing-enabled false --out "$out/$name.apk" "$work/aligned.apk"

if [[ -n "${BUNDLETOOL:-}" ]]; then
  "$tools/aapt2" link --proto-format "${link[@]}" -o "$work/proto.apk"
  mkdir "$work/module"; (cd "$work/module" && unzip -q "$work/proto.apk" && mkdir manifest dex &&
    mv AndroidManifest.xml manifest/ && cp "$work/apk/classes.dex" dex/ && cp -r "$work/apk/lib" . && { [[ ! -d "$work/apk/assets" ]] || cp -r "$work/apk/assets" .; } &&
    zip -qr ../module.zip .)
  java -jar "$BUNDLETOOL" build-bundle --modules="$work/module.zip" --output="$out/$name.aab"
  jarsigner -keystore "$work/key.jks" -storepass "$password" "$out/$name.aab" "$alias" >/dev/null
fi

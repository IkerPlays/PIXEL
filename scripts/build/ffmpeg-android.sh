#!/usr/bin/env bash
# ffmpeg-android.sh <outdir>
# Builds the FFmpeg command line tools for Android arm64 (LGPL configuration, no GPL
# parts). PIXEL Video runs them as separate programs; Android only lets an application
# run programs shipped with its native libraries, hence the lib*.so names.
set -euo pipefail
version=7.1.1
checksum=733984395e0dbbe5c046abda2dc49a5544e7e0e1e2366bba849222ae9e3a03b1
out=$(mkdir -p "$1" && cd "$1" && pwd)
toolchain=$(echo "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*)
work=$(mktemp -d)
cd "$work"
curl -fsSL -o ffmpeg.tar.xz "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz"
echo "$checksum  ffmpeg.tar.xz" | sha256sum -c -
tar -xf ffmpeg.tar.xz
cd "ffmpeg-$version"
./configure \
  --target-os=android --arch=aarch64 --cpu=armv8-a --enable-cross-compile \
  --cc="$toolchain/bin/aarch64-linux-android26-clang" \
  --cxx="$toolchain/bin/aarch64-linux-android26-clang++" \
  --ar="$toolchain/bin/llvm-ar" --nm="$toolchain/bin/llvm-nm" \
  --ranlib="$toolchain/bin/llvm-ranlib" --strip="$toolchain/bin/llvm-strip" \
  --enable-pic --enable-static --disable-shared --enable-small \
  --disable-doc --disable-debug --disable-ffplay --disable-network --disable-avdevice \
  --enable-jni --enable-mediacodec --enable-zlib \
  --extra-ldflags="-Wl,-z,max-page-size=16384"
make -j"$(nproc)" ffmpeg ffprobe
for tool in ffmpeg ffprobe; do
  "$toolchain/bin/llvm-strip" -o "$out/lib$tool.so" "$tool"
done
cp COPYING.LGPLv2.1 "$out/"

#!/usr/bin/env bash
# windows.sh <app> <version> <x64|arm64> <binary.exe> <outdir>
# Produces a portable ZIP and a per-user installer (no administrator rights).
# Optional signing: WINDOWS_CERTIFICATE_BASE64 and WINDOWS_CERTIFICATE_PASSWORD.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
. "$here/apps.sh"
app=$1 version=$2 arch=$3 binary=$4 out=$5
mkdir -p "$out"; out=$(cd "$out" && pwd)
label=$(app_label "$app"); name="PIXEL-$label-$version-Windows-$arch"
work=$(mktemp -d)
cp "$binary" "$work/$app.exe"

sign() {
  [[ -n "${WINDOWS_CERTIFICATE_BASE64:-}" ]] || return 0
  echo "$WINDOWS_CERTIFICATE_BASE64" | base64 -d > "$work/cert.pfx"
  signtool=$(ls "/c/Program Files (x86)/Windows Kits/10/bin/"*/x64/signtool.exe | tail -1)
  MSYS_NO_PATHCONV=1 "$signtool" sign /fd SHA256 /f "$(cygpath -w "$work/cert.pfx")" \
    /p "${WINDOWS_CERTIFICATE_PASSWORD:-}" /tr http://timestamp.digicert.com /td SHA256 "$(cygpath -w "$1")"
}
sign "$work/$app.exe"
(cd "$work" && 7z a -tzip -bso0 "$out/$name.zip" "$app.exe")

makensis=$(command -v makensis || echo "/c/Program Files (x86)/NSIS/makensis.exe")
MSYS_NO_PATHCONV=1 "$makensis" -V2 \
  "-DAPP=$app" "-DLABEL=$label" "-DVERSION=$version" \
  "-DBINARY=$(cygpath -w "$work/$app.exe")" \
  "-DICON=$(cygpath -w "$root/shared/icons/$app.ico")" \
  "-DOUTPUT=$(cygpath -w "$out/$name.exe")" \
  "$(cygpath -w "$here/installer.nsi")"
sign "$out/$name.exe"

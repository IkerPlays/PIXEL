#!/usr/bin/env bash
# linux.sh <app> <version> <x64|arm64> <binary> <outdir>
# Produces a portable ZIP, DEB, RPM and AppImage.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
. "$here/apps.sh"
app=$1 version=$2 arch=$3 binary=$(realpath "$4") out=$(mkdir -p "$5" && realpath "$5")
label=$(app_label "$app"); name="PIXEL-$label-$version-Linux-$arch"
work=$(mktemp -d)
case $arch in x64) deb_arch=amd64 rpm_arch=x86_64 ;; arm64) deb_arch=arm64 rpm_arch=aarch64 ;; esac

install -m755 "$binary" "$work/$app"
(cd "$work" && zip -q "$out/$name.zip" "$app")

tree="$work/tree"
install -Dm755 "$binary" "$tree/usr/bin/$app"
install -Dm644 "$root/apps/$app/resources/$app.desktop" "$tree/usr/share/applications/$app.desktop"
install -Dm644 "$root/shared/icons/$app.png" "$tree/usr/share/icons/hicolor/256x256/apps/$app.png"

# The Hub opens every kind of .pixel project.
mime=""
if [[ -f "$root/apps/$app/resources/$app.xml" ]]; then
  install -Dm644 "$root/apps/$app/resources/$app.xml" "$tree/usr/share/mime/packages/$app.xml"
  mime=/usr/share/mime/packages/$app.xml
fi

# Debian orders "~" before the final release, which is what a pre-release needs.
package_version=${version/-/\~}
mkdir -p "$work/deb/DEBIAN"; cp -r "$tree/." "$work/deb/"
cat > "$work/deb/DEBIAN/control" <<CONTROL
Package: $app
Version: $package_version
Architecture: $deb_arch
Maintainer: Iker's Studio
Depends: libc6, libasound2 | libasound2t64, libxkbcommon0, libxkbcommon-x11-0, libegl1, libgl1
Recommends: mesa-vulkan-drivers, xdg-desktop-portal
Section: graphics
Priority: optional
Description: PIXEL $label, part of the PIXEL creative suite
CONTROL
dpkg-deb --root-owner-group --build "$work/deb" "$out/$name.deb" >/dev/null

if command -v rpmbuild >/dev/null; then
  cat > "$work/app.spec" <<SPEC
Name: $app
Version: ${version%%-*}
Release: $(echo "${version#*-}" | tr '-' '.')
Summary: PIXEL $label
License: Apache-2.0
AutoReqProv: no
Requires: alsa-lib, libxkbcommon, libxkbcommon-x11, libglvnd-egl
%define __strip /bin/true
%description
PIXEL $label, part of the PIXEL creative suite.
%install
cp -a $tree/. %{buildroot}/
%files
/usr/bin/$app
/usr/share/applications/$app.desktop
/usr/share/icons/hicolor/256x256/apps/$app.png
$mime
SPEC
  rpmbuild --quiet -bb --target "$rpm_arch" --define "_topdir $work/rpm" "$work/app.spec"
  cp "$work"/rpm/RPMS/*/*.rpm "$out/$name.rpm"
else
  echo "rpmbuild not found: RPM skipped" >&2
fi

if [[ -n "${APPIMAGETOOL:-}" ]]; then
  dir="$work/$app.AppDir"; cp -r "$tree" "$dir"
  cp "$root/apps/$app/resources/$app.desktop" "$root/shared/icons/$app.png" "$dir/"
  ln -s "usr/bin/$app" "$dir/AppRun"
  ARCH=$rpm_arch "$APPIMAGETOOL" --appimage-extract-and-run "$dir" "$out/$name.AppImage" >/dev/null
else
  echo "APPIMAGETOOL not set: AppImage skipped" >&2
fi

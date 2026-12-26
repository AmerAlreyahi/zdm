#!/bin/bash
# Makes the AppImage and the .deb from zdm-desktop and zdm in target/release. Usage: packaging/linux/build.sh <version> [folder]
set -euo pipefail
version=$1; out=$(realpath -m "${2:-dist}"); here=$(dirname "$(readlink -f "$0")"); root=$here/../..
id=io.github.ameralreyahi.zdm; work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; mkdir -p "$out"

# Of everything that is built in.
python3 -X utf8 "$root/packaging/notices.py" "$work/NOTICES.txt"

files() { # <folder>: everything as it lies in an installed system
  install -Dm755 "$root/target/release/zdm-desktop" "$1/usr/bin/zdm-desktop"
  install -Dm755 "$root/target/release/zdm" "$1/usr/bin/zdm"
  install -Dm644 "$here/$id.desktop" "$1/usr/share/applications/$id.desktop"
  install -Dm644 "$root/assets/icons/zdm.png" "$1/usr/share/icons/hicolor/256x256/apps/$id.png"
  install -Dm644 "$root/assets/logo.svg" "$1/usr/share/icons/hicolor/scalable/apps/$id.svg"
  install -Dm644 "$root/LICENSE" "$1/usr/share/doc/zdm/copyright"
  install -Dm644 "$work/NOTICES.txt" "$1/usr/share/doc/zdm/NOTICES.txt"
}

deb=$work/deb; files "$deb"; mkdir -p "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" <<EOF
Package: zdm
Version: $version
Architecture: amd64
Maintainer: Amer Alreyahi <80674857+AmerAlreyahi@users.noreply.github.com>
Homepage: https://github.com/AmerAlreyahi/zdm
Section: net
Priority: optional
Depends: libc6 (>= 2.35), libgcc-s1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libxcursor1, libxi6, libxrandr2, xdg-utils
Recommends: libvulkan1, xdg-desktop-portal
Description: Zero Download Manager
 Downloads big files in several parts at once, goes on after a break,
 and checks that they arrived whole.
EOF
dpkg-deb --root-owner-group --build "$deb" "$out/zdm_${version}_amd64.deb" >/dev/null

app=$work/app; files "$app"
cp "$here/$id.desktop" "$app/"; cp "$root/assets/icons/zdm.png" "$app/$id.png"; ln -s "$id.png" "$app/.DirIcon"
# Opened while ZDM runs, and missing on some systems. The rest every desktop has.
mkdir -p "$app/usr/lib"
for lib in libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
  from=$(ldconfig -p | awk -v l="$lib" '$1 == l && /x86-64/ { print $NF; exit }')
  [ -n "$from" ] || { echo "$lib is missing here" >&2; exit 1; }
  cp -L "$from" "$app/usr/lib/$lib"
  own=$(dpkg -S "$(readlink -f "$from")" 2>/dev/null || dpkg -S "$from"); own=${own%%:*}
  install -Dm644 "/usr/share/doc/$own/copyright" "$app/usr/share/doc/$own/copyright"
done
cat > "$app/AppRun" <<'EOF'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
# Only as a last resort: the libraries of the system come first.
PATH="$PATH:/usr/sbin:/sbin" ldconfig -p 2>/dev/null | grep -q libxkbcommon-x11.so.0 || export LD_LIBRARY_PATH="$here/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$here/usr/bin/zdm-desktop" "$@"
EOF
chmod +x "$app/AppRun"
tool=${APPIMAGETOOL:-$work/appimagetool}
if [ ! -x "$tool" ]; then
  curl -fsSL -o "$tool" https://github.com/AppImage/appimagetool/releases/download/1.9.0/appimagetool-x86_64.AppImage
  echo "46fdd785094c7f6e545b61afcfb0f3d98d8eab243f644b4b17698c01d06083d1  $tool" | sha256sum --check --quiet
  chmod +x "$tool"
fi
ARCH=x86_64 "$tool" --appimage-extract-and-run --no-appstream "$app" "$out/ZDM-$version-x86_64.AppImage" >"$work/log" 2>&1 || { cat "$work/log" >&2; exit 1; }
ls -l "$out" | awk 'NR > 1 { print $5, $9 }'

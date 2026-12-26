#!/bin/bash
# Makes ZDM.app for both kinds of Mac, as a disk image to install and an archive for updates.
# Usage: packaging/macos/build.sh <version> [folder], after building both targets.
set -euo pipefail
version=$1; out=${2:-dist}; root=$(cd "$(dirname "$0")/../.." && pwd); mkdir -p "$out"; out=$(cd "$out" && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
icons=$work/zdm.iconset; mkdir "$icons"
for s in 16 32 128 256; do sips -z $s $s "$root/assets/icons/zdm.png" --out "$icons/icon_${s}x$s.png" >/dev/null; done
iconutil -c icns "$icons" -o "$work/zdm.icns"
python3 -X utf8 "$root/packaging/notices.py" "$work/NOTICES.txt"
for arch in aarch64 x86_64; do
  app="$work/$arch/Zero Download Manager.app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$root/target/$arch-apple-darwin/release/zdm-desktop" "$root/target/$arch-apple-darwin/release/zdm" "$app/Contents/MacOS/"
  cp "$work/zdm.icns" "$root/LICENSE" "$work/NOTICES.txt" "$app/Contents/Resources/"
  cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.github.ameralreyahi.zdm</string>
<key>CFBundleName</key><string>ZDM</string>
<key>CFBundleDisplayName</key><string>Zero Download Manager</string>
<key>CFBundleExecutable</key><string>zdm-desktop</string>
<key>CFBundleIconFile</key><string>zdm</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
  # Not Apple's signature, only the one without which newer Macs start nothing.
  codesign --force --sign - "$app/Contents/MacOS/zdm"
  codesign --force --sign - "$app"
  tar -czf "$out/ZDM-$version-macos-$arch.tar.gz" -C "$work/$arch" "Zero Download Manager.app"
  ln -s /Applications "$work/$arch/Applications"
  hdiutil create -quiet -volname "Zero Download Manager" -srcfolder "$work/$arch" -format UDZO "$out/ZDM-$version-macos-$arch.dmg"
done
ls -l "$out" | awk 'NR > 1 { print $5, $9 }'

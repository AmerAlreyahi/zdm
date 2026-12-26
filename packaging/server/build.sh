#!/bin/bash
# Makes the .deb of ZDM Server from target/release. Usage: packaging/server/build.sh <version> [folder]
set -euo pipefail
version=$1; out=$(realpath -m "${2:-dist}"); here=$(dirname "$(readlink -f "$0")"); root=$here/../..
work=$(mktemp -d); trap 'rm -rf "${work:?}"' EXIT; mkdir -p "$out"; deb=$work/deb
arch=$(dpkg --print-architecture)
install -Dm755 "$root/target/release/zdm-server" "$deb/usr/bin/zdm-server"
install -Dm644 "$here/zdm-server.service" "$deb/lib/systemd/system/zdm-server.service"
install -Dm644 "$here/default" "$deb/etc/default/zdm-server"
install -Dm644 "$root/LICENSE" "$deb/usr/share/doc/zdm-server/copyright"
python3 -X utf8 "$root/packaging/notices.py" "$work/NOTICES.txt"
install -Dm644 "$work/NOTICES.txt" "$deb/usr/share/doc/zdm-server/NOTICES.txt"
install -Dm644 "$root/docs/SERVER.md" "$deb/usr/share/doc/zdm-server/SERVER.md"
mkdir -p "$deb/DEBIAN"; echo /etc/default/zdm-server > "$deb/DEBIAN/conffiles"
cat > "$deb/DEBIAN/control" <<EOF
Package: zdm-server
Version: $version
Architecture: $arch
Maintainer: Amer Alreyahi <80674857+AmerAlreyahi@users.noreply.github.com>
Homepage: https://github.com/AmerAlreyahi/zdm
Section: net
Priority: optional
Depends: libc6 (>= 2.35), libgcc-s1, adduser, ca-certificates
Description: ZDM Server, folders for several people
 One place for files on a server of your own: each person sees only the
 folders they were given, from ZDM or FileZilla. It also downloads by itself
 while your computer is off.
EOF
cat > "$deb/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = configure ]; then
  adduser --system --group --quiet --home /var/lib/zdm-server --no-create-home zdm-server
  if [ -d /run/systemd/system ]; then
    systemctl daemon-reload
    # An update starts it again only if somebody hasn't switched it off.
    if [ -z "$2" ]; then systemctl enable --now zdm-server.service
    else systemctl try-restart zdm-server.service; fi
  fi
  if [ -z "$2" ]; then echo "ZDM Server runs. To open its page: sudo zdm-server page"; fi
fi
EOF
cat > "$deb/DEBIAN/prerm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = remove ] && [ -d /run/systemd/system ]; then systemctl disable --now zdm-server.service || true; fi
EOF
cat > "$deb/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ -d /run/systemd/system ]; then systemctl daemon-reload || true; fi
# Only its own things: people, keys and the log. Shared folders are never touched.
if [ "$1" = purge ]; then rm -rf /var/lib/zdm-server; fi
EOF
chmod 755 "$deb/DEBIAN/postinst" "$deb/DEBIAN/prerm" "$deb/DEBIAN/postrm"
dpkg-deb --root-owner-group --build "$deb" "$out/zdm-server_${version}_$arch.deb" >/dev/null
ls -l "$out/zdm-server_${version}_$arch.deb" | awk '{ print $5, $9 }'

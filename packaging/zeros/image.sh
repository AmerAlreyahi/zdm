#!/bin/bash
# Puts what the image needs in one folder: the program of each .deb. Usage: packaging/zeros/image.sh <folder> <file.deb>…
set -euo pipefail
out=$(realpath -m "$1"); shift; here=$(dirname "$(readlink -f "$0")")
mkdir -p "$out"; cp "$here/Dockerfile" "$here/../../LICENSE" "$out/"
for deb in "$@"; do
  arch=$(dpkg-deb -f "$deb" Architecture); work=$(mktemp -d)
  dpkg-deb -x "$deb" "$work"; install -Dm755 "$work/usr/bin/zdm-server" "$out/$arch/zdm-server"; cp "$work/usr/share/doc/zdm-server/NOTICES.txt" "$out/"; rm -r "${work:?}"
done

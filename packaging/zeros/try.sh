#!/bin/bash
# Starts the image as ZerOS would and uses it. Everything lies in a folder of its own and is taken away again.
# Usage: packaging/zeros/try.sh <image>
set -euo pipefail
image=$1; here=$(dirname "$(readlink -f "$0")"); work=$(mktemp -d); name=zdm-server-try-$$
compose() { docker compose -p "$name" -f "$work/docker-compose.yml" "$@"; }
trap 'code=$?; [ $code = 0 ] || compose logs || true; compose down -v >/dev/null 2>&1 || true; sudo rm -rf "${work:?}"; exit $code' EXIT
refused() { if "$@" >/dev/null 2>&1; then echo "This should have been refused: $*" >&2; exit 1; fi; }
page() { curl --fail-with-body -sS -H "x-zdm-key: $key" -H 'content-type: application/json' "http://127.0.0.1:7420/api/$1" ${2:+-d "$2"}; }
sudo install -d -o 1000 -g 1000 "$work/AppData/zdm-server" "$work/Downloads" "$work/Media"
sed -e "s|/DATA/|$work/|; s|image: .*|image: $image|; s|container_name: .*|container_name: $name|" "$here/docker-compose.yml" > "$work/docker-compose.yml"
compose up -d
for _ in $(seq 50); do curl -fsS -o /dev/null http://127.0.0.1:7420/ 2>/dev/null && break; sleep .2; done
key=$(compose exec -T zdm-server /usr/bin/zdm-server page | sed -n 's/^The key of the page: //p'); [ ${#key} -ge 32 ]
[ "$(sudo cat "$work/AppData/zdm-server/page_key")" = "$key" ]; refused grep -q "$key" <(compose logs)
refused curl -fsS http://127.0.0.1:7420/api/all
# The page isn't on the network.
refused curl -fsS -m 3 "http://$(hostname -I | awk '{ print $1 }'):7420/"
page do '{"what":"add-person","name":"Amer","login":"amer","rights":[]}'
page do '{"what":"share","name":"Media","path":"/shares/Media"}'
refused page do '{"what":"share","name":"Own","path":"/data"}'
page do '{"what":"download","links":"https://raw.githubusercontent.com/AmerAlreyahi/zdm/main/LICENSE","folder":2,"inside":"","tonight":false}'
for _ in $(seq 100); do [ -e "$work/Media/LICENSE" ] && break; sleep .2; done
[ "$(stat -c %u "$work/Media/LICENSE")" = 1000 ]
code=$(page do '{"what":"invite","person":1}' | python3 -c 'import json,sys; print(json.load(sys.stdin)["code"])')
ssh-keygen -q -t ed25519 -N '' -f "$work/key"; echo 'ls /Media' > "$work/orders"
sftp -F none -i "$work/key" -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile="$work/known" -P 7422 -b "$work/orders" "${code%%@*}@127.0.0.1" | grep LICENSE
compose restart; sleep 2; page all | grep -q '"Media"'
echo "== all good: $(docker image inspect "$image" --format '{{.Size}}' | awk '{ printf "%.0f MB", $1 / 1e6 }')"

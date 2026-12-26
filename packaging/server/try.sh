#!/bin/bash
# Installs the .deb for real and uses it. Only for a computer that is thrown away afterwards, as in the build: it needs root,
# makes a user and a service, and deletes them again. Usage: sudo packaging/server/try.sh <file.deb>
set -euo pipefail
[ "${CI:-}" = true ] || { echo "Only for a computer that is thrown away afterwards (CI=true)." >&2; exit 1; }
say() { echo "== $*"; }
# `!` before a command doesn't end the script when the command works after all.
refused() { if "$@" >/dev/null 2>&1; then echo "This should have been refused: $*" >&2; exit 1; fi; }
page() { curl --fail-with-body -sS -H "x-zdm-key: $key" -H 'content-type: application/json' "http://127.0.0.1:7420/api/$1" ${2:+-d "$2"}; }
field() { python3 -c "import json,sys; print(json.load(sys.stdin)$1)"; }
wait_for() { for _ in $(seq 50); do curl -fsS -o /dev/null http://127.0.0.1:7420/ 2>/dev/null && return; sleep .2; done; journalctl -u zdm-server --no-pager | tail -30; exit 1; }

apt-get install -y "$(realpath "$1")" >/dev/null
[ -s /usr/share/doc/zdm-server/NOTICES.txt ]
trap 'journalctl -u zdm-server --no-pager | tail -30' ERR
wait_for; systemctl is-active zdm-server; systemd-analyze security zdm-server --no-pager | tail -1
address=$(zdm-server page); key=${address#*#}
[ "$(stat -c %a-%U /var/lib/zdm-server)" = 700-zdm-server ]
say "the owner, a folder it may use, and one it may not"
page do '{"what":"add-person","name":"Amer","login":"amer","rights":[]}'
install -d -o zdm-server -g zdm-server /srv/films; install -d -m 700 /srv/closed
folder=$(page do '{"what":"share","name":"Films","path":"/srv/films"}' | field '["id"]')
refused page do '{"what":"share","name":"Closed","path":"/srv/closed"}'
refused page do '{"what":"share","name":"Etc","path":"/etc"}'
say "somebody with an invitation"
sara=$(page do "{\"what\":\"add-person\",\"name\":\"Sara\",\"login\":\"sara\",\"rights\":[[$folder,\"write\"]]}" | field '["id"]')
code=$(page do "{\"what\":\"invite\",\"person\":$sara}" | field '["code"]')
work=$(mktemp -d); ssh-keygen -q -t ed25519 -N '' -f "$work/key"; echo hello > "$work/hello.txt"
printf 'put %s /Films/hello.txt\nls /Films\n' "$work/hello.txt" > "$work/orders"
files() { sftp -F none -i "$work/key" -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile="$work/known" -P 7422 -b "$work/orders" "$1@127.0.0.1"; }
files "${code%%@*}"
refused files "${code%%@*}"
[ "$(cat /srv/films/hello.txt)" = hello ]; [ "$(stat -c %U /srv/films/hello.txt)" = zdm-server ]
say "a download by itself"
page do "{\"what\":\"download\",\"links\":\"https://raw.githubusercontent.com/AmerAlreyahi/zdm/main/LICENSE\",\"folder\":$folder,\"inside\":\"\",\"tonight\":false}"
for _ in $(seq 100); do [ -e /srv/films/LICENSE ] && break; sleep .2; done; cmp /srv/films/LICENSE LICENSE
say "a new key for the page, and an update"
zdm-server new-key; systemctl restart zdm-server; wait_for
refused page all; address=$(zdm-server page); key=${address#*#}; page all >/dev/null
apt-get install -y --reinstall "$(realpath "$1")" >/dev/null; wait_for
[ "$(page all | field '["people"].__len__()')" = 2 ]
say "removed: people are kept until purge, files always"
apt-get remove -y zdm-server >/dev/null; [ -s /var/lib/zdm-server/people.json ]; refused systemctl is-active zdm-server
apt-get purge -y zdm-server >/dev/null; [ ! -e /var/lib/zdm-server ]; [ -s /srv/films/hello.txt ]
say "all good"

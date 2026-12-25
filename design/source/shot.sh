#!/bin/bash
# shot.sh name... : render boards to PNG, 4 at a time
cd "$(dirname "$0")"; mkdir -p ../shots; cp dc.js ../canvas/project/support.js
HS=$(ls -d ~/.cache/ms-playwright/chromium_headless_shell-*/*/chrome-headless-shell | head -1)
printf '%s\n' "$@" | xargs -P12 -I{} bash -c 'read w h < <(python3 -c "import json;b=json.load(open(\"../canvas/project/canvas.json\"))[\"boards\"][\"{}.dc.html\"];print(b[\"w\"],b[\"h\"])"); timeout 40 '"$HS"' --no-sandbox --hide-scrollbars --allow-file-access-from-files --user-data-dir=$(mktemp -d ../shots/prof.XXXX) --window-size=$w,$h --virtual-time-budget=2500 --screenshot=$PWD/../shots/{}.png file://$PWD/../canvas/project/{}.dc.html 2>&1 | grep -E "HOLE|Error" ; true'
rm -rf ../shots/prof.*; rm ../canvas/project/support.js

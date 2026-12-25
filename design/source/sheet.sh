#!/bin/bash
# sheet.sh out cols width height names...
cd "$(dirname "$0")"; o=$1;c=$2;w=$3;h=$4;shift 4
{ echo "<body style='margin:0;background:#555;columns:$c;column-gap:10px'>"; for n in "$@"; do echo "<img src='../shots/$n.png' style='width:100%;display:block;margin-bottom:10px;break-inside:avoid'>"; done; } > sheet_$o.html
HS=$(ls -d ~/.cache/ms-playwright/chromium_headless_shell-*/*/chrome-headless-shell | head -1)
$HS --no-sandbox --hide-scrollbars --allow-file-access-from-files --window-size=$w,$h --screenshot=../shots/_$o.png file://$PWD/sheet_$o.html 2>/dev/null

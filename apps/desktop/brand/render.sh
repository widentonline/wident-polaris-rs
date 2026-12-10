#!/bin/sh
# Renders an SVG of this folder to a transparent PNG with headless Chrome: render.sh icon 1024
set -e
here=$(cd "$(dirname "$0")" && pwd)
name=$1; size=$2; out=${3:-$here/$name.png}
page=$(mktemp -d)/page.html
printf '<!doctype html><style>html,body{margin:0;background:transparent}img{display:block;width:%spx;height:%spx}</style><img src="file://%s/%s.svg">' "$size" "$size" "$here" "$name" > "$page"
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new --disable-gpu --hide-scrollbars \
  --user-data-dir="$(mktemp -d)" --default-background-color=00000000 --allow-file-access-from-files \
  --window-size="$size,$size" --screenshot="$out" "file://$page" 2>/dev/null

#!/usr/bin/env bash
# Print a path to the current track cover. ketai publishes it as MPRIS
# artUrl (the folder image or a copy of the embedded art); ffmpeg is only a
# fallback for players that do not, and draws the paused variant.
cache="${XDG_CACHE_HOME:-$HOME/.cache}/waybar-media"
mkdir -p "$cache"
paused() {
  # Overlay a pause symbol on a darkened copy so it stays visible on any cover.
  # Keyed by content: players reuse cover file names for other tracks.
  local src="$1" dst="${cache}/paused-$(md5sum < "$1" | cut -c1-16).png"
  [ -s "$dst" ] || ffmpeg -loglevel error -y -i "$src" -vf "scale=64:64,eq=brightness=-0.35,\
drawbox=x=19:y=15:w=10:h=34:color=black@0.8:t=fill,drawbox=x=35:y=15:w=10:h=34:color=black@0.8:t=fill,\
drawbox=x=21:y=17:w=6:h=30:color=white:t=fill,drawbox=x=37:y=17:w=6:h=30:color=white:t=fill" "$dst" 2>/dev/null
  [ -s "$dst" ] && echo "$dst" || echo "$src"
}
show() {
  if [ "$(playerctl -p ketai,%any status 2>/dev/null)" = "Paused" ]; then paused "$1"; else echo "$1"; fi
}
art=$(playerctl -p ketai,%any metadata mpris:artUrl 2>/dev/null)
if [[ "$art" == file://* ]]; then
  show "$(python3 -c 'import sys,urllib.parse;print(urllib.parse.unquote(sys.argv[1][7:]))' "$art")"; exit 0
fi
url=$(playerctl -p ketai,%any metadata xesam:url 2>/dev/null)
[[ "$url" == file://* ]] || { echo; exit 0; }
file=$(python3 -c 'import sys,urllib.parse;print(urllib.parse.unquote(sys.argv[1][7:]))' "$url")
out="$cache/$(printf '%s' "$file" | md5sum | cut -c1-16).jpg"
[ -s "$out" ] || ffmpeg -loglevel error -y -i "$file" -an -frames:v 1 -vf scale=64:64 "$out" 2>/dev/null
[ -s "$out" ] && show "$out" || echo

#!/usr/bin/env bash
# Print the current track as "artist - title", scrolling when longer than WIDTH.
WIDTH=24
status=$(playerctl -p ketai,%any status 2>/dev/null)
[ -z "$status" ] || [ "$status" = "Stopped" ] && { echo; exit 0; }
text=$(playerctl -p ketai,%any metadata --format '{{artist}} - {{title}}' 2>/dev/null)
if [ "${#text}" -gt "$WIDTH" ]; then
  loop="$text   ·   "
  i=$(( $(date +%s) % ${#loop} ))
  text="${loop:i}${loop}"
  text="${text:0:WIDTH}"
fi
text=${text//&/&amp;}; text=${text//</&lt;}; text=${text//>/&gt;}
text=$(printf "%-${WIDTH}s" "$text")
echo "$text"

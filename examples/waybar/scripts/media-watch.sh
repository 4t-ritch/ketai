#!/usr/bin/env bash
# Refresh the media modules as soon as the player status, track or cover
# changes.
playerctl -p ketai,%any --follow metadata --format '{{status}} {{title}} {{mpris:artUrl}}' 2>/dev/null |
  while read -r _; do pkill -RTMIN+8 -x waybar; done

**English** | [Espanol](README.es.md)

# Waybar

A simple "now playing" block for [Waybar](https://github.com/Alexays/Waybar):
the cover and `artist - title` of the current track, read from ketai through
MPRIS with `playerctl`.

- Long names scroll horizontally inside a fixed width (24 characters).
- When paused, the cover is darkened and a pause symbol is drawn over it,
  visible on light and dark covers.
- Clicking the cover or the name toggles play/pause.
- The block refreshes as soon as ketai changes status or track.

Requirements: `playerctl`, `ffmpeg` and a monospace font.

The cover comes from ketai itself: it publishes it over MPRIS as
`mpris:artUrl`, both the image in the song's folder (`cover.jpg`,
`folder.png`...) and the art embedded in the audio. `ffmpeg` only draws the
paused variant, and reads the embedded art for other players that do not
publish `mpris:artUrl`.

| File | What it is for |
|---|---|
| `config.jsonc` | Module definitions to paste into your Waybar config |
| `style.css` | Spacing between the cover and the name |
| `scripts/media-title.sh` | Prints the name, scrolling when it is long |
| `scripts/media-cover.sh` | Prints the cover path (`mpris:artUrl`, or embedded art via `ffmpeg`), with the paused variant |
| `scripts/media-watch.sh` | Follows ketai and signals Waybar (`RTMIN+8`) when the status, track or cover changes |
| `scripts/media-prev.sh` | Restarts the track, or goes to the previous one in its first 3 seconds |
| `hyprland.conf` | Optional `SUPER+[` / `SUPER+]` shortcuts for Hyprland |

## Install

```sh
mkdir -p ~/.config/waybar/scripts
cp scripts/*.sh ~/.config/waybar/scripts/
chmod +x ~/.config/waybar/scripts/media-*.sh
```

Then paste `config.jsonc` into your bar, append `style.css` to your Waybar
style and reload Waybar (`pkill -SIGUSR2 waybar`).

`-p ketai,%any` prefers ketai and falls back to any other MPRIS player.
Covers are cached in `~/.cache/waybar-media`. To change the width, edit
`WIDTH` in `media-title.sh`.

**English** | [Espanol](es/sync.md)

# Sync with the phone

ketai can copy the music you choose on the PC to ketai on your phone: the
songs, their lyrics (with romanization and translations) and your
playlists. It also works the other way: songs and playlist changes made on
the phone can go back to the PC.

## What you need

- ketai on the phone, with its shared folder `ketai/` chosen (next to
  Music and Download).
- For Wi-Fi: the PC and the phone on the same network.
- For USB: `adb` (Android platform-tools) and USB debugging turned on.

## 1. Choose what to send

In the TUI press `Y` (or `Ctrl+P` -> *Sincronizar con el telefono*). You see
your library folders and your playlists:

| Key | Does |
|---|---|
| `Space` (or a click) | mark or unmark |
| `Enter` | save the choice |
| arrows, `j` `k`, wheel, `PgUp` `PgDn`, `Home` `End` | move through the list |

The choice is remembered, and `ketai sync` uses the same one. Folders are
not turned into playlists: on the phone they show up under *Folders*, and
your playlists stay playlists.

## 2a. Send over Wi-Fi (QR code)

In the same screen press `p`, or run `ketai sync` in a terminal. A QR code
appears. On the phone open ketai -> *Folders* -> *Sync from PC* and scan it.

- While the phone downloads, the TUI (and `ketai sync`) show "Phone
  connected" and how many songs and MB went.
- Only what the phone does not have yet is downloaded.
- The window closes by itself after 10 minutes without activity
  (`ketai sync --minutes 30` for longer); it never closes while the phone
  is downloading, however big the sync is. `u` in the TUI, `Enter` or `Ctrl+C` in `ketai sync` close it
  before. `Esc` only closes the TUI screen: the window stays open, and any
  client sees the same progress.

## 2b. Send over USB

```sh
ketai sync --usb
```

It copies the same choice with `adb`. With more than one device connected,
choose one with `--serial <device>` (`adb devices` lists them).

## What ends up on the phone

Everything goes to the phone's `ketai/` folder:

| Folder | Contents |
|---|---|
| `music/` | the songs |
| `lyrics/` | the lyrics, one per song |
| `playlists/` | your playlists (`.m3u8`) |
| `.ketai/manifest.json` | what was sent, to send only what is new next time |

- **Repeated songs are sent once.** If the same file is in several
  folders, the phone keeps one copy and shows it in each of those folders.
  Two different files with the same name are both kept (the second gets the
  start of its fingerprint in the name), so no song is lost.
- **Playlists are joined, not replaced.** If a playlist you send already
  exists on the phone (for example `Favoritos`), both are joined without
  repeating songs. `[sync] playlist_priority` decides whose order comes
  first; by default the phone's.
- **Favorites always travel**, even if you did not mark them, but only with
  the songs being sent: a favorite from a folder you did not choose is not
  sent.
- **Groups and playlist images travel too.** The phone gets the PC's
  groups, which group each sent playlist is in, its image, and what you
  renamed or deleted on the PC. What you changed on the phone since the last
  sync stays as it is.
- **Nothing is deleted from the phone's music.** Unmarking a folder stops
  sending it; what is already on the phone stays.

## Send from the phone to the PC

On the phone's sync screen choose the direction before scanning:
*PC to phone*, *Phone to PC* or *Both ways*. The PC side is the same Wi-Fi
window (`p` in the TUI or `ketai sync`).

- **Songs** that only exist on the phone go to `~/ketai/mobile/` on the PC,
  a library folder ketai always reads, so they show up in the library right
  away. A song the PC already has (same file, or the same audio packed
  again) is not sent, even if that folder was never synced. A cut upload
  resumes where it stopped next time.
- **Playlists, groups and images** are joined in both directions: what you
  created, renamed, regrouped or deleted on either side ends up the same on
  both. Songs of a playlist the PC does not have are left out of it.
- **Favorites** marked on the phone are added to the PC favorites. They are
  only added: removing a favorite on the phone does not remove it on the PC.
- **Conflicts.** If the same playlist or group changed on both sides since
  the last sync, the phone lists each one with the most recent version
  marked. Pick *PC* or *Phone* for each and press *Apply*, or *Stop sync*:
  then nothing changes on either side.
- **Nothing is overwritten or deleted** on the PC's disk: a received song
  is always a new file.

## Settings

In `~/.config/ketai/config.toml` ([config.md](config.md#sync)):

```toml
[sync]
playlist_priority = "phone"   # or "pc"
port = 47800                  # Wi-Fi port; 0 = any free one
```

## Security

- The Wi-Fi window serves only what you chose, never other files. It only
  writes songs into `~/ketai/mobile/` and playlist images, after checking
  that each one arrived complete and unchanged.
- It answers only devices on your local network, and only with the key in
  the QR code. The first phone that uses it keeps the window: another device
  is refused even with the key.
- It is plain HTTP on your local network. On a network you do not trust (a
  cafe, a hotel), use `ketai sync --usb`.

## Firewall

The Wi-Fi window uses port `47800`. If the phone cannot connect and you
have a firewall, allow it once:

```sh
sudo ufw allow 47800/tcp
# or, with firewalld:
sudo firewall-cmd --permanent --add-port=47800/tcp && sudo firewall-cmd --reload
```

## Problems

| What you see | What to do |
|---|---|
| `nothing selected` | mark folders or playlists with `Y` and save with `Enter` |
| `no local network address` | connect the PC to Wi-Fi or Ethernet |
| `port 47800 is in use` | another program uses it: change `[sync] port` |
| The phone does not connect | same Wi-Fi network? firewall? (see above) |
| `The PC refused the connection` on the phone | the window closed or another device took it: show a new code (`p`) and scan again |
| `the playlists changed during the sync: sync again` on the phone | something changed while you chose the conflicts: sync again |
| `adb: ...` with `--usb` | install platform-tools, turn on USB debugging and accept the prompt on the phone |

The details for programs (methods and events) are in
[protocol.md](protocol.md#phone-sync).

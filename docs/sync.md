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
- A client that drives the sync, for example the official terminal client
  (distributed separately as a prebuilt binary), or your own program using
  the protocol.
- For USB: a client that supports it, `adb` (Android platform-tools) and USB
  debugging turned on.

## 1. Choose what to send

From a client, choose library folders and playlists. The daemon keeps the
choice (`sync.options` lists what can be chosen, `sync.select` saves it), so
every client and every sync use the same one. Folders are not turned into
playlists: on the phone they show up under *Folders*, and your playlists
stay playlists.

## 2a. Send over Wi-Fi (QR code)

From a client, open a pairing window (`sync.pair`). The daemon starts a
small HTTP server on your local network and the client shows a QR code with
its address and a one-time key. On the phone open ketai -> *Folders* ->
*Sync from PC* and scan it.

- While the phone downloads, every client sees "Phone connected" and how
  many songs and MB went (`sync.pairing`, event `sync.changed`).
- Only what the phone does not have yet is downloaded.
- The window closes by itself after 10 minutes without activity (`minutes`
  in `sync.pair`, up to 60); it never closes while the phone is
  downloading, however big the sync is. A client can close it before
  (`sync.unpair`). The window belongs to the daemon, not to the client that
  opened it: closing that client leaves it open.

## 2b. Send over USB

A client can copy the same choice with `adb` instead of Wi-Fi: it asks the
daemon for the plan (`sync.plan`: the manifest and the files to copy) and
pushes them to the phone's `ketai/` folder.

## What ends up on the phone

Everything goes to the phone's `ketai/` folder:

| Folder | Contents |
|---|---|
| `music/` | the songs, each in the same relative folder it has on the PC (`music/kpop/ballads/song.ogg`) |
| `lyrics/` | the lyrics, one per song |
| `playlists/` | your playlists (`.m3u8`) |
| `.ketai/manifest.json` | what was sent, to send only what is new next time |

- **Real folders.** The manifest (version 2) has one entry per file, with its
  relative path `<folder>/<file name>`; the phone stores each file at that
  path inside `music/`. The same song in two folders is two entries with the
  same hash and different paths, and its lyrics are shared. Folder and file names
  are cleaned for the phone (empty, `.` and `..` folder parts are dropped,
  `\ : * ? " < > |` become `_`, and a leading `.` becomes `_` so the phone
  does not hide the file). Two different files with the same name in
  the same folder are both kept (the second gets the start of its
  fingerprint in the name), so no song is lost.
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
window, opened from a client.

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
- **Play history** is joined too: the PC records what it plays (in
  `~/.local/share/ketai/history.db`) and, at the end of every sync, the phone
  and the PC swap the plays the other one lacks. Repeating it never
  duplicates anything, and a failure here never fails the file sync.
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
  cafe, a hotel), sync over USB.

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
| `nothing selected` | choose folders or playlists from a client first |
| `no local network address` | connect the PC to Wi-Fi or Ethernet |
| `port 47800 is in use` | another program uses it: change `[sync] port` |
| The phone does not connect | same Wi-Fi network? firewall? (see above) |
| `The PC refused the connection` on the phone | the window closed or another device took it: open a new window from a client and scan again |
| `the playlists changed during the sync: sync again` on the phone | something changed while you chose the conflicts: sync again |
| `adb: ...` over USB | install platform-tools, turn on USB debugging and accept the prompt on the phone |

The details for programs (methods and events) are in
[protocol.md](protocol.md#phone-sync).

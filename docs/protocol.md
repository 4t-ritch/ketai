**English** | [Espanol](es/protocol.md)

# ketai IPC protocol - v1 (draft)

This document is the contract between `ketaid` (the daemon) and every client
(terminal and mobile clients, waybar scripts, GUIs). Any implementation of the core (Rust or C)
is correct if and only if it follows this document and passes the
conformance suite.

## 0. Quick start: talking to the daemon

The daemon listens on a Unix socket. Each message is one line of JSON: you
send a request with an `id`, and the daemon answers with the same `id`.

With `socat`, interactively:

```sh
socat - UNIX-CONNECT:"$XDG_RUNTIME_DIR/ketai/ctl.sock"
```

Then type one request per line:

```json
{"id": 1, "method": "daemon.hello", "params": {"client": "my-script", "protocol": 1}}
{"id": 2, "method": "player.state"}
{"id": 3, "method": "player.toggle"}
{"id": 4, "method": "events.subscribe", "params": {"topics": ["player"]}}
```

The daemon answers each one on its own line:

```json
{"id": 1, "result": {"server": "ketaid", "protocol": 1, "version": "0.1.0"}}
{"id": 2, "result": {"status": "playing", "track": {"title": "...", "...": "..."}, "position_ms": 53400, "volume": 0.8, "muted": false, "repeat": "off", "shuffle": false, "output": null}}
{"id": 3, "result": {}}
{"id": 4, "result": {}}
{"event": "player.state", "data": {"status": "paused", "...": "..."}}
```

After `events.subscribe`, events (`{"event": ..., "data": ...}`, no `id`)
arrive whenever something changes.

The same in Python, with no dependencies:

```python
import json, os, socket

sock = socket.socket(socket.AF_UNIX)
sock.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], "ketai", "ctl.sock"))
f = sock.makefile("rw")
next_id = 0

def request(method, params=None):
    global next_id
    next_id += 1
    f.write(json.dumps({"id": next_id, "method": method, "params": params or {}}) + "\n")
    f.flush()
    while True:  # skip events until our answer arrives
        msg = json.loads(f.readline())
        if msg.get("id") == next_id:
            if "error" in msg:
                raise RuntimeError(msg["error"])
            return msg["result"]

request("daemon.hello", {"client": "my-script", "protocol": 1})
state = request("player.state")
print(state["status"], (state["track"] or {}).get("title"))  # track is null when nothing is loaded
request("queue.add", {"uris": ["file:///home/me/music/song.flac"]})
```

The rest of this document describes every message in detail.

Method, event and JSON field names are in English and are part of the
contract.

## 1. Transport

| Channel    | Path                                 | Format                          |
|------------|--------------------------------------|---------------------------------|
| Control    | `$XDG_RUNTIME_DIR/ketai/ctl.sock`    | Newline-delimited JSON          |
| Visualizer | `$XDG_RUNTIME_DIR/ketai/viz.sock`    | Fixed binary frames (section 7) |

- Both are `AF_UNIX`, `SOCK_STREAM`, with permissions `0600`.
- If `XDG_RUNTIME_DIR` is not set, the daemon refuses to start.
- The sockets may come from systemd (socket activation); see
  `docs/service.md`.
- Many clients can connect at once. The daemon is the only owner of the audio
  output; clients never open audio devices.

## 2. Framing (control channel)

- One JSON object per line, UTF-8, terminated by `\n`.
- Messages cannot contain raw newlines (JSON escapes them).
- Maximum line length: 1 MiB. A longer line closes the connection with error
  `-32600`.

## 3. Message shape

**Request** (client -> daemon):
```json
{"id": 1, "method": "player.play", "params": {}}
```

**Response** (daemon -> client, same `id`):
```json
{"id": 1, "result": {}}
{"id": 1, "error": {"code": -32601, "message": "method not found"}}
```
Some errors carry `error.data` with details (for example `1009`); clients
that do not use it ignore it.

**Event** (daemon -> client, no `id`, only after `events.subscribe`):
```json
{"event": "track.changed", "data": {"track": { ... }}}
```

- `id` is an unsigned integer chosen by the client, unique per connection.
- Responses can be interleaved with events; the client matches them by `id`.
- Requests from the same client run in the order they arrived, even if the
  client sends them without waiting for a response. Example: `queue.add`
  followed by `queue.list` always sees the added tracks. Responses to a
  client go out in that same order.
- A client can have up to 64 requests without a response (a response counts
  once it has been written to the socket). At that limit the daemon stops
  reading its socket until the client reads responses, and its writes block.
  Nothing is lost or rejected: a client that never reads simply stalls,
  without growing the daemon's memory.
- `params` can be omitted when empty.

## 4. Data types

**Track**
```json
{
  "id": "t_9f2c",
  "source": "local",
  "uri": "file:///music/song.ogg",
  "title": "Song",
  "artist": "Artist",
  "album": "Album",
  "duration_ms": 201000,
  "has_cover": true,
  "codec": "vorbis",
  "sample_rate": 44100,
  "channels": 2,
  "album_artist": "Various",
  "genre": "J-Pop",
  "year": 2021,
  "track_number": 3,
  "disc_number": 1,
  "bitrate_kbps": 192
}
```
- `source`: `"local"` | `"remote"`.
- `album_artist`, `genre`, `year`, `track_number` and `disc_number` come from
  the tags (for now only in library results). `year` is the first four
  digits of the date; "3/12" becomes `3`.
- Unknown fields are `null`. Clients must ignore unknown keys.

**PlayerState**
```json
{
  "status": "playing",
  "track": { "...": "Track or null" },
  "position_ms": 53400,
  "volume": 0.8,
  "muted": false,
  "repeat": "off",
  "shuffle": false,
  "output": "alsa_output.usb-headset"
}
```
- `status`: `"stopped"` | `"playing"` | `"paused"` | `"buffering"`.
- `volume`: `0.0`-`1.0`.
- `repeat`: `"off"` | `"track"` | `"queue"`.
- `output`: device id, or `null`, which means "follow the system default".

**LyricsLayer** (one available lyrics layer)
```json
{
  "id": "ja-Latn-hepburn",
  "kind": "romanized",
  "language": "ja-Latn-hepburn",
  "timing": "word",
  "format": "ttml",
  "origin": "sidecar"
}
```
- `id`: stable identifier of the layer within the track. The original layer
  always has `id: "original"`. The others use their BCP 47 tag (see
  section 11).
- `kind`: `"original"` | `"romanized"` | `"translation"`.
- `timing`: the layer's own timing level (see section 11):
  `"none"` | `"line"` | `"word"` | `"word-paired"`.
- `format`: `"text"` | `"lrc"` | `"ttml"`.
- `origin`: `"sidecar"` (local file) | `"embedded"` (audio tags) |
  `"generated"` (made by ketai, see "Generated romanization" in section 11).

**LyricsPackage** (lyrics assembled as the client asked)
```json
{
  "primary": "ja-Latn-hepburn",
  "secondary": ["es"],
  "timing": "word",
  "offset_ms": 0,
  "user_offset_ms": -250,
  "agents": [{"id": "v1", "name": "Lead"}],
  "lines": [
    {
      "start_ms": 12000,
      "end_ms": 15500,
      "text": "kimi no koe ga",
      "agent": "v1",
      "background": false,
      "words": [
        {"start_ms": 12000, "end_ms": 12600, "text": "kimi "},
        {"start_ms": 12600, "end_ms": 12900, "text": "no"}
      ],
      "secondary": {"es": "tu voz"}
    }
  ]
}
```
- `timing`: effective timing level of `words` in this package. It is the
  primary layer's, or `"word-estimated"` if the client asked for it and the
  layer had no word timing.
- Each line's `start_ms` / `end_ms` always come from the original layer (the
  common anchor). If the original has no timing (`timing: "none"`), they are
  `null` and the package has `timing: "none"`.
- `end_ms` can be `null` if the format does not provide it; the client uses
  the next line's `start_ms`. In LRC the line ends where the next one starts,
  except with A2 (word timing): the closing `<mm:ss.xx>` after the last word
  ends the line too, so it is not lit longer than it is sung (the same as
  TTML's `end`). A timestamp with no text (`[00:04.00]`) is a pause: it ends
  the previous line and is not a line itself.
- `text`: the primary layer's text for that line.
- `words`: the primary layer's words with their own timing, or `null` if
  `timing` is `"none"` or `"line"`. Each word carries the space that follows
  it (`"kimi "`, `"no"`), so joining the words gives the line's text.
- `secondary`: object `{layer_id: text}`, per line only, no words. A line
  with no text in a secondary layer does not have that key.
- `secondary_words`: object `{layer_id: [Word]}` with the words of the
  secondary layers that have their own word timing (for example a generated
  romanization), with offsets already applied, so a client can animate a
  subtitle. Layers with line timing only do not appear.
- `agent` and `background` come from TTML (duets and backing vocals); in
  other formats they are `null` and `false`.
- Times already include the offsets. The offset fields are informational.
- The per-letter animation is computed by the client, spreading each word's
  time across its characters.

**Device**
```json
{"id": "alsa_output.usb-headset", "name": "USB Headset", "is_default": true}
```

## 5. Methods

### Daemon
| Method            | Params | Result |
|-------------------|--------|--------|
| `daemon.hello`    | `{"client": "my-client", "protocol": 1}` | `{"server": "ketaid", "protocol": 1, "version": "0.1.0"}` |
| `daemon.shutdown` | -      | `{}` |

Clients must call `daemon.hello` first. If the protocol version does not
match, error `1000` is returned.

### Player
| Method                 | Params                   | Result        |
|------------------------|--------------------------|---------------|
| `player.state`         | -                        | `PlayerState` |
| `player.play`          | -                        | `{}`          |
| `player.pause`         | -                        | `{}`          |
| `player.toggle`        | -                        | `{}`          |
| `player.stop`          | -                        | `{}`          |
| `player.next`          | -                        | `{}`          |
| `player.previous`      | -                        | `{}`          |
| `player.seek`          | `{"position_ms": 60000}` | `{}`          |
| `player.seek_relative` | `{"offset_ms": -5000}`   | `{}`          |
| `player.set_volume`    | `{"volume": 0.5}`        | `{}`          |
| `player.set_muted`     | `{"muted": true}`        | `{}`          |
| `player.set_repeat`    | `{"repeat": "queue"}`    | `{}`          |
| `player.set_shuffle`   | `{"shuffle": true}`      | `{}`          |

Player rules:

- `player.play` with an empty queue, or `player.next` with no next track,
  return `1001`. With a queue but no selected track, `player.play` plays the
  first one.
- `player.next` and `player.previous` keep the state: if it was playing it
  keeps playing; if paused it stays paused at the start of the new track; if
  stopped only the selection changes.
- `player.previous` restarts the current track if more than 3 seconds have
  played or if it is the first in the queue (without `repeat: "queue"`).
- `player.seek` and `player.seek_relative` need a loaded track (`playing` or
  `paused`); otherwise `1001`. The position is clamped to
  `0`..`duration_ms`.
- `player.stop` keeps the track selected and the position at `0`.
- `volume` outside `0.0`..`1.0` returns `-32602`. `muted` does not change
  `volume`.
- End of track: with `repeat: "track"` it repeats; otherwise it moves to the
  next one. With no next track, the state becomes `stopped` with the last
  track selected.
- If a track cannot be played, it is skipped. If every track in the queue
  fails in a row, the state becomes `stopped`.
- `queue.list` with `offset` and `limit` returns only that page of `tracks`;
  without them it returns the whole queue. `total` and `duration_ms` always
  describe the whole queue, and `offset` is the start actually used (capped
  at `total`). Clients with long queues should ask for pages.
- `queue.list` is always the play order, and every index (`current`,
  `queue.jump`, `queue.remove`, `queue.move`) refers to it. Turning
  `shuffle` on mixes the queue into a new order with the current track
  first; turning it off restores the original order and keeps the same
  track selected. Each time it is turned on the mix is new. Both changes
  send `queue.changed`. With shuffle on, `queue.add` inserts into the mix
  where asked and, in the original order, right after the track that
  precedes it in the mix; `queue.remove` removes from both orders;
  `queue.move` only moves within the mix. Next and previous follow the
  mix; with `repeat: "queue"` it starts over from the first track of the
  same mix.

### Queue
| Method         | Params                                          | Result |
|----------------|-------------------------------------------------|--------|
| `queue.list`   | `offset`?, `limit`? (integers)                  | `{"current": 2, "total": 2608, "offset": 0, "duration_ms": 612000000, "tracks": [Track]}` |
| `queue.add`    | `{"uris": ["file:///a.ogg", "file:///b.ogg"], "position": null}` | `{"added": 2}` |
| `queue.remove` | `{"indexes": [3, 5]}`                           | `{"removed": 2}` |
| `queue.move`   | `{"from": 3, "to": 0}`                          | `{}` |
| `queue.clear`  | -                                               | `{}` |
| `queue.jump`   | `{"index": 4}`                                  | `{}` |

- `queue.add` accepts one or more `uris`. They are inserted together, in the
  order sent, starting at `position`. `position: null` appends at the end.
- `uris` accepts `file://`, `http://` and `https://`.
- `queue.remove` accepts one or more `indexes`, without repeats, counted on
  the queue before removing anything. For a single one: `{"indexes": [3]}`.
- If the playing track is removed, playback moves to the next one left in the
  queue; if none is left, the state becomes `stopped`.
- `queue.add` and `queue.remove` are atomic: on an invalid URI or an index
  out of range or repeated, the queue does not change.
- `queue.add` reads the metadata of each local file. A URI with an
  unsupported scheme returns `-32602`; a missing file or one that cannot be
  decoded returns `1003`. `file://` paths accept `%`-encoded characters (for
  example `%20` for a space).
- `queue.jump` selects the track and plays it from the start.
- `queue.clear` leaves the state `stopped` with no track selected.

### Playlists
| Method            | Params                                  | Result |
|-------------------|-----------------------------------------|--------|
| `playlist.list`   | -                                       | `{"playlists": [{"name": "chill", "count": 12}]}` |
| `playlist.get`    | `{"name": "chill"}`                     | `{"name": "chill", "path": "/home/u/music/playlists/chill.m3u8", "tracks": [Track]}` |
| `playlist.cover`  | `{"name": "chill"}`                     | `{"path": "/run/user/1000/ketai/covers/pl_<hash>.jpg"}` or `{"path": null}` |
| `playlist.save`   | `{"name": "chill", "from_queue": true}` | `{}` |
| `playlist.delete` | `{"name": "chill"}`                     | `{}` |
| `playlist.load`   | `{"name": "chill", "replace": true}`    | `{}` |
| `playlist.rename` | `{"name": "chill", "new_name": "relax"}` | `{}` |
| `playlist.add`    | `{"name": "chill", "uris": ["file:///a.ogg", "file:///b.ogg"], "position": null, "duplicates": "ask"}` | `{"added": 2}` |
| `playlist.remove` | `{"name": "chill", "indexes": [3, 5]}`  | `{"removed": 2}` |
| `playlist.remove` | `{"name": "chill", "uris": ["file:///a.ogg"]}` | `{"removed": 1}` |
| `playlist.move`   | `{"name": "chill", "from": 3, "to": 0}` | `{}` |
| `playlist.transfer` | `{"from_name": "rock", "indexes": [2, 5, 7], "to_name": "metal", "position": null, "mode": "move"}` | `{"transferred": 3}` |
| `favorites.set`   | `{"uri": "file:///a.ogg", "favorite": true}` | `{}` |
| `track.playlists` | `{"uri": "file:///a.ogg"}`              | `{"playlists": ["chill", "rock"], "favorite": true}` |
| `playlist.set_group` | `{"name": "chill", "group": "<uid>"}` | `{}` |
| `playlist.set_image` | `{"name": "chill", "path": "/home/u/cover.png", "crop": {"x": 0, "y": 40, "size": 800}}` | `{"image": "/home/u/.local/share/ketai/playlist-images/<uid>.jpg"}` |
| `group.list`      | -                                       | `{"groups": [{"uid": "<uid>", "name": "Gym", "parent": null}]}` |
| `group.create`    | `{"name": "Cardio", "parent": "<uid>"}` | `{"uid": "<uid>"}` |
| `group.rename`    | `{"uid": "<uid>", "name": "Training"}`  | `{}` |
| `group.move`      | `{"uid": "<uid>", "parent": null}`      | `{}` |
| `group.delete`    | `{"uid": "<uid>"}`                      | `{}` |

- `playlist.list` also returns `groups` (the same list as `group.list`), so
  a client builds the tree with one request.
- Each playlist in `playlist.list` also carries `uid` (stable id, kept on
  rename), `group` (uid of its group or `null`), `changed_at` (milliseconds
  of its last change) and `image` (absolute path, only when it has one).
- Groups hold playlists and other groups, with no depth limit. A group cannot
  go inside itself or one of its groups (`-32602`). Deleting a group moves
  what it held to its parent; nothing is lost. An unknown group returns
  `1014`. Group changes emit `playlist.changed` with `"name": null`.
- `playlist.set_image` takes an image (`.jpg`, `.jpeg`, `.png`, `.webp`, at
  most 10 MB) and stores a square copy in ketai's data folder, so the
  original can move or be deleted. `crop` (`{"x", "y", "size"}`, pixels of
  the original) picks the square; without it, the largest centered square is
  used. A crop outside the image returns `-32602`. The copy is at most 640 x
  640 px, JPEG quality 82 (light, slight loss). `"path": null` removes the
  image.

- Playlists live in ketai's database (`library.db`, see the library section),
  which is the source of truth. Each change is a transaction and goes through
  a single thread: two clients adding to the same playlist at the same time
  never lose tracks. A song can be in several playlists, and several times in
  the same one.
- Favorites is one more playlist, named `Favoritos`, which in
  `playlist.list` carries `"kind": "favorites"` (the others have no `kind`).
  It is created by the first `favorites.set`. `favorites.set` with
  `favorite: true` adds the track if it was not there; with `false` it
  removes it. `uri` and `favorite` are required (`-32602`). It emits
  `playlist.changed` with `Favoritos`.
- `playlist.add` with tracks already in the playlist: `duplicates` decides.
  `"ask"` (or no field) adds nothing and returns error `1009` with
  `data: {"duplicates": [uris]}`, so the client can ask the user; `"add"`
  adds them anyway; `"skip"` adds only the missing ones (`added` counts the
  added tracks). Any other value returns `-32602`.
- `playlist.remove` removes by position (`indexes`) or by song (`uris`: every
  copy of each one); exactly one of the two must be given (`-32602`
  otherwise, or if both are given). `removed` counts the removed tracks; with
  `uris` that are not there, `removed: 0` and nothing changes.
- `track.playlists` tells which playlists contain a URI (without Favorites,
  ordered by name) and whether it is a favorite.
- Each playlist has a `.m3u8` copy in the playlists folder, compatible with
  other players, written by ketai. The folder is `[playlists] dir` in
  `config.toml` (see `docs/config.md`) or, if not set,
  `XDG_MUSIC_DIR/playlists` (`XDG_MUSIC_DIR` from the environment, from
  `~/.config/user-dirs.dirs`, or `~/music`). It is resolved on every
  operation, so a change in `config.toml` applies without restarting, and it
  is created if missing. `playlist.get` returns the file path in `path`.
  Local tracks are stored as absolute paths. A new `.m3u8` copied into that
  folder is imported as a playlist; when reading it, absolute paths, paths
  relative to the folder and URIs are accepted. The file of an existing
  playlist, edited or deleted by hand, is written again from the database.
  If the folder changes, every playlist is copied to the new one. The first
  time, the playlists already in the folder are imported.
- When a playlist changes, its file is rewritten with paths only: comments and
  `#EXTINF` lines of a `.m3u8` created by another program are lost.
- Only files with a lowercase `.m3u8` extension are recognized.
- The name is also the file name: it cannot be empty, start with `.` or
  contain `/`. An invalid name returns `-32602`.
- `playlist.save` creates the playlist or replaces an existing one. With
  `from_queue: false` it is empty.
- `playlist.rename` to a name that already exists returns `1008`.
- `playlist.get` also shows tracks whose file no longer exists, with
  metadata set to `null`.
- `playlist.cover` returns a generated cover for a playlist without its own
  `image`, so every client shows the same one: a 2x2 collage of the covers
  of the 4 most recently added songs (the end of the list), or the cover of
  the most recent one if 4 different covers are not found. Nearly identical
  covers (versions of the same song) count once. It is a 720x720 JPEG in the
  covers folder, rebuilt only when those songs change; `null` when no song
  has a cover.
- `playlist.load` adds to the queue only the tracks that can be played. With
  `replace: true` it clears the queue first and leaves the state `stopped`;
  with `replace: false` it appends without changing playback.
- `playlist.move` reorders the playlist: it takes the track at `from` and
  inserts it at `to`. Indexes count on the list before the move.
- `playlist.transfer` moves one or more tracks from one playlist to another:
  - `from_name` and `to_name` must differ (`-32602`); to reorder within a
    playlist use `playlist.move`.
  - `indexes` are positions in the source, without repeats. The tracks reach
    the destination in their source order, not in the order of the list sent.
  - `mode: "copy"` leaves them in the source and adds copies to the
    destination.
  - `mode: "move"` removes them from the source and adds them to the
    destination.
  - If any index is out of range or repeated, nothing is transferred and
    error `1002` or `-32602` is returned.
  - `position: null` appends at the end of the destination.
  - The operation is atomic: if the destination fails, the source does not
    change.
  - If `from_name` or `to_name` does not exist, it returns error `1005`.
  - It emits `playlist.changed` for each modified playlist: with `copy` only
    the destination.
  - If, with `move`, writing the source fails after writing the destination,
    the tracks stay in both playlists, the operation returns an error and
    `playlist.changed` is emitted for the destination.
- `playlist.add` accepts one or more `uris`. They are inserted together, in
  the order sent, starting at `position`. `position: null` appends at the
  end.
- `playlist.remove` accepts one or more `indexes`, without repeats. Indexes
  count on the list before removing anything. For a single item, send a
  one-item list: `{"indexes": [3]}`.
- `playlist.add` and `playlist.remove` are atomic: if a URI is invalid or an
  index is out of range or repeated, the playlist does not change.
- Out-of-range indexes return error `1002`.
- Every change emits the `playlist.changed` event.

### Lyrics
| Method              | Params                                   | Result |
|---------------------|------------------------------------------|--------|
| `lyrics.layers`     | `{"track_id": "t_9f2c"}`                 | `{"layers": [LyricsLayer]}` (empty if there are no lyrics) |
| `lyrics.get`        | `{"track_id": "t_9f2c", "primary": "ja-Latn-hepburn", "secondary": ["es"], "estimate_words": false}` | `LyricsPackage` or `null` |
| `lyrics.set_offset` | `{"track_id": "t_9f2c", "offset_ms": -250}` | `{}` |
| `lyrics.rescan`     | `{}`                                     | `{}` |
| `lyrics.dir`        | `{}`                                     | `LyricsDir` |
| `lyrics.import`     | `{"track_id": "t_9f2c", "text": "[00:01.00]..."}` | `{}` |

- In `lyrics.get`, `primary` is optional (default `"original"`),
  `secondary` is optional (default `[]`) and `estimate_words` is optional
  (default `false`).
- A layer `id` that does not exist returns error `1007`.
- The same layer cannot be in both `primary` and `secondary`; that returns
  `-32602`.
- `lyrics.get` returns `null` if the track has no lyrics.
- `track_id` must be a track in the queue; otherwise `-32602`. Remote tracks
  have no lyrics yet (`layers` empty and `get` returns `null`).
- Only layers offered by `lyrics.layers` can be requested; a layer that
  exists but could not be aligned also returns `1007`.
- `lyrics.set_offset` stores the adjustment per file (URI), not per
  `track_id`: it is remembered in future sessions even if the id changes. It
  is stored in `$XDG_STATE_HOME/ketai/lyrics-offsets.json`. `offset_ms: 0`
  deletes it. It emits `lyrics.changed`.
- Lyrics are never cached: every `lyrics.layers` and `lyrics.get` reads the
  track's folder again, so a lyrics file added while ketai runs is found
  without restarting.
- The daemon watches the current track's lyrics files every 2 seconds
  (`KETAI_LYRICS_WATCH_MS` changes the interval), by name, size, date and
  content. If a lyrics file for it appears or changes, it emits `lyrics.changed`. If its lyrics files are
  deleted, it does not: the client keeps the lyrics it already loaded until
  the next track.
- `lyrics.import` saves `text` as the track's lyrics (for example lyrics
  pasted in a client). `text` can be TTML, LRC (line or word timing) or plain
  text. It is saved as TTML in the lyrics folder (see "Lyrics folder: every
  lyrics in TTML" in section 11) and wins over the lyrics files next to the
  audio until one of them changes. It emits `lyrics.changed`. A `text` with
  no lines, a missing `text` or a remote track return `-32602`.
- `lyrics.rescan` looks for the current track's lyrics again and always
  emits `lyrics.changed` for it (nothing if there is no local current
  track). Other queued tracks need nothing: their lyrics are read when they
  start playing.

- `lyrics.dir` returns the state of the generated lyrics folder:
  ```json
  {"configured": "/mnt/nas/lyrics", "using": "/home/me/ketai/lyrics",
   "error": {"code": "not_writable", "configured": "/mnt/nas/lyrics", "using": "/home/me/ketai/lyrics"}}
  ```
  `configured` is `[lyrics] dir` from `config.toml` (`null` if not set),
  `using` the folder in use (`null` if none can be used) and `error` is
  `null` or says why the configured folder is not used. `code` is one of
  `not_writable`, `not_found`, `no_space`, `move_conflict`,
  `default_not_writable`. Clients show it translated by its code. When the
  state changes the daemon emits `lyrics.dir` with the same object.

See section 4 for the types and section 11 for the rules.

### Dictionaries (Japanese romanization)
| Method         | Params                     | Result |
|----------------|----------------------------|--------|
| `dict.list`    | `{}`                       | `DictList` |
| `dict.install` | `{"id": "unidic-2.1.2"}`   | `{}` |
| `dict.install_local` | `{"id": "unidic-2.1.2"}` | `{}` |
| `dict.remove`  | `{"id": "unidic-2.1.2"}`   | `{}` |
| `dict.pause`   | `{"id": "unidic-2.1.2"}`   | `{}` |
| `dict.resume`  | `{"id": "unidic-2.1.2"}`   | `{}` |
| `dict.cancel`  | `{"id": "unidic-2.1.2"}`   | `{}` |

Japanese is romanized with a UniDic dictionary (NINJAL, official source).
None comes inside the binary: ketai downloads it only when you ask
(`dict.install`), or you put the official zip in the dictionary folder by
hand and install it with `dict.install_local`. Two versions are offered, you choose:

| `id` | Zip | Download | Disk | RAM while romanizing | Trade-off |
|------|-----|----------|------|----------------------|-----------|
| `unidic-2.1.2` | `unidic-mecab-2.1.2_src.zip` | 141 MB | 199 MB | ~220 MB | lighter but less accurate |
| `unidic-3.1.1` | `unidic-cwj-3.1.1.zip` | 551 MB | 717 MB | ~730 MB | more accurate but heavier |

`DictList`:

- `active` is the installed version used to romanize Japanese (`null` if
  none is installed): `[lyrics] japanese_dictionary` from `config.toml` if
  that version is installed, otherwise `unidic-3.1.1`, otherwise any
  installed one. Each entry also has `"active": true|false`. Changing the
  version in use makes the Japanese romanizations again (the generated
  file records which dictionary made it).

```json
{"dir": "/home/me/ketai/dictionaries",
 "active": "unidic-3.1.1",
 "dictionaries": [
   {"id": "unidic-2.1.2", "language": "ja", "download_bytes": 140517811,
    "disk_bytes": 199000000, "ram_bytes": 220000000,
    "url": "https://clrd.ninjal.ac.jp/unidic_archive/cwj/2.1.2/unidic-mecab-2.1.2_src.zip",
    "status": "downloading",
    "progress": {"done": 7340032, "total": 140517811, "bytes_per_sec": 3200000},
    "error": null, "path": "/home/me/ketai/dictionaries/ja/unidic-2.1.2",
    "active": false, "local_zip": false}]}
```

- `status` is one of:
  - `missing`: not installed, nothing downloaded.
  - `preparing`: accepted and waiting its turn (only one dictionary is
    downloaded or built at a time; the others queue here) or checking a
    zip put by hand.
  - `downloading`: bytes are arriving.
  - `paused`: a `<id>.zip.part` is on disk and nothing is running. A
    partial file always wins: it is never shown as `installed`. This is
    the state after `dict.pause`, after the automatic retries run out
    (`error: "network"`), and after a daemon restart that found a partial
    download.
  - `resuming`: reconnecting to continue from the partial file (after
    `dict.resume` or an automatic retry).
  - `cancelling`: `dict.cancel` was accepted; the partial file is being
    deleted.
  - `downloaded`: the whole zip arrived and its SHA-256 matches; building
    starts right away.
  - `building`: compiling `system.dic` from the zip.
  - `unloading` (shown as "Removing..."): `dict.remove`, or reinstalling an
    installed dictionary, is waiting until the romanizer releases it from
    memory; then its files are deleted. While in this state the dictionary
    is not loaded again: a Japanese romanization that needs it is skipped
    (or uses another installed version).
  - `installed`, `broken` (see `error`), or `failed`: the last attempt
    failed and nothing could be kept; `error` says why.
- `progress` is `{"done", "total", "bytes_per_sec"}` (bytes) while
  `downloading`, `resuming`, `cancelling` or `paused`, otherwise `null`.
  `bytes_per_sec` is `0` when nothing is arriving.
- `error` is `null` or the code of the last failure: `network`,
  `hash_mismatch`, `no_space`, `not_writable`, `build_failed`,
  `load_failed` (the compiled file cannot be read), `outdated` (compiled
  with another vibrato version), `io`. A failure never goes silently back
  to `missing`: it stays as `failed` (or `paused` for `network`) with its
  code until the next install, cancel or remove. Clients show it
  translated by its code; `no_local_zip` means the zip put by hand
  disappeared before `dict.install_local` ran.
- `local_zip` is `true` when the folder (`path`) has a zip put by hand
  (`<id>.zip` or the official file name). It is not verified yet.
- `dict.install` answers at once and works in the background (its own
  thread): it always downloads `url` (never a zip put by hand) to
  `<id>.zip.part`, checking the SHA-256 while it arrives, and only keeps it
  if it matches. On a mismatch the file is deleted and the status is
  `failed` with `hash_mismatch`. After building, the zip is deleted: only
  `system.dic` and `meta.json` stay. The same method downloads again an
  `installed` or `broken` dictionary and continues a `paused` one. While it
  is queued or running, another `dict.install`, `dict.install_local` or
  `dict.remove` for it returns `1011`; one for another dictionary is queued.
- `dict.install_local` installs from the zip put by hand in the folder,
  checking the same SHA-256 (a mismatching zip is deleted, `failed` with
  `hash_mismatch`). Without one it returns `1013`.
- Reinstalling an `installed` or `broken` dictionary (with either method)
  first removes it: it waits in `unloading` until it is no longer loaded,
  deletes `system.dic`, `meta.json` and `broken`, and then downloads or
  installs as usual. An installed dictionary and a partial download of it
  never exist at the same time, so it is never twice on disk.
- A download continues from an existing `<id>.zip.part` with
  `Range: bytes=<size>-`: the bytes already on disk are hashed again first.
  If the server answers `200` instead of `206`, the download starts again
  from zero. No read blocks longer than 5 s, so pause and cancel are
  honoured even when the server stops sending.
- Connection loss: up to 3 automatic retries (after 2 s, 5 s and 15 s,
  status `resuming`), each continuing with `Range`. A retry that received
  bytes resets the count. When they run out, the status is `paused` with
  `error: "network"`; `dict.resume` continues later.
- `dict.pause`, `dict.resume` and `dict.cancel` answer `{}` at once and act
  in the background (the download checks between chunks, so within a few
  seconds at most):
  - `dict.pause` stops a `preparing`, `downloading` or `resuming` download
    and keeps `<id>.zip.part` (`paused`). On an already `paused` one it
    does nothing.
  - `dict.resume` continues a `paused` download (or undoes a pause that has
    not been applied yet).
  - `dict.cancel` stops the download, deletes `<id>.zip.part` and returns
    to `missing` (passing through `cancelling`). With nothing running, it
    deletes the partial file and clears the last error.
  - Building cannot be paused or cancelled: during `downloaded` or
    `building`, `dict.pause` and `dict.cancel` return `1011`. `dict.pause`
    or `dict.resume` with no download to act on (for example `missing` or
    `installed`) return `1012`.
- `dict.remove` deletes the dictionary folder. If the dictionary is loaded
  at that moment, it answers `{}` at once, shows `unloading` until it is
  released from memory, and then deletes it (`missing`).
- An unknown `id` returns `1010`.
- Every state change, and the progress at most every 250 ms, emits
  `dict.changed` (topic `lyrics`) with the same object as `dict.list`. When a
  dictionary becomes installed, the daemon also emits `lyrics.changed` for
  the current track, so a Japanese song is romanized without restarting.
- With both installed, `unidic-3.1.1` is used unless `config.toml` says
  `[lyrics] japanese_dictionary = "unidic-2.1.2"`. The dictionary is loaded
  only while romanizing a song and released afterwards.

### Library / sources
| Method           | Params                            | Result |
|------------------|-----------------------------------|--------|
| `library.scan`   | `{"path": "/home/u/Music"}` or `{}` (every folder) | `{"job": "j_1"}` (progress through events) |
| `library.folders` | -                                | `{"folders": [{"path": "/home/u/Music", "tracks": 1204}]}` |
| `library.add_folder` | `{"path": "/home/u/Music"}`   | `{}` |
| `library.remove_folder` | `{"path": "/home/u/Music"}` | `{}` |
| `library.search` | `{"query": "illit", "limit": 50}` | `{"tracks": [Track]}` |
| `library.groups` | `{"by": "artist"}` | `{"groups": [{"name": "ILLIT", "count": 12}]}` |
| `library.tracks` | `{"by": "artist", "name": "ILLIT", "offset": 0, "limit": 200}` | `{"tracks": [Track], "total": 12}` |

### Phone sync
The phone copy of the selected folders and playlists (see [sync.md](sync.md) and [config.md](config.md#sync)). Identity is the SHA-256 of the content, but the
manifest has one entry per file: the same song in two PC folders is two
entries with the same `hash` and different `file`, and the phone stores each at
its relative path inside `music/`.

| Method          | Params | Result |
|-----------------|--------|--------|
| `sync.options`  | - | `{"folders": [{"path": "/home/u/Music/kpop", "tracks": 12}], "playlists": [{"name": "Favoritos", "tracks": 40}]}` (what can be chosen) |
| `sync.selection` | - | `{"folders": ["/home/u/Music/kpop"], "playlists": ["Favoritos"]}` |
| `sync.select`   | `{"folders": ["/abs/folder"], "playlists": ["name"]}` (replaces the whole selection) | `{}` |
| `sync.plan`     | - | `{"manifest": Manifest, "files": [{"hash": "...", "path": "/abs/song.ogg", "lyrics": "/abs/song.ttml" or null}]}` |
| `sync.pair`     | `{"minutes": 10}` (1 to 60, optional) | `PairingStatus` of the new window |
| `sync.pairing`  | - | `PairingStatus` (`{"open": false}` without a window) |
| `sync.unpair`   | - | `{"closed": true}` |

`PairingStatus` while open: `{"open": true, "id": 1, "uri": "ketai-sync://192.168.1.5:47800?token=...", "host": "192.168.1.5", "port": 47800, "port_fallback": false, "token": "...", "expires_in_s": 598, "peer": "192.168.1.7" or null, "served": {"files": 3, "bytes": 18900000}}`.
After it closes: `{"open": false, "id": 1}`.

`sync.select` errors: `-32602` with `folders must be absolute paths`,
`folders must be a list of strings` or `unknown playlist: <name>`.
`sync.pair` errors: `-32602` with `minutes must be between 1 and 60` or
`nothing selected: choose folders or playlists to sync first`.

`sync.pair` opens an HTTP server on the local network until
`minutes` pass without requests with the token (never while a file is being
sent; `expires_in_s` counts that idle time) or `sync.unpair` is called; opening another one closes the previous
one. The window belongs to the daemon, not to the client that opened it:
every client sees it (`sync.pairing`, event `sync.changed`) and any of them
can close it. The port is `47800` unless `[sync] port` says otherwise (see
[config.md](config.md#sync)); `port_fallback` is `true` when it was busy and
another free port is used. It only answers local network
addresses, and every request needs `Authorization: Bearer <token>`. The first
address that uses the token keeps the window: another address gets `401`
even with the token. A request head must arrive within 10 seconds.

| Request | Answer |
|---|---|
| `GET /manifest` | the `Manifest` JSON, rebuilt from the library on every request (edits made on the PC with the window open are included) |
| `GET /music/<hash>` | the song's bytes; with `Range: bytes=N-` it answers `206` from byte N (`416` if N is past the end), to resume a cut download |
| `GET /lyrics/<hash>` | its canonical TTML |
| `GET /image/<hash>` | a playlist image (JPEG) |
| `GET /tags/<hash>` | the song's current tags as `Tags` (below), read from the file at that moment |

| `POST /upload/check` | body `{"hashes": ["..."], "sizes": {"<hash>": 6312179}}` (`sizes` optional) -> `{"missing": ["..."]}`: the songs the PC does not have (by hash, by the same audio, or by a library file of that size and hash) |
| `GET /upload/<hash>` | `{"have": false, "offset": 1048576}`: where a cut upload goes on |
| `PUT /upload/<hash>?name=<file>&size=<bytes>[&dir=<folder>]` | header `Upload-Offset: N`, body from byte N. `200 {"offset": N}` while incomplete, `201 {"file": "song.ogg"}` when kept in `~/ketai/mobile/` (with `dir`, `{"file": "kpop/song.ogg"}` in that subfolder); `409 {"have": true}` or `409 {"offset": N}` (wrong offset), `413` too big, `400` bad name or bad `dir`, `422` the hash does not match (the part is dropped) |
| `PUT /image/<hash>` | a playlist image (checked, up to 10 MB) -> `201` |
| `POST /meta` | the phone's playlists, groups and favorites (below) |
| `POST /plays` | the phone's play history and the PC's in return (below) |
| `POST /tags` | tags edited on the phone (below) |

A wrong or missing token gets `401`, anything else `404`.
Songs are written to `~/ketai/mobile/.uploads/<hash>.part`, checked, and then
placed under a new name: an existing file is never overwritten. Parts
untouched for a week are dropped. Hashes are lower-case SHA-256.

`dir` is optional: the song's folder relative to the phone's `music/`
(`kpop/Japanese`, `/` separated, URL-encoded). The PC creates it under
`~/ketai/mobile/`, cleans each segment like a library folder name (characters
Android or FAT reject, and a leading dot, become `_`) and picks the file name
inside that folder, so the same name in another folder does not collide. An
absolute path, `..`, `.`, an empty segment or a backslash is `400` and nothing
is written. Without `dir` (a phone from before folders, or a song directly in
`music/`) the song lands directly in `~/ketai/mobile/`, as always.

`POST /meta` body: `{"meta": Meta, "last_sync": 1764650000000, "songs": {"<playlist uid>": ["<hash>"]}, "favorites": ["<hash>"], "choices": [{"kind": "playlist", "uid": "...", "side": "phone"}], "seen": ["<uid>"], "apply": true}`.
`Meta` has the same shape as `meta` below. Without `apply` nothing changes and
the answer is `{"conflicts": [{"kind": "playlist", "uid": "...", "pc": {...}, "phone": {...}, "winner": "phone"}]}`
(`winner` is the most recent side). With `apply` the PC merges, joins the
songs (unknown hashes are left out), adds `favorites` to its favorites (only
adds) and answers `{"conflicts": [...], "meta": Meta}`, the merged state the
phone stores. `seen` lists the conflicts shown to the user: if another one
appears, the answer is `422 {"error": "the playlists changed during the sync: sync again"}`
and nothing changes. The phone's favorites and the PC's reserved playlists
are never renamed or deleted from the phone.

`POST /plays` body: `{"device": "<phone device id>", "after": 0, "limit": 500, "plays": [Play]}`.
A `Play` is an immutable event: `{"id": "<device>:<n>", "device": "...", "song_hash": "..." | null, "file_name": "song.ogg", "title": "..." | null, "artist": "..." | null, "started_at": 1764650000000, "tz_offset_min": -180 | null, "listened_ms": 61000, "duration_ms": 200000 | null, "ending": "completed" | "skipped" | "stopped", "context_kind": "playlist" | null, "context_id": "<uid>" | null}`
(`started_at` is UTC milliseconds). The PC merges `plays` (a play whose `id`
it already has is ignored, so repeating a request adds nothing) and answers
`{"plays": [Play], "cursor": 42, "more": false, "merged": 3}`: the PC plays
after its own cursor `after` (0: from the start), except those of `device`,
at most `limit` (the PC caps it at 1000). `cursor` is what to send as `after`
next time and `more` says there are plays left: ask again while it is
`true`. The PC keeps no state per phone. The PC records its own plays too, in
`~/.local/share/ketai/history.db`, with no `context_*` yet. The body is up to
8 MB; a malformed one gets `400`.

Searches travel in the same request. The body adds
`"searches_after": 0, "searches": [Search]`, where a `Search` is
`{"id": "<device>:<n>", "device": "...", "query": "twice", "searched_at": 1764650000000, "tz_offset_min": -180 | null}`.
Every search is its own record, even when the text repeats (the yearly
summary counts them). The PC merges them like plays and the answer adds
`"searches": [Search], "searches_cursor": 7, "searches_merged": 2`: the
searches after `searches_after`, except those of `device`, at most `limit`.
`more` is `true` while plays or searches are left. A phone that does not send
`searches_after` gets no `searches*` keys. Each device shows only its own
searches as recent; hiding one or clearing them is local and never travels.

`POST /tags` body: `[{"hash": "<PC hash when edited>", "audio_id": "a1:ogg:...", "base": Tags, "tags": Tags, "at": 1764650000000}]`,
up to 32 MB. `Tags` is `{"title", "artist", "album", "album_artist", "genre", "year", "track", "cover"}`
(all optional; `cover` is the front image in base64). For each edit the PC
finds the file it served under `hash`, checks that its audio is the same
(`audio_id`) and merges field by field against `base`: a field changed on one
side only takes that side; a field changed on both takes the newest (`at`
against the file's modification time). The audio is never touched. The answer
is `{"applied": ["<hash>"], "missing": ["<hash>"]}`; the phone keeps `missing`
edits for the next sync.

`audio_id` (optional in each track; a PC from before does not send it) is the
hash of the audio alone, without tags, so it stays the same when tags are
edited on either side. When a track's `hash` changed but its `audio_id` is a
song the phone already has, the phone copies the tags (`GET /tags/<hash>`)
instead of downloading the song again. If the phone's previous manifest has
no `audio_id` (it came from an older PC), the same file name counts as the
same song: the phone checks the audio first and downloads the song if it
differs. Over USB the song is copied whole.

`Manifest` (version 2; the phone rejects any other version): `file` is the relative path inside `music/` (`<folder>/<file name>`, `/` separators, never absolute; empty, `.` and `..` folder parts are dropped; in folder and file names `\ : * ? " < > |` and control characters become `_`, and a leading `.` becomes `_`) and `folders` holds only that entry's source folder. Two different files in the same folder with the same name (case-insensitive) get `(<first 8 hash chars>)` before the extension. `{"version": 2, "tracks": [{"hash": "...", "file": "kpop/song.ogg", "size": 6312179, "folders": ["kpop"], "lyrics": true, "audio_id": "a1:ogg:..."}], "playlists": [{"name": "mix", "tracks": ["<hash>"]}], "playlist_priority": "phone"}`.
`playlist_priority` (only in what `GET /manifest` serves) is the PC's
`[sync] playlist_priority`, so the phone joins its playlists the same way a sync over USB does.
`meta` (optional; a PC from before playlist groups does not send it):
`{"playlists": [{"uid": "...", "name": "mix", "group": "<uid>", "image": "<hash>", "changed_at": 1764650000000}], "groups": [{"uid": "...", "name": "Gym", "parent": null, "changed_at": 1764650000000}], "tombstones": [{"kind": "playlist", "uid": "...", "deleted_at": 1764650000000}]}`.
It carries every group, the chosen playlists with their group and image
(downloaded with `GET /image/<hash>`) and what was deleted, so the phone
applies the same tree. Changes made on the phone since the last sync are
kept there.
`file` is unique inside `music/` on the phone: a different song with the
same name gets the start of its hash (`song (1a2b3c4d).ogg`).

### Backups
A portable zip with the user's playlists, lyrics and play history, in
`~/ketai/backups/ketai-backup-<ms>.zip`. The phone app writes the same format
to `ketai/backups/` on the phone, so a zip made on one device imports on the
other. Music and caches are not included.

| Method          | Params | Result |
|-----------------|--------|--------|
| `backup.export` | - | `{"path": "/home/u/ketai/backups/ketai-backup-1765240000000.zip", "playlists": 12, "lyrics": 60}` |
| `backup.import` | `{"path": "/abs/backup.zip"}` | `{"playlists": 3, "missing": 2, "lyrics": 5, "plays": 140}` |

- Playlists store each song's file name, not its path: the import finds the
  song with that name in the music folder. Songs not found are counted in
  `missing` and left out.
- Importing only adds: songs missing from a playlist go at the end, lyrics
  that do not exist yet are copied next to their song (same place the daemon
  generates them), and plays merge with the history. Nothing is deleted or
  reordered, so importing the same zip twice changes nothing.
- `playlists` counts playlists created or extended; `plays` counts new plays.
- Files under `extras/<folder>/<file>` belong to a single client (for example
  the phone's equalizer profiles in `extras/eq/`). The daemon keeps no extras
  and ignores them when importing.
- `backup.import` errors: `-32602` with `path is required`; `-32603` when the
  file cannot be read, is not a ketai backup or comes from a newer version.

### Cache
| Method        | Params | Result |
|---------------|--------|--------|
| `cache.info`  | -      | `{"path": "...", "size_bytes": 1048576, "entries": 12, "limit_bytes": 2147483648}` |
| `cache.clear` | -      | `{"freed_bytes": 1048576}` |

### Covers
| Method        | Params                   | Result |
|---------------|--------------------------|--------|
| `track.cover` | `{"track_id": "t_9f2c"}` | `{"path": "/run/user/1000/ketai/covers/t_9f2c.jpg", "mime": "image/jpeg"}` |
| `track.cover` | `{"uri": "file:///music/song.flac"}` | same; the file is named `u_<hash>` |

Covers are written to disk and their path is returned; they are never sent
embedded in base64.

Library, cover and cache rules (v1, local files only):

- ketai's own folders, `~/ketai/music` (your music) and `~/ketai/mobile`
  (songs received from the phone), are always library folders: the daemon
  creates them on start and `library.folders` lists them first. They cannot
  be removed (`remove_folder` returns `-32602` with
  `ketai's own folders cannot be removed`); any other folder is added and
  removed as usual.
- The library folders are stored next to the index. `add_folder` takes an
  existing absolute folder (`-32602` otherwise); adding it twice does
  nothing. `remove_folder` of a folder that is not there returns `-32602`
  and, if it is there, removes its songs from the index. Both emit
  `library.changed` (topic `library`).
- `library.scan` with `path` takes an existing absolute folder; otherwise
  `-32602`. Without `path` it scans every library folder in a single job
  (`-32602` if there are none). It answers right away with the `job` and
  scans in the background, recursively, without following linked folders.
  Candidates are files with an audio extension (`flac`, `mp3`, `m4a`, `mp4`,
  `aac`, `ogg`, `oga`, `opus`, `wav`); those that cannot be played do not
  enter the index.
- `library.progress` arrives at the start (`done: 0`), at most every 200 ms,
  and at the end with `done == total`. The final event arrives once the
  index is updated: a search made on receiving it already sees the tracks.
- Scanning a folder again replaces everything indexed under it (what was
  deleted disappears at the end). What is read is saved in batches of 200
  tracks while scanning: if the daemon stops halfway, what was saved stays.
  The index and the folders are stored in an SQLite database,
  `$XDG_DATA_HOME/ketai/library.db`, and survive restarts. Each change is a
  transaction and the requests of every client go through a single thread:
  two clients at the same time never step on each other. If a `library.json`
  from an earlier version exists, it is imported the first time the database
  is created (the file is not deleted).
- `library.groups` groups the library by `artist`, `album`, `folder` (each
  file's folder), `year` (as text) or `genre`, in order. Tracks without that
  data form the group `name: null`, which comes first. Any other `by`
  returns `-32602`.
- `library.tracks` returns one page of tracks and the `total`. Without `by`,
  from the whole library, by path. With `by`, `name` is required (`null` is
  the group without data); within an album they go by disc and track number.
  `offset` starts at 0 and `limit` goes from 1 to 5000 (200 by default).
- `library.search`: `query` is required. Every word must appear, anywhere
  (not only at the start), in the title, artist, album, album artist, genre,
  year or file name. Case and marks do not matter: "cancion" finds the title
  with an accented o and "nino" the one with an n with tilde, and the other
  way around (acute, diaeresis, tilde, cedilla; also U+00DF = ss,
  U+00E6 = ae, U+0153 = oe, U+00F8 = o, U+0142 = l, U+0111 = d). Marks of
  other scripts are kept because they change the word (the Japanese
  dakuten, U+3099: "ga" is not "ka"). `""` returns everything. `limit`
  (default 50) must be a positive integer. Results are ordered by path and
  their `id` is `null`: they are not queue tracks (add them with
  `queue.add` using their `uri`).
- `track.cover` takes a `track_id` from the queue (`-32602` if it does not
  exist) or, for tracks not in the queue (playlists, search results), a local
  `uri`. If both are given, `track_id` is used. With `uri`, the file is named
  `u_<hash of the uri>` and is always the same for the same URI; a remote
  URI or a missing file returns `null`. It uses the embedded image
  (preferably the front cover) and, if there is none, an image in the
  folder: `cover`, `folder`, `front` or `album`, with extension `jpg`,
  `jpeg`, `png` or `webp`, case-insensitive. It is written to
  `$XDG_RUNTIME_DIR/ketai/covers/` (file `0600`). Without a cover it returns
  `null`. `has_cover` considers both sources.
- The cache lives in `$XDG_CACHE_HOME/ketai/`. In v1 nothing is downloaded,
  so it is usually empty. `cache.clear` deletes its contents, not the
  folder. Remote sources and `download.progress` arrive in a future version
  (see `docs/roadmap.md`).

### Output devices
| Method        | Params                                        | Result |
|---------------|-----------------------------------------------|--------|
| `output.list` | -                                             | `{"devices": [Device]}` |
| `output.set`  | `{"id": "alsa_output..."}` or `{"id": null}`  | `{}` |

`null` goes back to following the system default device.

Rules:

- The devices are the sound server's sinks (PulseAudio, or PipeWire through
  pipewire-pulse), so Bluetooth ones show up too. `id` is the sink name and
  `name` its description.
- `output.set` with an `id` not in the list returns `1004`; with a value that
  is neither text nor `null`, `-32602`.
- Switching outputs moves ketai's stream to the other sink; the stream is not
  reopened.
- With `id: null`, ketai follows the system default: if the default changes,
  the stream moves by itself.
- If the chosen device disconnects, audio goes to the default, but the
  choice is kept: when it reconnects, audio goes back to it.
- `PlayerState.output` and the `active` field of `output.changed` are the
  user's choice (`null` = following the default).
- `output.changed` is emitted when the list, the default or the choice
  changes.
- If no sound server is available, `output.list` returns an empty list.

### Events
| Method               | Params                            | Result |
|----------------------|-----------------------------------|--------|
| `events.subscribe`   | `{"topics": ["player", "queue"]}` | `{}` |
| `events.unsubscribe` | `{"topics": ["queue"]}`           | `{}` |

## 6. Events

| Topic      | Event               | Data |
|------------|---------------------|------|
| `player`   | `player.state`      | `PlayerState` (on any change of state, volume or mode) |
| `player`   | `player.position`   | `{"position_ms": 54400}` (at most 1 Hz while playing) |
| `player`   | `track.changed`     | `{"track": Track or null}` |
| `queue`    | `queue.changed`     | `{}` (the client asks `queue.list` again) |
| `playlist` | `playlist.changed`  | `{"name": "chill"}` |
| `output`   | `output.changed`    | `{"devices": [Device], "active": "id or null"}` |
| `library`  | `library.progress`  | `{"job": "j_1", "done": 120, "total": 400}` |
| `library`  | `library.changed`   | `{}` (the folders changed; the client asks `library.folders` again) |
| `lyrics`   | `lyrics.changed`    | `{"track_id": "t_9f2c"}` (offset changed, a lyrics file appeared or changed, or the generated romanization is ready; the client asks `lyrics.layers` and `lyrics.get` again) |
| `lyrics`   | `lyrics.dir`        | `LyricsDir` (the state of the generated lyrics folder changed, see `lyrics.dir`) |
| `lyrics`   | `dict.changed`      | `DictList` (a Japanese dictionary changed state or progressed, see `dict.list`) |
| `sync`     | `sync.changed`      | `PairingStatus`: when the window opens, the phone connects, a download advances (at most every second) or the window closes |
| `cache`    | `download.progress` | `{"track_id": "t_1", "bytes": 1000, "total": 5000}` |

On `events.subscribe`, if `player` is among the topics, the daemon sends the
current `player.state` immediately.

Rules:

- `events.subscribe` and `events.unsubscribe` take a non-empty list of topics
  from this table; an unknown topic returns `-32602` and changes no
  subscription. Subscribing twice to the same topic does not duplicate
  events.
- The response to a request always arrives before the events that request
  causes.
- `player.state` is only emitted when something other than the position
  changes.
- `player.position` is emitted at most once per second while playing, and
  also right after a `player.seek` or `player.seek_relative`.
- `track.changed` is emitted when the selected track changes, including the
  change to `null` (for example after `queue.clear`).
- `queue.changed` is emitted when the content or order of the queue changes,
  not when only the selected track changes.
- The `cache` topic is already accepted, but `download.progress` comes with
  remote sources (future version, see `docs/roadmap.md`).

## 7. Visualizer channel

Binary, little-endian. The client connects and only reads; it never writes.

Header, sent once on connect:
```
offset size field
0      4    magic "KTV1"
4      4    uint32 bins        (e.g. 64)
8      4    uint32 fps         (e.g. 60)
```

Then a stream of frames, each `bins` x `float32`, with values normalized to
`0.0`-`1.0`. Frames are only sent while `status == "playing"`. Slow clients
lose frames; the daemon never blocks on a visualizer client.

v1 details:

- Socket: `$XDG_RUNTIME_DIR/ketai/viz.sock`, permissions `0600`. With socket
  activation it is the second socket passed by systemd.
- `bins` = 64 and `fps` = 60. Clients must read them from the header and not
  assume them.
- Each frame is the spectrum of the last 2048 samples played, mixed down to
  mono, with a Hann window.
- Bands are logarithmic between 30 Hz and 16 kHz (or half the sample rate if
  lower): band 0 is the lowest.
- The value is the band's peak in dB: -60 dB or less is `0.0` and 0 dB (a
  full-scale sine) is `1.0`. There is no smoothing between frames: a client
  that wants it applies it.
- Each client has a queue of 2 frames. If it does not read in time, the next
  frames are dropped for it, never halfway: a frame is written whole or not
  at all.

## 8. Errors

| Code    | Meaning |
|---------|---------|
| -32700  | Parse error (invalid JSON) |
| -32600  | Invalid request (wrong shape, line too long) |
| -32601  | Method not found |
| -32602  | Invalid params |
| -32603  | Internal error (for example, the library database failed) |
| 1000    | Incompatible protocol version |
| 1001    | Nothing to play / empty queue |
| 1002    | Index out of range |
| 1003    | Source unavailable (missing file, network error) |
| 1004    | Device not found |
| 1005    | Playlist not found |
| 1006    | Invalid lyrics (could not be parsed) |
| 1007    | Lyrics layer not found |
| 1008    | A playlist with that name already exists |
| 1009    | The track is already in the playlist (`data.duplicates`) |
| 1010    | Unknown dictionary |
| 1011    | The dictionary is busy (being installed), or it is being built and cannot be paused or cancelled |
| 1012    | There is no download to pause or resume |
| 1013    | `dict.install_local` without a zip in the dictionary folder (`no_local_zip`) |
| 1014    | Playlist group not found |

## 9. Compatibility rules

- Adding methods, events or optional fields does not increase `protocol`.
- Removing something or changing its meaning does.
- Clients must ignore unknown fields and events.

## 10. Out of scope for v1

- MPRIS (D-Bus) is exposed by the daemon in parallel (see `docs/mpris.md`)
  and follows the MPRIS 2 specification; it is not part of this protocol.
- Lyrics from online providers (for example LRCLIB).
- Dictionary-based timing estimation: planned for a major update, see
  `docs/roadmap.md`.

## 11. Lyrics: sources, formats and offset

### Formats

| Format | Extension | Timing | Notes |
|--------|-----------|--------|-------|
| Plain text | `.txt` | None | `timing: "none"` |
| LRC | `.lrc` | Per line (`[mm:ss.xx]`) | `timing: "line"` |
| Enhanced LRC (A2) | `.lrc` | Per line and word (`<mm:ss.xx>`) | `timing: "word"`; detected within the same `.lrc` |
| TTML | `.ttml` | Per line and word or syllable | `timing: "word"` or `"line"`; supports agents (duets) and backing vocals |

### Source priority

0. **The track's TTML** in the lyrics folder (`~/ketai/lyrics` or
   `[lyrics] dir`), see "Lyrics folder: every lyrics in TTML" below. It is
   read before any file next to the audio.
1. **Local file (sidecar)**: same name as the audio, in the same folder.
   Example: `roses.flac` -> `roses.ttml`, `roses.lrc`, `roses.txt`.
   If there are several, the richest is used: `.ttml`, then `.lrc`, then
   `.txt`.
2. **Embedded lyrics** in the audio tags:
   - MP3 (ID3v2): `SYLT` (synced) and then `USLT` (unsynced).
   - FLAC / Ogg / Opus (Vorbis comments): `LYRICS` and then
     `UNSYNCEDLYRICS`.
   - M4A: atom `(c)lyr`.
   - If the embedded text has LRC timestamps, it is parsed as LRC.
3. If there is nothing, `lyrics.layers` returns an empty list and
   `lyrics.get` returns `null`.
4. **No original layer, no lyrics**: romanizations and translations are
   synced against the original, so without it none is offered.

Reading details:

- A `.lrc` without timestamps is read as plain text.
- ID3: only the tag at the start of the file, versions 2.3 and 2.4.
  Compressed or encrypted frames are ignored. `SYLT` only with millisecond
  timestamps; if its entries start with a newline they are read as syllables
  with per-word timing.
- The language of an ID3 frame (ISO 639-2) is converted to its short BCP 47
  form when it is a common language (`spa` -> `es`); otherwise the 3-letter
  code is used.

This priority applies per layer: each layer (original, each romanization and
each translation) is looked up separately with the same order.

If the highest-priority source exists but cannot be parsed, the next one is
used. Error `1006` is only returned if no source is valid.

### Generated romanization

When the original lyrics are in a script ketai can romanize (Korean,
Russian, Ukrainian, Chinese as pinyin, and Japanese in modified Hepburn
when a dictionary is installed, see `dict.list`), the daemon
makes the romanization itself. Chinese uses the most common reading of each
character, so a character with several readings can come out with the less
usual one in some words:

- The original is answered at once; the romanization is made right after
  and the daemon emits `lyrics.changed` when it is ready.
- The daemon also romanizes the rest of the library in the background
  (after each scan, periodically and when a dictionary is installed) unless
  `[lyrics] romanize_library = false`. The song a client asks for always
  goes first. These background romanizations emit no event: the next
  `lyrics.layers` or `lyrics.get` already finds them.
- It is saved in the song's TTML in the lyrics folder (see "Lyrics folder:
  every lyrics in TTML" below), next to the original and its translations
  (`<transliterations>`), with the same timing as the original: each
  romanized piece takes the time of the characters it comes from, word by
  word when the original has word timing. A held note (`~`, `〜`) stays with
  its syllable (`chu~`).
- The file goes to the lyrics folder, keeping the song's path relative to
  its library folder: `~/ketai/lyrics/Artist/Album/song.ttml`. Songs outside
  the library folders go to `_other/`.
- Japanese needs an installed dictionary (see "Dictionaries"); without one
  nothing is generated and there is no error. Kanji and hiragana words
  follow their written kana (`運命` = `unmei`, `東京` = `toukyou`), katakana
  words follow their spelling with long vowels doubled (`コーヒー` =
  `koohii`, `ヴェール` = `veeru`), and particles are written as spoken
  (`wa`, `e`, `o`). Text that is not Japanese (English, Spanish, numbers)
  is never romanized and is kept as written, with one space between it and
  the Japanese around it (`この運命There's` = `kono unmei There's`).
  Japanese punctuation becomes Latin: `、` `,`, `。` `.`, `！` `!`, `？` `?`,
  `「」` and `『』` `"`, `（）` `()`, `…` `...`, `・` and the full-width space
  a space, and full-width letters and digits their ASCII form.
- The layer is offered as `<language>-Latn` (`ko-Latn`, `ru-Latn`, `ja-Latn`) with
  `origin: "generated"`.
- **It replaces the romanization of your own files.** If your lyrics already
  bring a romanization (a `.romanized.lrc`, a TTML `<transliterations>`
  block, a tag), it is not offered: ketai cannot know how correct it is.
  Your files are never modified; translations are still offered.
- The TTML records a fingerprint of the original the romanization was made
  from (texts and times). If the lyrics change, the fingerprint no longer
  matches: the new lyrics are shown at once and the romanization is made
  again, then `lyrics.changed` is emitted. Dates are not used, so a lyrics
  file moved or copied with an old date is still noticed. Any layer ketai
  generates follows this rule.
- If no lyrics folder can be used (see `lyrics.dir`), the romanization
  still works but is kept only for the session.

### Lyrics folder: every lyrics in TTML

Every track's lyrics end up in one TTML file in the lyrics folder, whatever
format they came in, so romanization and translations always work on the
same format.

- When the daemon finds lyrics for a track (a `.ttml`, `.lrc` or `.txt`
  next to the audio, translation files such as `song.es.lrc`, or lyrics
  embedded in the audio), it writes the original and the translations that
  can be aligned to it into the TTML. The file offset (`[offset:]`) is
  applied to the times, so `offset_ms` of those layers is `0`.
- The original and the translations are then offered from the TTML
  (`format: "ttml"`, `origin: "generated"`). A romanization of your own
  files is still offered while the TTML has no romanization of its own.
- The TTML records a fingerprint of the files it was converted from. If you
  edit or replace them, it is converted again. Lyrics converted from a file
  are not replaced by lyrics embedded in the audio.
- Lyrics added with `lyrics.import` record the files that were there at
  that moment: they are only replaced if one of those files changes or a
  new one appears.
- With `[lyrics] delete_original = true` (default `false`), the files that
  were converted (the original in all its formats and the translations
  saved in the TTML) are deleted once the TTML is written and read back.
  Lyrics embedded in the audio and other files are never touched, nor a
  `.ttml` with layers that were not saved. Nothing is deleted while the TTML
  is kept only for the session (`lyrics.dir` with `using: null`).
- A TTML you put in the lyrics folder yourself (without ketai's metadata)
  is used as it is and never overwritten, even if it cannot be read.
- TTML files of songs that left the library are not deleted: they can be
  the only copy of those lyrics.

### Offset

- **File offset**: the LRC `[offset:+/-ms]` tag. It does not apply to TTML
  (it is `0`). A positive value = the lyrics appear earlier.
- **User offset**: manual per-track adjustment with `lyrics.set_offset`. It
  is stored in the daemon's configuration and persists across sessions.
- Final time of each line and word:
  `original_time - offset_ms - user_offset_ms`, with a minimum of `0`.

### Layers

A track can have an original layer, several romanizations and several
translations. The client lists the layers with `lyrics.layers` and asks for
the assembly with `lyrics.get`, choosing one primary layer and zero or more
secondary ones.

#### Layer identifiers and local files

Each layer's `id` comes from the local file suffix, using BCP 47 tags:

| File                            | Layer | `kind` |
|---------------------------------|-------|--------|
| `song.lrc`                      | `original` | `original` |
| `song.es.lrc`                   | `es` | `translation` |
| `song.ko-Latn.lrc`              | `ko-Latn` | `romanized` |
| `song.ja-Latn-hepburn.lrc`      | `ja-Latn-hepburn` | `romanized` |
| `song.romanized.lrc`            | `romanized` | `romanized` |

- A tag with the `Latn` script is a romanization; a language-only tag is a
  translation.
- For the same layer, among local files `.ttml` wins, then `.lrc`, then
  `.txt`.

#### Embedded sources and sources inside TTML

- **TTML**: the `<transliterations>` and `<translations>` blocks of
  `iTunesMetadata` produce `romanized` and `translation` layers. Their `id`
  is the block's language attribute.
- **Vorbis comments**: `LYRICS_ROMANIZED` produces the `romanized` layer and
  `LYRICS_TRANSLATION_<LANGUAGE>` produces the layer with that language, for
  example `LYRICS_TRANSLATION_ES` -> `es`.
- **ID3v2**: a `USLT`/`SYLT` with the descriptor `romanized` produces the
  `romanized` layer; with the descriptor `translation` it produces a
  translation whose language comes from the frame's language field (ISO
  639-2, for example `spa` -> `es`).

These tag and descriptor names are a ketai convention, not a standard.

#### Syncing between layers

Layers do not share word segmentation: "aishiteru" and "te amo" take the same
time window but have a different number of words, syllables and letters.
Therefore:

1. **Lines are always aligned to the original layer.** It is the common
   anchor and the only thing shared between layers.
   - LRC: each line is matched to the original line with the same start
     time, or the closest one within 500 ms; if there is none, it is
     dropped.
   - Plain text: matched line by line, in order. If the number of lines does
     not match, the layer is not offered.
   - TTML: matched by each line's identifier (`key`).
2. **Word timing only comes from that same layer's source.** The daemon never
   projects the original layer's words onto another layer.
3. **Safe exception:** if the source explicitly pairs each fragment of the
   layer with a fragment of the original (for example TTML `<span>`s paired
   by `key`), that fragment's exact timing is reused.
4. **Optional estimation:** if the client asks for `estimate_words: true`
   and the primary layer has no word timing, the daemon spreads each line's
   duration across its words in proportion to their number of characters,
   and the package is marked `word-estimated`.
5. A layer that cannot be aligned is dropped without affecting the others.

#### Timing levels

| `timing`         | Meaning |
|------------------|---------|
| `none`           | No timing (plain text) |
| `line`           | Line timing only |
| `word`           | Word timing that comes from that layer's source |
| `word-paired`    | Timing reused from the original through explicit 1-to-1 pairing |
| `word-estimated` | Estimated by the daemon within the line (only in `LyricsPackage`, and only if requested) |

#### Example

Romanized primary layer to sing along, Spanish translation as a subtitle:

```json
{"id": 9, "method": "lyrics.get",
 "params": {"track_id": "t_1", "primary": "ja-Latn-hepburn", "secondary": ["es"]}}
```

- The primary layer animates per word if its layer has `word` or
  `word-paired`; otherwise per line.
- The secondary layer changes line in sync with the primary.

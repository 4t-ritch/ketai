**English** | [Espanol](es/config.md)

# Configuration

The daemon (`ketaid`) reads `$XDG_CONFIG_HOME/ketai/config.toml` (by default
`~/.config/ketai/config.toml`). If it does not exist, the defaults are used.
There is a complete example in
[examples/config.toml](../examples/config.toml).

This page documents only the sections the daemon reads: `[lyrics]`,
`[playlists]` and `[sync]`. Clients may keep their own sections in the same
file; the daemon ignores them, and each client documents its own.

## Format

TOML: declarative, with comments and sections. Each customizable feature has
its own section; new sections are added without breaking existing files.

- Unknown keys and sections are ignored by the daemon.
- A value the daemon cannot use (a relative folder, a port out of range) is
  logged by the daemon (`journalctl --user -u ketaid`) and the default is
  used, or, for `[sync]`, the request that needed it fails with a message.

## Live reload

The daemon reads the file again every time it needs a value (every playlist
operation, every lyrics pass, every sync window), so changes apply when you
save the file, without restarting the daemon.

## `[lyrics]`

Where the lyrics live and how the daemon romanizes them.

| Key | Values | Default |
|---|---|---|
| `dir` | folder for generated lyrics, absolute or starting with `~/` | `~/ketai/lyrics` |
| `japanese_dictionary` | `"unidic-2.1.2"` or `"unidic-3.1.1"` | `"unidic-3.1.1"` if both are installed |
| `romanize_library` | `true` or `false` | `true` |
| `delete_original` | `true` or `false` | `false` |

### Lyrics folder (`dir`)

ketai keeps every song's lyrics as one TTML file in `~/ketai/lyrics`,
always that path, whatever your music folder is called. `dir` changes it.
Lyrics found next to the audio or embedded in it are converted to TTML
there, together with their translations and the automatic romanization,
and lyrics imported from a client (`lyrics.import`) are saved there too. The TTML is read before
the files next to the audio (details in
[protocol.md](protocol.md#lyrics-folder-every-lyrics-in-ttml)).

- When `dir` changes, ketai moves the files there, keeping their subfolders.
  A file that already exists at the destination is never overwritten: it
  stays in the old folder and ketai warns about it.
- Before using a folder ketai checks that it can write there (it writes and
  deletes a test file) and that there is room for the move.
- If the folder in `dir` cannot be used, nothing is moved, ketai uses
  `~/ketai/lyrics` and the clients show why. When the folder works again,
  the files are moved.

### Romanizing the whole library (`romanize_library`)

ketai romanizes in the background every song in the library that needs it,
not only the one you open, so the romanization is already there when you
play it.

- **When:** after each library scan, every 15 minutes (to catch lyrics added
  later) and when a Japanese dictionary is installed. Songs whose
  romanization is already up to date are skipped.
- **Order:** the song you open always goes first; then all Japanese songs
  together, so the dictionary is loaded only once; then the rest (Korean,
  Russian, Ukrainian and Chinese take microseconds).
- **Memory:** the Japanese dictionary is released a few seconds after the
  queue empties. It is never loaded while another one is being built.
- **Conversion:** the same pass converts to TTML the lyrics of songs that
  do not have one yet (see "Deleting the original lyrics").
- **No cleanup:** the TTML of a song that left the library is not deleted,
  because it can be the only copy of its lyrics.

`romanize_library = false` turns the background pass off: only the song you
open is converted and romanized.

### Deleting the original lyrics (`delete_original`)

When ketai converts a song's lyrics to TTML it keeps your original files.
With `delete_original = true` it deletes them after the conversion, so all
your lyrics live only in the lyrics folder.

- They are deleted only after the TTML was written and read back correctly.
- What is deleted: the original lyrics file in all its formats (`.ttml`,
  `.lrc`, `.txt`) and the translation files saved in the TTML. A
  translation that could not be aligned, a romanization file of your own
  and lyrics embedded in the audio are never touched. A `.ttml` of yours
  that brings layers that were not saved (for example its own
  romanization) is kept too.
- Nothing is deleted while ketai cannot use the lyrics folder and keeps the
  TTML only for the session (see `dir`).
- It is off by default.

```toml
[lyrics]
delete_original = true
```

### Japanese dictionaries (`japanese_dictionary`)

Japanese lyrics are romanized only with a UniDic dictionary installed. They
live in `~/ketai/dictionaries/ja/<id>/` and none comes with ketai: install one from a client (the protocol's dictionary methods), or put the
official zip in its folder by hand (ketai checks its SHA-256 before using
it).

| `id` | Download | Disk | RAM while romanizing | |
|---|---|---|---|---|
| `unidic-2.1.2` | 141 MB | 199 MB | ~220 MB | lighter but less accurate |
| `unidic-3.1.1` | 551 MB | 717 MB | ~730 MB | more accurate but heavier |

With both installed ketai uses `unidic-3.1.1`; `japanese_dictionary` picks
the other one:

```toml
[lyrics]
japanese_dictionary = "unidic-2.1.2"
```

If the chosen one is not installed, the other installed one is used.
Details in [protocol.md](protocol.md#dictionaries-japanese-romanization).

## `[playlists]`

| Key | Values | Default |
|---|---|---|
| `dir` | absolute path, or one starting with `~` | `XDG_MUSIC_DIR/playlists` |

`XDG_MUSIC_DIR` comes from the environment, from `~/.config/user-dirs.dirs`
or, if it is in neither, it is `~/music`. The folder is created if missing.
The daemon reads it on every playlist operation: changing it applies without
restarting. If the file has an error, the daemon uses the default folder and
logs it. Playlists are stored in ketai's database; when the folder changes,
every playlist is copied to the new one.

## `[sync]`

Read by the daemon for phone sync (see [sync.md](sync.md)).

| Key | Values | Default |
|---|---|---|
| `playlist_priority` | `"phone"` or `"pc"` | `"phone"` |
| `port` | `1` to `65535`, or `0` | `47800` |

When a playlist sent from the PC already exists on the phone (for example
`Favoritos`), it is not replaced: both are joined without repeating songs.
`playlist_priority` decides which side sets the order:

- `"phone"`: the phone's songs first, in its order, then the songs that are
  only on the PC. The phone is used more often, so it wins by default.
- `"pc"`: the PC's songs first, then the songs that were only added on the
  phone.

Nothing is lost either way: a song removed on one side stays if the other
side still has it.

`port` is the port the daemon opens while a Wi-Fi pairing window is open
(`sync.pair`). It is fixed so a firewall only needs to allow it once, for
example `sudo ufw allow 47800/tcp` or
`sudo firewall-cmd --permanent --add-port=47800/tcp && sudo firewall-cmd --reload`.

- Without the key: `47800`. If another program is using it, a free port is
  used for that window and the pairing status says so (a firewall may block
  it).
- A number: that port; if it is in use, `sync.pair` fails and says so.
- `0`: any free port each time.

It is read every time a window opens.

```toml
[sync]
playlist_priority = "pc"
port = 47900
```

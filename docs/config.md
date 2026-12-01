**English** | [Espanol](es/config.md)

# Configuration

The TUI reads `$XDG_CONFIG_HOME/ketai/config.toml` (by default
`~/.config/ketai/config.toml`). If it does not exist, the defaults are used.
There is a commented example in `dist/config.toml`, a complete example for
new users in `examples/config.toml`, and guides with examples per topic in
`examples/` (`examples/keys/` for shortcuts, `examples/theme/` for colors).

## Format

TOML: declarative, with comments and sections. Each customizable feature has
its own section (`[theme]`, `[keys]`, `[playlists]`, `[sync]`); new sections are added
without breaking existing files. The TUI reads `[theme]` and `[keys]`,
the daemon reads `[playlists]`, and `ketai sync` reads `[sync]`.

- An unknown key or section is reported on the last row of the screen and
  ignored; the rest is applied.
- An error (syntax, invalid color) is shown on the last row with the key or
  the line, and the previous configuration is kept until the file is fixed.

## Live reload

Changes apply when you save the file, without closing ketai. The TUI checks
the file every half second; it works even if the editor saves by replacing
the file. If the file is deleted, the defaults come back.

## `[theme]`

| Key | Values | Default |
|---|---|---|
| `cover_color` | `true` or `false` | unset |
| `ui_text_cover_color` | `true` or `false` | `true` |
| `background` | `"cover"` or `"#rrggbb"` | `"cover"` |
| `accent` | `"cover"` or `"#rrggbb"` | `"cover"` |
| `foreground` | `"#rrggbb"` | `"#ffffff"` |
| `dim` | `"#rrggbb"` | `"#c8d3e0"` |
| `faint` | `"#rrggbb"` | `"#7f8ea3"` |
| `raised` | `"#rrggbb"` | `"#1c2a3a"` (with `background = "cover"`, it comes from the cover) |
| `on_accent` | `"#rrggbb"` | `"#04121f"` |
| `row` | `"#rrggbb"` | `"#16202e"` |
| `ok` | `"#rrggbb"` | `"#7ee787"` |
| `error` | `"#rrggbb"` | `"#ff7b8a"` |
| `spectrum_top` | `"#rrggbb"` | `"#ff7ab6"` |

`cover_color` decides where the colors come from:

- `true`: the whole interface comes from the playing cover (background,
  raised background, selected row, accent, text on the accent, main and
  secondary text and spectrum, all in the cover's hue). Manual colors are ignored even
  if they are in the file. Without a cover, the defaults.
- `false`: only manual colors count; `"cover"` means the default color.
- Without the key: each color decides; `background` and `accent` can be
  `"cover"`. With `background = "cover"`, `raised`, `row`, `foreground`,
  `dim` and `faint` also come from the cover; with `accent = "cover"`, `on_accent` and
  `spectrum_top`. A color set by hand always wins.

`ui_text_cover_color` decides, when the colors come from the cover, whether
texts and controls take its hue too:

- `true`: the main and secondary texts are light with a visible touch of the
  cover's hue, and the interactive controls (active tab, progress bar,
  volume and play button) use the accent.
- `false`: texts in white and neutral greys, and white controls, like a
  classic interface. The background and the accent still follow the cover.

A color set by hand (`foreground`, `dim`, `faint`) always wins.

Popups, lyric lines not sung yet and the rest of the interface derive from
these colors: nothing has a fixed color of its own. `ok` and `error` are
status colors (connected, error) and do not follow the cover.

With `"cover"`, the colors come from the playing cover's predominant hue
(the most vivid color it has the most of, not the average, which can mix
into a color the cover does not have): a dark background, a light and
saturated accent, and texts that are light with a touch of that hue. Every
color keeps enough contrast with the background: if it would not read (a
black cover would give black on black), it gets lighter or darker in the
same hue, never a different color. Without a cover the defaults are used.

## `[keys]`

Shortcuts. Each action takes a key (`toggle = "x"`) or a list
(`next = ["n", "ctrl+right"]`); what you set replaces that action's default
keys and the rest stays the same.

### Which keys are allowed

Each shortcut is **one key**, optionally with modifiers in front, separated
by `+`. An action can have several shortcuts with a list
(`next = ["n", "ctrl+right"]`).

**Allowed:**

| Type | How to write it | Examples |
|---|---|---|
| A character | the character itself | `"n"`, `"P"`, `"+"`, `"*"`, `"!"`, `"["` |
| Space | `space` | `"space"` |
| Named keys | `enter`, `esc` (or `escape`), `tab`, `backspace` | `"enter"` |
| Arrows and navigation | `left`, `right`, `up`, `down`, `home`, `end`, `pageup`, `pagedown` | `"ctrl+right"` |
| Function keys | `f1` to `f12` | `"f5"`, `"alt+f2"` |
| Ctrl | `ctrl+` (or `control+`) in front | `"ctrl+p"`, `"ctrl+left"` |
| Alt | `alt+` in front | `"alt+x"`, `"alt+enter"` |
| Ctrl and Alt together | both in front, in any order | `"ctrl+alt+p"` |
| Shift with a letter | `shift+` and the letter, or the uppercase letter | `"shift+p"` is the same as `"P"` |
| Alt, Shift and a letter | `alt+shift+` and the letter | `"alt+shift+p"` (shown as `Alt+P`) |
| Shift and Tab | `shift+tab` | `"shift+tab"` |
| The `+` key | `"+"` alone; with modifiers, `"ctrl++"` | `"ctrl++"` |

Names and modifiers are not case sensitive (`"CTRL+P"` is `"ctrl+p"`).

**Not allowed** (each one is an error: it is shown on the last row with the
action and the key, and the previous configuration is kept):

| What | Example | Why |
|---|---|---|
| Key sequences | `"g g"`, `"ctrl+x ctrl+s"` | each shortcut is a single key (sequences are planned, see [roadmap.md](roadmap.md)) |
| Two keys at once without a modifier | `"a+b"` | only `ctrl`, `alt` and `shift` combine with a key |
| Shift with anything other than a letter or Tab | `"shift+left"`, `"shift+enter"`, `"shift+f5"`, `"shift+space"` | the terminal does not tell Shift apart there |
| Shift with a number or symbol | `"shift+1"`, `"shift+/"` | the terminal sends another character: write that one instead (`"!"`, `"?"`) |
| Ctrl, Shift and a letter | `"ctrl+shift+p"` | with Ctrl the terminal does not tell uppercase apart: it would be `"ctrl+p"` |
| Other modifiers | `"super+p"`, `"meta+p"`, `"cmd+p"` | the terminal does not send them |
| Other named keys | `"insert"`, `"delete"`, `"f13"` | not supported for now |
| Empty or several characters | `""`, `"ab"`, `"ctrl+"` | not a key |

**Allowed but with special rules:**

- `Ctrl+C` always quits, whatever is configured, so a broken configuration
  never leaves you without a way out.
- While typing in Search, keys without Ctrl or Alt are text (`toggle = "x"`
  types an x there); shortcuts with Ctrl or Alt still work.
- With Ctrl, uppercase and lowercase are the same key (`"ctrl+P"` is
  `"ctrl+p"`).
- A key cannot be in two actions; see the rules after the table.

### Actions

| Action | Default | What it does |
|---|---|---|
| `toggle` | `space` | Play or pause |
| `next` | `n` | Next |
| `previous` | `p` | Previous |
| `seek_forward` | `right` | Forward 5 s |
| `seek_back` | `left` | Back 5 s |
| `volume_up` | `+`, `=` | Volume up |
| `volume_down` | `-` | Volume down |
| `mute` | `m` | Mute |
| `shuffle` | `s` | Shuffle |
| `repeat` | `r` | Repeat |
| `devices` | `d` | Audio output |
| `folders` | `f` | Library folders |
| `sync` | `Y` | Sync with the phone: choose folders and playlists, show the QR code |
| `favorite` | `*` | Mark as favorite |
| `add_to_playlist` | `P` | Add to a playlist |
| `actions` | `ctrl+p` | Actions and quick search |
| `quit` | `q` | Quit |
| `next_tab` | `tab` | Next tab |
| `prev_tab` | `shift+tab` | Previous tab |
| `tab_now_playing` | `1` | Go to Now Playing |
| `tab_lyrics` | `2` | Go to Lyrics |
| `tab_library` | `3` | Go to Library |
| `tab_search` | `4` | Go to Search |
| `lyrics_layer` | `o` | Lyrics: change the primary layer |
| `lyrics_translation` | `t` | Lyrics: show or hide the translation |
| `lyrics_offset_down` | `[` | Lyrics: offset -50 ms |
| `lyrics_offset_up` | `]` | Lyrics: offset +50 ms |
| `lyrics_mode` | `k` | Lyrics: classic or karaoke mode |
| `lyrics_estimate` | `w` | Lyrics: estimate word timing |
| `queue_move_up` | `K` | Queue (Now Playing): move the chosen song up |
| `queue_move_down` | `J` | Queue (Now Playing): move the chosen song down |
| `queue_remove` | `x` | Queue (Now Playing): remove the chosen song |
| `queue_add_to_playlist` | `a` | Queue (Now Playing): add the chosen song to a playlist |
| `add_lyrics` | `i` | Lyrics and Now Playing: add lyrics to the song playing by pasting them |

- `Ctrl+C` always quits, whatever else is configured.
- While typing in Search, keys without Ctrl or Alt are text.
- An invalid key is an error (it is shown and the previous configuration is
  kept); an unknown action is reported.
- **A repeated key (by the rule above) blocks the TUI**, at start or when the
  file is saved: a window lists every repeated key with its actions, grouped
  by key (it scrolls with the arrows, `j` / `k` or the wheel). Only scrolling
  and quitting (`q`, `Ctrl+C`) work; the music keeps playing. Fix `[keys]`
  and save: the TUI unlocks by itself, without restarting.
- `add_lyrics` works in Lyrics and in Now Playing, so its key cannot repeat
  a key of either view.
- The `lyrics_*` actions only work in the Lyrics view. A key can be used in
  different views (each one only works in its own view), but never in a view
  and a global action at the same time, in two global actions, or twice in
  the same view: that way every function stays reachable everywhere (for
  example `m` mutes in every view, Lyrics included).
- The keys shown on screen (for example the ones in the Lyrics header and
  next to the volume in Now Playing) are always the configured ones: change
  a key and the screen shows the new one. `Ctrl+P` > *Ver atajos de teclado*
  lists every action with its current keys.
- The other keys of each view (`h` / `l` in Library, etc.) are fixed for
  now.

## `[lyrics]`

How the Lyrics view (*Letras*) shows the lyrics.

| Key | Values | Default |
|---|---|---|
| `mode` | `"classic"` or `"karaoke"` | `"classic"` |
| `size` | `2` to `8` (rows) | `3` |
| `lines_before` | `1` to `2` | `2` |
| `lines_after` | `1` to `3` | `3` |
| `font` | path to a font file (`.ttf`, `.otf`, `.ttc`), absolute or starting with `~/` | chosen by fontconfig |
| `romanized` | `true` or `false` | `false` |
| `dir` | folder for generated lyrics, absolute or starting with `~/` | `~/ketai/lyrics` |
| `japanese_dictionary` | `"unidic-2.1.2"` or `"unidic-3.1.1"` | `"unidic-3.1.1"` if both are installed |
| `romanize_library` | `true` or `false` | `true` |
| `delete_original` | `true` or `false` | `false` |

```toml
[lyrics]
mode = "karaoke"
size = 4
# font = "~/.local/share/fonts/MyFont-Bold.ttf"
```

- **`classic`**: terminal text; the word being sung is highlighted.
- **`karaoke`**: the line being sung is drawn as an image and fills in
  gradually, inside the letters, as each word is sung (like video karaoke).
  `k` in the Lyrics view switches between the two modes and saves the choice
  in the file (only the `mode` line of `[lyrics]` changes; comments and the
  rest stay as they are), so it is kept the next time.
- **Live reload**: saving the file applies `size` and `font` right away.
  `mode` applies when it changes in the file.
- **`size`** is the height, in rows, of the line being sung in karaoke mode.
  Bigger is easier to read from far away. A line that does not fit the width
  is drawn smaller.
- **Text size in classic mode cannot be changed by ketai**: there the lyrics
  are terminal cells, and their size is the terminal's font size, the same
  for the whole screen. Change it in the terminal (for example
  `ctrl+shift+equal` in kitty) or use karaoke mode.
- **`lines_before`** and **`lines_after`** are how many lines are shown
  above and below the one being sung, which stays in the middle of the view.
  Less than 1 (or negative) is 1; more than the maximum is the default (2
  above, 3 below).
- **`font`** is only used in karaoke mode. Without it, ketai asks fontconfig
  for a bold monospace font and uses others for the characters it does not
  have (for example Japanese or Korean).
- Karaoke mode needs a terminal that reports its cell size in pixels (kitty
  does, and so do the multiplexers that pass it on). If it does not, or no
  font is found, the view stays in classic mode.

`romanized` shows the romanization as a subtitle under the line being sung
(when the song has one). `o` in the Lyrics view switches it and saves it
here; editing it here changes the view live.

### Lyrics folder (`dir`)

ketai keeps every song's lyrics as one TTML file in `~/ketai/lyrics`,
always that path, whatever your music folder is called. `dir` changes it.
Lyrics found next to the audio or embedded in it are converted to TTML
there, together with their translations and the automatic romanization,
and lyrics pasted in the TUI are saved there too. The TTML is read before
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
live in `~/ketai/dictionaries/ja/<id>/` and none comes with ketai: install
one from the TUI (action palette, "Dictionaries…"), which shows each
version with what you gain and lose, or put the official zip in its folder
by hand and press `i` (ketai checks its SHA-256 before using it).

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

## `[ui]`

| Key | Values | Default |
|---|---|---|
| `language` | `"auto"`, `"en"`, `"es"`, `"ja"`, `"ru"` | `"auto"` |

The language of the interface. With `"auto"` (or without the key) ketai uses
the system language (`LC_ALL`, `LC_MESSAGES`, then `LANG`); if that language
is not available, it uses English. It changes live when the file is saved.
It can also be changed from the quick search (`ctrl+p`, *Change language*),
which writes the choice to this key.

```toml
[ui]
language = "ja"
```

The translations are built into the binary. To fix or try a translation
without recompiling, write a Fluent file at
`~/.config/ketai/locales/<language>/main.ftl` (next to `config.toml`) with
only the keys you want to change; the rest keeps the built-in text. A file
with a syntax error is ignored. The keys are in
[crates/ketai-i18n/locales/](../crates/ketai-i18n/locales/).

## `[terminal]`

| Key | Values | Default |
|---|---|---|
| `redraw_on_focus` | `true` or `false` | `false` |

With `true`, every time the terminal gets the focus back ketai redraws the
whole screen and sends the covers again. Turn it on only if your multiplexer
(herdr, tmux) erases the panel when you switch tabs. Resizing the terminal
always redraws, whatever this says.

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

| Key | Values | Default |
|---|---|---|
| `playlist_priority` | `"phone"` or `"pc"` | `"phone"` |
| `port` | `1` to `65535`, or `0` | `47800` |

Read by `ketai sync --usb`. `ketai sync` (without `--usb`) shows a QR code that the
phone scans to download the selection over the local network instead. When a playlist you send from the PC already
exists on the phone (for example `Favoritos`), it is not replaced: both are
joined without repeating songs. `playlist_priority` decides which side sets
the order:

- `"phone"`: the phone's songs first, in its order, then the songs that are
  only on the PC. The phone is used more often, so it wins by default.
- `"pc"`: the PC's songs first, then the songs that were only added on the
  phone.

Nothing is lost either way: a song removed on one side stays if the other
side still has it.

`port` is the port the daemon opens while `ketai sync` shows its QR code. It
is fixed so a firewall only needs to allow it once, for example
`sudo ufw allow 47800/tcp` or
`sudo firewall-cmd --permanent --add-port=47800/tcp && sudo firewall-cmd --reload`.

- Without the key: `47800`. If another program is using it, a free port is
  used for that window and `ketai sync` says so (a firewall may block it).
- A number: that port; if it is in use, `ketai sync` fails and says so.
- `0`: any free port each time.

It is read every time a window opens.

```toml
[sync]
playlist_priority = "pc"
port = 47900
```

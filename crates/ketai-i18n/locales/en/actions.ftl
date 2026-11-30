# Actions, keys, service and status messages

## Descriptions of the [keys] actions (without the view prefix)

action-toggle = Play or pause
action-next = Next
action-previous = Previous
action-seek-forward = Forward 5 s
action-seek-back = Back 5 s
action-volume-up = Volume up
action-volume-down = Volume down
action-mute = Mute
action-shuffle = Shuffle
action-repeat = Repeat
action-devices = Audio output
action-folders = Library folders
action-sync = Sync with the phone
action-favorite = Mark as favorite
action-add-to-playlist = Add to a playlist
action-actions = Actions and quick search
action-quit = Quit
action-next-tab = Next tab
action-prev-tab = Previous tab
action-tab-now-playing = Go to Now Playing
action-tab-lyrics = Go to Lyrics
action-tab-library = Go to Library
action-tab-search = Go to Search
action-lyrics-layer = change the main layer
action-lyrics-translation = show or hide the translation
action-lyrics-offset-down = offset -50 ms
action-lyrics-offset-up = offset +50 ms
action-lyrics-mode = classic or karaoke mode
action-lyrics-estimate = estimate per-word timing
action-queue-move-up = move the chosen song up
action-queue-move-down = move the chosen song down
action-queue-remove = remove the chosen song
action-queue-add-to-playlist = add the chosen song to a playlist
# Description with the view it works in, outside the grouped list.
action-in-lyrics = Lyrics: { $action }
action-in-queue = Queue: { $action }

## Shortcuts list and repeated keys

keys-title = Keyboard shortcuts
keys-group-global = In every view
keys-group-lyrics = In Lyrics
keys-group-queue = In Now Playing (queue)
keys-none = no key
keys-footer = Ctrl+C always quits. Change them in [keys] of config.toml.
keys-scroll = { $at }/{ $total }   ↑ ↓ scroll{"   "}
keys-close = esc close
keys-quit = q quit
keys-space = Space
keys-dup-title = Repeated keys in config.toml
keys-dup-rule = Each key must belong to a single action.
keys-dup-fix = Fix [keys] and save: ketai unlocks by itself.
keys-dup-count = in { $count ->
    [one] { $count } action
   *[other] { $count } actions
}

## Service screen

service-binary-at = binary at { $path }
service-binary-missing = ketaid binary not found
service-connected = Connected to ketaid
service-starting = Starting ketaid…
service-starting-detail = The unit is active; waiting for it to respond
service-starting-hints = retrying automatically · q quit
service-not-running = The ketaid service is not running
service-stopped-detail = Unit ketaid.socket installed but inactive{ $enabled ->
    [yes] {" "}(enabled)
   *[no] {""}
} · { $binary }
service-stopped-hints = ⏎ start · e enable · r retry · q quit
service-not-installed = The ketaid service is not installed
service-not-installed-detail = There are no systemd units for ketaid · { $binary }
service-not-installed-hints = ⏎ install and start · r retry · q quit
service-unresponsive = ketaid is not responding
service-unresponsive-detail = Process { $pid } does not answer on the control socket
service-unresponsive-hints = ⏎ restart · r retry · q quit
service-no-systemd-detail = There is no user systemd: starting in manual mode · { $binary }
service-no-systemd-hints = ⏎ start · r retry · q quit
service-button-start = Start service
service-button-enable = Always start with the session
service-button-install = Install and start
service-button-restart = Restart
service-working = working…
service-confirm-restart = Restart process { $pid }?  y confirm · esc cancel
service-error-no-binary = the ketaid binary was not found
service-error-launch = could not launch ketaid: { $error }
service-error-setsid = setsid ended with { $status }
service-error-no-bus = there is no D-Bus session bus
service-error-no-home = HOME is not set

## Notices

notice-needs-kitty = ketai needs a terminal with the kitty graphics protocol (kitty, Ghostty, WezTerm, Konsole, or herdr inside one of them).
    To use it anyway without covers: KETAI_NO_IMAGES=1 ketai
notice-mode-not-saved = Could not save the mode in config.toml: { $error }
notice-invalid-name = Invalid name: it cannot be empty, start with . or contain /
notice-playlist-exists = «{ $name }» already exists
notice-playlist-created = Playlist «{ $name }» created
notice-cannot-remove-current = It is the one playing: skip to the next one to change it
notice-removed-from = Removed from «{ $name }»
notice-remove-failed = Could not remove: { $error }
notice-added-to = Added to «{ $name }»
notice-add-failed = Could not add: { $error }

## Audio output

app-output-default = Default
app-output-none = No device
app-output-system-default = System default

## config.toml errors and warnings
config-syntax = { $detail }
config-not-a-section = { $section }: must be a [{ $section }] section
config-not-bool = { $key }: must be true or false
config-not-color-text = { $key }: must be a text like "#rrggbb"
config-bad-color-or-cover = { $key }: invalid color "{ $value }" (use "#rrggbb" or "cover")
config-bad-color = { $key }: invalid color "{ $value }" (use "#rrggbb")
config-unknown-key = { $key }: unknown key, ignored
config-unknown-action = { $key }: unknown action, ignored
config-key-list-not-text = { $key }: the list must contain texts
config-not-key = { $key }: must be a key like "ctrl+p" or a list
config-bad-key = { $key }: invalid key "{ $value }"
config-lyrics-mode = { $key }: must be "classic" or "karaoke"
config-lyrics-size = { $key }: must be a number from { $min } to { $max } (rows)
config-not-lines = { $key }: must be a number (lines)
config-not-font = { $key }: must be the path of a font file
config-bad-language = { $key }: invalid language { $value } (use { $valid })
config-unknown-section = { $section }: unknown section, ignored
config-key-conflict = keys: { $key } is used by { $first } and { $second }
config-read-failed = could not read: { $error }
config-no-folder = path without a folder
config-mkdir-failed = could not create the folder: { $error }
config-write-failed = could not write: { $error }
config-save-failed = could not save: { $error }

action-add-lyrics = add lyrics (paste them)
action-in-player = Lyrics and Now Playing: { $action }
keys-group-player = In Lyrics and Now Playing
notice-lyrics-saved = Lyrics saved
notice-lyrics-not-saved = Could not save the lyrics: { $error }

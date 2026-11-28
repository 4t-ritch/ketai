# Screens and popups (ui.rs)

## Shared

track-count = { $count ->
    [one] { $count } song
   *[other] { $count } songs
}
duration-minutes = { $minutes } min
duration-hours-minutes = { $hours } h { $minutes } min
section-songs = SONGS
section-playlists = PLAYLISTS
playlists-none = No playlists
now-nothing = Nothing playing
now-playing-heading = NOW PLAYING

## Add to playlist popup

add-title = Add to a playlist
add-again-title = Add it again?
add-already-in = This song is already in «{ $name }».
add-anyway = add anyway
add-skip = don't add
add-hints = ⏎ add · x remove · c new · esc close

## Devices popup

devices-title = Connect to a device
devices-none = none
devices-current = CURRENT DEVICE
devices-other = OTHER DEVICES
devices-follows-default = follows the default: { $name }
devices-no-server = No sound server available
devices-hints = ⏎ connect · ↑↓ choose · esc close

## Folders popup

folders-title = Library folders
folders-empty = No folders yet. Add one with a.
folders-add-label = Add:
folders-remove-confirm = Remove { $path } and its songs from the index?  y confirm · esc cancel
folders-scanning = Scanning… { $done } / { $total }
folders-hints-input = ⏎ add · esc cancel · ~ is your home folder
folders-hints = a add · x remove · s scan this one · S scan all · esc close

## Quick search

palette-actions = ACTIONS
palette-song-hints = ⏎ play  ⇥ queue
palette-hints = ↑↓ choose · ⏎ run · esc close

## Now playing and queue

now-pick-something = Pick something in Library (3) or Search (4)
now-favorite = Favorite
now-add-to-playlist = Add to playlist
now-up-next = UP NEXT
queue-heading = QUEUE
queue-shuffle = shuffled
queue-repeat = repeats at the end

## Lyrics

lyrics-translation = Translation
lyrics-romanized = Romanized
lyrics-original = Original
lyrics-off = off
lyrics-mode-classic = classic
lyrics-mode-karaoke = karaoke
lyrics-mode-karaoke-unavailable = karaoke (unavailable)
lyrics-layer = Layer
lyrics-offset = Offset
lyrics-mode = Mode
lyrics-loading = Loading lyrics…
lyrics-none = This song has no lyrics
lyrics-none-hint = Add a .lrc, .ttml or .txt with the same name as the audio file

## Library

library-title = Your library
library-playlists-chip = Playlists
library-no-playlists = No playlists
library-create-hint = c creates one
library-switch-view = h / l switches view
library-unknown = Unknown
library-all-songs = All songs
library-hints = ⏎ play · a add to queue · h/l view · esc back
table-title = TITLE
table-album = ALBUM
table-year = YEAR
playlist-new-name = New playlist name
playlist-new-hints = ⏎ create · esc cancel
playlist-heading = PLAYLIST
playlist-hints = ⏎ play · a add to queue · x remove · esc back

## Search

search-empty = Type to search your library
search-empty-hint = Searches titles, artists, albums and file names
search-searching = Searching…
search-no-results-hint = If your music doesn't show up, scan its folder from quick search (/)
search-best = TOP RESULT
search-song = Song
search-play = Play
search-local = IN YOUR LOCAL LIBRARY

## Service screen and header

service-binary-at = binary at { $path }
service-binary-missing = ketaid binary not found
service-connected = Connected to ketaid
service-starting = Starting ketaid…
service-starting-sub = The unit is active; waiting for it to respond
service-retrying-hints = retrying automatically · q quit
service-not-running = The ketaid service is not running
service-stopped-sub = Unit ketaid.socket installed but inactive
service-enabled = enabled
service-start = Start service
service-start-always = Always start with the session
service-stopped-hints = ⏎ start · e enable · r retry · q quit
service-not-installed = The ketaid service is not installed
service-no-units = No systemd units for ketaid
service-install = Install and start
service-install-hints = ⏎ install and start · r retry · q quit
service-unresponsive = ketaid is not responding
service-unresponsive-sub = Process { $pid } is not answering on the control socket
service-restart = Restart
service-restart-hints = ⏎ restart · r retry · q quit
service-no-systemd-sub = No user systemd: starting in manual mode
service-start-hints = ⏎ start · r retry · q quit
service-working = working…
service-restart-confirm = Restart process { $pid }?  y confirm · esc cancel
header-disconnected = ketaid disconnected

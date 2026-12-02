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
library-create-hint = c creates one · g group · m move · i image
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

header-disconnected = ketaid disconnected

## Tabs, library views, palette actions and search filters
tab-now-playing = Now Playing
tab-lyrics = Lyrics
tab-library = Library
tab-search = Search
view-playlists = Playlists
view-songs = Songs
view-artists = Artists
view-albums = Albums
view-folders = Folders
view-years = Years
view-genres = Genres
palette-devices = Change audio output…
palette-scan-all = Scan the whole library
palette-lyrics-layers = Lyrics: choose layers…
palette-folders = Library folders…
palette-keys = Show keyboard shortcuts…
palette-rescan-lyrics = Lyrics: search again
filter-all = All
filter-songs = Songs
filter-playlists = Playlists
filter-local-files = Local files

## Language popup
palette-language = Change language…
notice-language-not-saved = Language could not be saved: { $error }
language-title = Interface language
language-auto = Automatic (system: { $name })
language-hints = ↑↓ choose · ⏎ apply · esc close

## Generated lyrics folder
palette-lyrics-dir = Lyrics folder…
lyrics-dir-title = Generated lyrics folder
lyrics-dir-using = In use:
lyrics-dir-none = none
lyrics-dir-ok = All good: generated lyrics are saved here.
lyrics-dir-hint = Change it with [lyrics] dir in config.toml; ketai moves the files by itself.
lyrics-dir-error-not-writable = Cannot write to { $configured }; using { $using }
lyrics-dir-error-not-found = Cannot create { $configured }; using { $using }
lyrics-dir-error-no-space = No room in { $configured }; using { $using }
lyrics-dir-error-move-conflict = Some files already existed in { $configured } and stayed in the old folder
lyrics-dir-error-default-not-writable = No lyrics folder is writable: the romanization lasts only this session

## Japanese dictionaries
palette-dictionaries = Dictionaries…
dict-title = Dictionaries for Japanese romanization
dict-loading = Loading…
dict-status-missing = Not installed
dict-status-preparing = Preparing…
dict-status-downloading = Downloading
dict-status-paused = Download paused
dict-status-resuming = Resuming…
dict-status-cancelling = Cancelling download…
dict-status-downloaded = Downloaded (verified)
dict-status-building = Building…
dict-status-unloading = Removing…
dict-status-installed = Installed
dict-status-broken = Broken: download it again
dict-status-failed = Failed
dict-key-select = select
dict-key-install = download
dict-key-redownload = download again
dict-key-install-local = install local zip
dict-key-pause = pause
dict-key-resume = resume
dict-key-cancel = cancel
dict-key-remove = remove
dict-key-close = close
dict-error-network = Connection lost: the download is paused, press p to resume
dict-error-no-local-zip = There is no zip in the dictionary folder
dict-tradeoff-unidic-2-1-2 = Lighter but less accurate: much smaller download, disk and memory; reads new words and names worse.
dict-tradeoff-unidic-3-1-1 = More accurate but heavier: better kanji readings and newer words; takes about 3.5 times more.
dict-sizes = Download { $download } · Disk { $disk } · RAM while romanizing { $ram }
dict-manual = To install it by hand, put the official zip in { $dir } and press m.
dict-local-zip = There is a zip in the folder: press m to install it
dict-error-hash-mismatch = The file does not match the official one (SHA-256); it was deleted
dict-error-no-space = No disk space left
dict-error-not-writable = Cannot write to the dictionaries folder
dict-error-build-failed = Could not prepare the dictionary from the zip
dict-error-load-failed = The dictionary cannot be read
dict-error-outdated = The dictionary is from another ketai version: install it again
dict-error-io = Disk error

## Dictionary in use
dict-key-use = use
dict-in-use = In use
notice-dictionary-not-saved = Could not save the dictionary choice: { $error }

## Dictionaries popup, short trade-offs
dict-short-unidic-2-1-2 = Lighter, less accurate
dict-short-unidic-3-1-1 = More accurate, heavier

## Romanization toggle
lyrics-romanization = Romanization
lyrics-yes = yes

lyrics-paste-title = Add lyrics
lyrics-paste-empty = Paste the lyrics here with your terminal's paste shortcut (for example ctrl+shift+v). TTML, LRC or plain text.
lyrics-paste-replace = This song already has lyrics. Saving replaces the current lyrics with the pasted ones, along with their romanization and translations.
lyrics-paste-showing = lines { $from }–{ $to } of { $lines }
lyrics-paste-hints = ⏎ save · ↑↓ scroll · ⌫ clear · esc cancel

# Sincronizar con el telefono
sync-title = Sync with the phone
sync-empty = Nothing to choose yet: add library folders or create a playlist.
sync-folders = Folders
sync-playlists = Playlists
sync-phone = Phone connected ({ $peer })
sync-waiting = Waiting for the phone… scan the code with ketai
sync-progress = { $files } songs downloaded ({ $mb } MB)
sync-port-fallback = Port 47800 was busy: a firewall may block this one
sync-closed = Press p to show the code the phone scans (same Wi-Fi). Or run ketai sync --usb with a cable.
sync-too-small = Make the terminal bigger to see the QR code.
sync-saved = Selection saved
palette-sync = Sync with the phone…
sync-showing = { $from }–{ $to } of { $total }
sync-from-pc = This PC
sync-to-phone = Phone
sync-folders-in = Folders in { $dir }
sync-key-space = space
sync-key-mark = mark
sync-key-save = save
sync-key-show-qr = show QR
sync-key-new-qr = new QR
sync-key-stop = stop sharing
sync-key-close = close
sync-key-close-sharing = close (keeps sharing)
group-count = { $count ->
    [one] Group · { $count } item
   *[other] Group · { $count } items
}
group-new-name = New group name
playlist-image-path = Image path (jpg, png, webp; cropped square)
library-moving = moving · ⏎ drop here · esc cancel

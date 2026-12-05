# Screens and popups (ui.rs)

## Shared

track-count = { $count ->
    [one] { $count } canción
   *[other] { $count } canciones
}
duration-minutes = { $minutes } min
duration-hours-minutes = { $hours } h { $minutes } min
section-songs = CANCIONES
section-playlists = PLAYLISTS
playlists-none = No hay playlists
now-nothing = Nada en reproducción
now-playing-heading = REPRODUCIENDO

## Add to playlist popup

add-title = Agregar a una playlist
add-again-title = ¿Agregar de nuevo?
add-already-in = Esta canción ya está en «{ $name }».
add-anyway = agregar de todos modos
add-skip = no agregar
add-hints = ⏎ agregar · x quitar · c nueva · esc cerrar

## Devices popup

devices-title = Conectar a un dispositivo
devices-none = ninguno
devices-current = DISPOSITIVO ACTUAL
devices-other = OTROS DISPOSITIVOS
devices-follows-default = sigue al default: { $name }
devices-no-server = No hay servidor de sonido disponible
devices-hints = ⏎ conectar · ↑↓ elegir · esc cerrar

## Folders popup

folders-title = Carpetas de la biblioteca
folders-empty = Todavía no hay carpetas. Agregá una con a.
folders-add-label = Agregar:
folders-remove-confirm = ¿Quitar { $path } y sus canciones del índice?  y confirmar · esc cancelar
folders-scanning = Escaneando… { $done } / { $total }
folders-hints-input = ⏎ agregar · esc cancelar · ~ es tu carpeta personal
folders-hints = a agregar · x quitar · s escanear esta · S escanear todas · esc cerrar

## Quick search

palette-actions = ACCIONES
palette-song-hints = ⏎ reproducir  ⇥ cola
palette-hints = ↑↓ elegir · ⏎ ejecutar · esc cerrar

## Now playing and queue

now-pick-something = Elegí algo en Biblioteca (3) o Buscar (4)
now-favorite = Favorito
now-add-to-playlist = Agregar a playlist
now-up-next = SIGUIENTE
queue-heading = COLA
queue-shuffle = orden aleatorio
queue-repeat = se repite al terminar

## Lyrics

lyrics-translation = Traducción
lyrics-romanized = Romanizada
lyrics-original = Original
lyrics-off = no
lyrics-mode-classic = clásico
lyrics-mode-karaoke = karaoke
lyrics-mode-karaoke-unavailable = karaoke (no disponible)
lyrics-layer = Capa
lyrics-offset = Offset
lyrics-mode = Modo
lyrics-loading = Cargando letra…
lyrics-none = Esta canción no tiene letra
lyrics-none-hint = Agregá un .lrc, .ttml o .txt con el mismo nombre que el audio

## Library

library-title = Tu biblioteca
library-playlists-chip = Playlists
library-no-playlists = Sin playlists
library-create-hint = c crea una · g grupo · m mover · i imagen
library-switch-view = h / l cambia de vista
library-unknown = Sin dato
library-all-songs = Todas las canciones
library-hints = ⏎ reproducir · a a la cola · h/l vista · esc volver
table-title = TÍTULO
table-album = ÁLBUM
table-year = AÑO
playlist-new-name = Nombre de la playlist nueva
playlist-new-hints = ⏎ crear · esc cancelar
playlist-heading = PLAYLIST
playlist-hints = ⏎ reproducir · a a la cola · x quitar · esc volver

## Search

search-empty = Escribí para buscar en tu biblioteca
search-empty-hint = Se busca en título, artista, álbum y nombre de archivo
search-searching = Buscando…
search-no-results-hint = Si tu música no aparece, escaneá la carpeta desde la búsqueda rápida (/)
search-best = MEJOR RESULTADO
search-song = Canción
search-play = Reproducir
search-local = EN TU BIBLIOTECA LOCAL

## Service screen and header

header-disconnected = ketaid sin conexión

## Tabs, library views, palette actions and search filters
tab-now-playing = Reproduciendo
tab-lyrics = Letras
tab-library = Biblioteca
tab-search = Buscar
view-playlists = Playlists
view-songs = Canciones
view-artists = Artistas
view-albums = Álbumes
view-folders = Carpetas
view-years = Años
view-genres = Géneros
palette-devices = Cambiar salida de audio…
palette-scan-all = Escanear toda la biblioteca
palette-lyrics-layers = Letras: elegir capas…
palette-folders = Carpetas de la biblioteca…
palette-keys = Ver atajos de teclado…
palette-rescan-lyrics = Letras: volver a buscar
filter-all = Todo
filter-songs = Canciones
filter-playlists = Playlists
filter-local-files = Archivos locales

## Language popup
palette-language = Cambiar idioma…
notice-language-not-saved = No se pudo guardar el idioma: { $error }
language-title = Idioma de la interfaz
language-auto = Automático (sistema: { $name })
language-hints = ↑↓ elegir · ⏎ aplicar · esc cerrar

## Generated lyrics folder
palette-lyrics-dir = Carpeta de letras…
lyrics-dir-title = Carpeta de letras generadas
lyrics-dir-using = Se usa:
lyrics-dir-none = ninguna
lyrics-dir-ok = Todo bien: las letras generadas se guardan acá.
lyrics-dir-hint = Se cambia con [lyrics] dir en config.toml; ketai mueve los archivos solo.
lyrics-dir-error-not-writable = No se puede escribir en { $configured }; se usa { $using }
lyrics-dir-error-not-found = No se puede crear { $configured }; se usa { $using }
lyrics-dir-error-no-space = No hay lugar en { $configured }; se usa { $using }
lyrics-dir-error-move-conflict = Algunos archivos ya existían en { $configured } y quedaron en la carpeta anterior
lyrics-dir-error-default-not-writable = No se puede escribir en ninguna carpeta de letras: la romanización solo dura esta sesión

## Japanese dictionaries
palette-dictionaries = Diccionarios…
dict-title = Diccionarios para romanizar japonés
dict-loading = Cargando…
dict-status-missing = No instalado
dict-status-preparing = Preparando…
dict-status-downloading = Descargando
dict-status-paused = Descarga pausada
dict-status-resuming = Reanudando…
dict-status-cancelling = Cancelando descarga…
dict-status-downloaded = Descargado (verificado)
dict-status-building = Compilando…
dict-status-unloading = Eliminando…
dict-status-installed = Instalado
dict-status-broken = Dañado: vuelve a descargarlo
dict-status-failed = Falló
dict-key-select = elegir
dict-key-install = descargar
dict-key-redownload = volver a descargar
dict-key-install-local = instalar zip local
dict-key-pause = pausar
dict-key-resume = reanudar
dict-key-cancel = cancelar
dict-key-remove = borrar
dict-key-close = cerrar
dict-error-network = Se perdió la conexión: la descarga quedó en pausa, pulsa p para reanudar
dict-error-no-local-zip = No hay ningún zip en la carpeta del diccionario
dict-tradeoff-unidic-2-1-2 = Más ligero pero menor precisión: descarga, disco y memoria mucho menores; lee peor palabras nuevas y nombres.
dict-tradeoff-unidic-3-1-1 = Más preciso pero más pesado: mejores lecturas de kanji y palabras nuevas; ocupa unas 3,5 veces más.
dict-sizes = Descarga { $download } · Disco { $disk } · RAM al romanizar { $ram }
dict-manual = Para instalarlo a mano, deja el zip oficial en { $dir } y pulsa m.
dict-local-zip = Hay un zip en la carpeta: pulsa m para instalarlo
dict-error-hash-mismatch = El archivo no coincide con el oficial (SHA-256); se borró
dict-error-no-space = No hay espacio en disco
dict-error-not-writable = No se puede escribir en la carpeta de diccionarios
dict-error-build-failed = No se pudo preparar el diccionario a partir del zip
dict-error-load-failed = El diccionario no se puede leer
dict-error-outdated = El diccionario es de otra versión de ketai: hay que volver a instalarlo
dict-error-io = Error de disco

## Dictionary in use
dict-key-use = usar
dict-in-use = En uso
notice-dictionary-not-saved = No se pudo guardar el diccionario elegido: { $error }

## Dictionaries popup, short trade-offs
dict-short-unidic-2-1-2 = Más liviano, menos preciso
dict-short-unidic-3-1-1 = Más preciso, más pesado

## Romanization toggle
lyrics-romanization = Romanización
lyrics-yes = sí

lyrics-paste-title = Agregar letra
lyrics-paste-empty = Pega la letra aquí con el atajo de pegar de tu terminal (por ejemplo ctrl+shift+v). TTML, LRC o texto plano.
lyrics-paste-replace = Esta canción ya tiene letra. Al guardar, la letra pegada reemplaza a la actual, junto con su romanización y sus traducciones.
lyrics-paste-showing = líneas { $from }–{ $to } de { $lines }
lyrics-paste-hints = ⏎ guardar · ↑↓ desplazar · ⌫ borrar · esc cancelar

# Sincronizar con el telefono
sync-title = Sincronizar con el teléfono
sync-empty = Todavía no hay nada para elegir: agregá carpetas a la biblioteca o creá una playlist.
sync-folders = Carpetas
sync-playlists = Playlists
sync-phone = Teléfono conectado ({ $peer })
sync-waiting = Esperando al teléfono… escaneá el código con ketai
sync-progress = { $files } canciones bajadas ({ $mb } MB)
sync-port-fallback = El puerto 47800 estaba ocupado: un firewall puede bloquear este
sync-closed = Apretá p para mostrar el código que escanea el teléfono (mismo Wi-Fi). O usá ketai sync --usb con cable.
sync-too-small = Agrandá la terminal para ver el código QR.
sync-saved = Selección guardada
palette-sync = Sincronizar con el teléfono…
sync-showing = { $from }–{ $to } de { $total }
sync-from-pc = Esta PC
sync-to-phone = Teléfono
sync-folders-in = Carpetas en { $dir }
sync-key-space = espacio
sync-key-mark = marcar
sync-key-save = guardar
sync-key-show-qr = mostrar QR
sync-key-new-qr = QR nuevo
sync-key-stop = dejar de compartir
sync-key-close = cerrar
sync-key-close-sharing = cerrar (sigue compartiendo)
group-count = { $count ->
    [one] Grupo · { $count } elemento
   *[other] Grupo · { $count } elementos
}
group-new-name = Nombre del grupo nuevo
playlist-image-path = Ruta de la imagen (jpg, png, webp; se recorta en cuadrado)
library-moving = moviendo · ⏎ soltar aquí · esc cancelar

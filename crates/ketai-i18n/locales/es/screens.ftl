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
library-create-hint = c crea una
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

service-binary-at = binario en { $path }
service-binary-missing = binario ketaid no encontrado
service-connected = Conectado a ketaid
service-starting = Iniciando ketaid…
service-starting-sub = La unidad está activa; esperando que responda
service-retrying-hints = reintentando automáticamente · q salir
service-not-running = El servicio ketaid no está corriendo
service-stopped-sub = Unidad ketaid.socket instalada pero inactiva
service-enabled = habilitada
service-start = Iniciar servicio
service-start-always = Iniciar siempre con la sesión
service-stopped-hints = ⏎ iniciar · e habilitar · r reintentar · q salir
service-not-installed = El servicio ketaid no está instalado
service-no-units = No hay unidades de systemd para ketaid
service-install = Instalar e iniciar
service-install-hints = ⏎ instalar e iniciar · r reintentar · q salir
service-unresponsive = ketaid no responde
service-unresponsive-sub = El proceso { $pid } no contesta por el socket de control
service-restart = Reiniciar
service-restart-hints = ⏎ reiniciar · r reintentar · q salir
service-no-systemd-sub = No hay systemd de usuario: se inicia en modo manual
service-start-hints = ⏎ iniciar · r reintentar · q salir
service-working = trabajando…
service-restart-confirm = ¿Reiniciar el proceso { $pid }?  y confirmar · esc cancelar
header-disconnected = ketaid sin conexión

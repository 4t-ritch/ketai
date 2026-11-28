# Actions, keys, service and status messages

## Descripciones de las acciones de [keys] (sin el prefijo de la vista)

action-toggle = Reproducir o pausar
action-next = Siguiente
action-previous = Anterior
action-seek-forward = Adelantar 5 s
action-seek-back = Retroceder 5 s
action-volume-up = Subir volumen
action-volume-down = Bajar volumen
action-mute = Silenciar
action-shuffle = Aleatorio
action-repeat = Repetición
action-devices = Salida de audio
action-folders = Carpetas de la biblioteca
action-favorite = Marcar como favorita
action-add-to-playlist = Agregar a una playlist
action-actions = Acciones y búsqueda rápida
action-quit = Salir
action-next-tab = Pestaña siguiente
action-prev-tab = Pestaña anterior
action-tab-now-playing = Ir a Reproduciendo
action-tab-lyrics = Ir a Letras
action-tab-library = Ir a Biblioteca
action-tab-search = Ir a Buscar
action-lyrics-layer = cambiar la capa principal
action-lyrics-translation = mostrar u ocultar la traducción
action-lyrics-offset-down = offset -50 ms
action-lyrics-offset-up = offset +50 ms
action-lyrics-mode = modo clásico o karaoke
action-lyrics-estimate = estimar tiempos por palabra
action-queue-move-up = subir la canción elegida
action-queue-move-down = bajar la canción elegida
action-queue-remove = quitar la canción elegida
action-queue-add-to-playlist = agregar la canción elegida a una playlist
# Descripcion con la vista donde vale, fuera de la lista agrupada.
action-in-lyrics = Letras: { $action }
action-in-queue = Cola: { $action }

## Lista de atajos y teclas repetidas

keys-title = Atajos de teclado
keys-group-global = En todas las vistas
keys-group-lyrics = En Letras
keys-group-queue = En Reproduciendo (cola)
keys-none = sin tecla
keys-footer = Ctrl+C siempre sale. Se cambian en [keys] de config.toml.
keys-scroll = { $at }/{ $total }   ↑ ↓ desplazar{"   "}
keys-close = esc cerrar
keys-quit = q salir
keys-space = Espacio
keys-dup-title = Teclas repetidas en config.toml
keys-dup-rule = Cada tecla tiene que ser de una sola acción.
keys-dup-fix = Corregí [keys] y guardá: ketai se desbloquea solo.
keys-dup-count = en { $count } acciones

## Pantalla de servicio

service-binary-at = binario en { $path }
service-binary-missing = binario ketaid no encontrado
service-connected = Conectado a ketaid
service-starting = Iniciando ketaid…
service-starting-detail = La unidad está activa; esperando que responda
service-starting-hints = reintentando automáticamente · q salir
service-not-running = El servicio ketaid no está corriendo
service-stopped-detail = Unidad ketaid.socket instalada pero inactiva{ $enabled ->
    [yes] {" "}(habilitada)
   *[no] {""}
} · { $binary }
service-stopped-hints = ⏎ iniciar · e habilitar · r reintentar · q salir
service-not-installed = El servicio ketaid no está instalado
service-not-installed-detail = No hay unidades de systemd para ketaid · { $binary }
service-not-installed-hints = ⏎ instalar e iniciar · r reintentar · q salir
service-unresponsive = ketaid no responde
service-unresponsive-detail = El proceso { $pid } no contesta por el socket de control
service-unresponsive-hints = ⏎ reiniciar · r reintentar · q salir
service-no-systemd-detail = No hay systemd de usuario: se inicia en modo manual · { $binary }
service-no-systemd-hints = ⏎ iniciar · r reintentar · q salir
service-button-start = Iniciar servicio
service-button-enable = Iniciar siempre con la sesión
service-button-install = Instalar e iniciar
service-button-restart = Reiniciar
service-working = trabajando…
service-confirm-restart = ¿Reiniciar el proceso { $pid }?  y confirmar · esc cancelar
service-error-no-binary = no se encontró el binario ketaid
service-error-launch = no se pudo lanzar ketaid: { $error }
service-error-setsid = setsid terminó con { $status }
service-error-no-bus = no hay bus de sesión de D-Bus
service-error-no-home = HOME no está definido

## Avisos

notice-needs-kitty = ketai necesita una terminal con el protocolo de gráficos de kitty (kitty, Ghostty, WezTerm, Konsole o herdr dentro de una de ellas).
    Para usarlo igual sin carátulas: KETAI_NO_IMAGES=1 ketai
notice-mode-not-saved = No se pudo guardar el modo en config.toml: { $error }
notice-invalid-name = Nombre inválido: no puede estar vacío, empezar con . ni tener /
notice-playlist-exists = Ya existe «{ $name }»
notice-playlist-created = Playlist «{ $name }» creada
notice-cannot-remove-current = Es la que suena: pasá a la siguiente para cambiarla
notice-removed-from = Quitada de «{ $name }»
notice-remove-failed = No se pudo quitar: { $error }
notice-added-to = Agregada a «{ $name }»
notice-add-failed = No se pudo agregar: { $error }

## Salida de audio

app-output-default = Default
app-output-none = No device
app-output-system-default = Predeterminado del sistema

[English](../protocol.md) | **Espanol**

# Protocolo IPC de ketai - v1 (borrador)

Este documento es el contrato entre `ketaid` (el daemon) y todos los clientes
(clientes de terminal y moviles, scripts de waybar, GUIs). Cualquier implementacion del core (Rust o C)
es correcta si y solo si cumple este documento y pasa la suite de conformidad.

Los nombres de metodos, eventos y campos JSON se mantienen en ingles porque
son parte del contrato.

## 0. Inicio rapido: hablar con el daemon

El daemon escucha en un socket Unix. Cada mensaje es una linea de JSON: se
manda un pedido con un `id` y el daemon responde con el mismo `id`.

Con `socat`, de forma interactiva:

```sh
socat - UNIX-CONNECT:"$XDG_RUNTIME_DIR/ketai/ctl.sock"
```

Despues se escribe un pedido por linea:

```json
{"id": 1, "method": "daemon.hello", "params": {"client": "mi-script", "protocol": 1}}
{"id": 2, "method": "player.state"}
{"id": 3, "method": "player.toggle"}
{"id": 4, "method": "events.subscribe", "params": {"topics": ["player"]}}
```

El daemon responde cada uno en su propia linea:

```json
{"id": 1, "result": {"server": "ketaid", "protocol": 1, "version": "0.1.0"}}
{"id": 2, "result": {"status": "playing", "track": {"title": "...", "...": "..."}, "position_ms": 53400, "volume": 0.8, "muted": false, "repeat": "off", "shuffle": false, "output": null}}
{"id": 3, "result": {}}
{"id": 4, "result": {}}
{"event": "player.state", "data": {"status": "paused", "...": "..."}}
```

Despues de `events.subscribe` llegan los eventos (`{"event": ..., "data":
...}`, sin `id`) cada vez que algo cambia.

Lo mismo en Python, sin dependencias:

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
    while True:  # se saltean los eventos hasta que llega la respuesta
        msg = json.loads(f.readline())
        if msg.get("id") == next_id:
            if "error" in msg:
                raise RuntimeError(msg["error"])
            return msg["result"]

request("daemon.hello", {"client": "mi-script", "protocol": 1})
state = request("player.state")
print(state["status"], (state["track"] or {}).get("title"))  # track es null si no hay nada cargado
request("queue.add", {"uris": ["file:///home/yo/music/cancion.flac"]})
```

El resto de este documento describe cada mensaje en detalle.

## 1. Transporte

| Canal        | Ruta                                 | Formato                          |
|--------------|--------------------------------------|----------------------------------|
| Control      | `$XDG_RUNTIME_DIR/ketai/ctl.sock`    | JSON delimitado por saltos de linea |
| Visualizador | `$XDG_RUNTIME_DIR/ketai/viz.sock`    | Frames binarios fijos (seccion 7) |

- Ambos son `AF_UNIX`, `SOCK_STREAM`, con permisos `0600`.
- Si `XDG_RUNTIME_DIR` no esta definido, el daemon se niega a iniciar.
- Los sockets pueden venir de systemd (socket activation); ver
  `docs/service.md`.
- Pueden conectarse muchos clientes a la vez. El daemon es el unico dueno de
  la salida de audio; los clientes nunca abren dispositivos de audio.

## 2. Framing (canal de control)

- Un objeto JSON por linea, UTF-8, terminado en `\n`.
- Los mensajes no pueden contener saltos de linea crudos (JSON los escapa).
- Longitud maxima de linea: 1 MiB. Una linea mas larga cierra la conexion con
  el error `-32600`.

## 3. Forma de los mensajes

**Peticion** (cliente -> daemon):
```json
{"id": 1, "method": "player.play", "params": {}}
```

**Respuesta** (daemon -> cliente, mismo `id`):
```json
{"id": 1, "result": {}}
{"id": 1, "error": {"code": -32601, "message": "method not found"}}
```
Algunos errores traen `error.data` con el detalle (por ejemplo `1009`); los
clientes que no lo usan lo ignoran.

**Evento** (daemon -> cliente, sin `id`, solo despues de `events.subscribe`):
```json
{"event": "track.changed", "data": {"track": { ... }}}
```

- `id` es un entero sin signo elegido por el cliente, unico por conexion.
- Las respuestas pueden intercalarse con eventos; el cliente las empareja por `id`.
- Las peticiones de un mismo cliente se ejecutan en el orden en que llegaron,
  aunque el cliente las envie sin esperar respuesta. Ejemplo: `queue.add`
  seguido de `queue.list` siempre ve las pistas agregadas. Las respuestas a
  un mismo cliente salen en ese mismo orden.
- Un cliente puede tener hasta 64 peticiones sin respuesta (la respuesta
  cuenta cuando ya se escribio en el socket). Al llegar a ese tope el daemon
  deja de leer su socket hasta que el cliente lea respuestas, y sus
  escrituras se bloquean. No se pierde ni se rechaza nada: un cliente que
  nunca lee simplemente queda frenado, sin hacer crecer la memoria del
  daemon.
- `params` puede omitirse cuando esta vacio.

## 4. Tipos de datos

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
- `album_artist`, `genre`, `year`, `track_number` y `disc_number` vienen de
  los tags (por ahora solo en resultados de biblioteca). `year` son los
  primeros cuatro digitos de la fecha; de "3/12" queda `3`.
- Los campos desconocidos valen `null`. Los clientes deben ignorar claves desconocidas.

**PlayerState**
```json
{
  "status": "playing",
  "track": { "...": "Track o null" },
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
- `output`: id del dispositivo, o `null` que significa "seguir el default del sistema".

**LyricsLayer** (una capa de letra disponible)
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
- `id`: identificador estable de la capa dentro de la pista. La capa
  original siempre tiene `id: "original"`. Las demas usan su etiqueta
  BCP 47 (ver seccion 11).
- `kind`: `"original"` | `"romanized"` | `"translation"`.
- `timing`: nivel de tiempo propio de la capa (ver seccion 11):
  `"none"` | `"line"` | `"word"` | `"word-paired"`.
- `format`: `"text"` | `"lrc"` | `"ttml"`.
- `origin`: `"sidecar"` (archivo local) | `"embedded"` (tags del audio) |
  `"generated"` (la genera ketai, ver "Romanizacion generada" en la seccion 11).

**LyricsPackage** (letra armada segun lo que pidio el cliente)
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
- `timing`: nivel de tiempo efectivo de `words` en este paquete. Es el de la
  capa principal, o `"word-estimated"` si el cliente lo pidio y la capa no
  tenia tiempo por palabra.
- `start_ms` / `end_ms` de cada linea vienen siempre de la capa original
  (ancla comun). Si la original no tiene tiempos (`timing: "none"`), son
  `null` y el paquete tiene `timing: "none"`.
- `end_ms` puede ser `null` si el formato no lo da; el cliente usa el
  `start_ms` de la linea siguiente. En LRC la linea termina donde empieza la
  siguiente, salvo con A2 (tiempo por palabra): la marca final `<mm:ss.xx>`
  despues de la ultima palabra tambien cierra la linea, asi no queda
  encendida mas de lo que se canta (igual que el `end` de TTML). Una marca
  sin texto (`[00:04.00]`) es una pausa: cierra la linea anterior y no es una
  linea.
- `text`: texto de la capa principal para esa linea.
- `words`: palabras de la capa principal con su propio tiempo, o `null` si
  `timing` es `"none"` o `"line"`. Cada palabra lleva el espacio que la sigue
  (`"kimi "`, `"no"`): uniendo las palabras se obtiene el texto de la linea.
- `secondary`: objeto `{id_de_capa: texto}` solo por linea, sin palabras.
  Una linea sin texto en una capa secundaria no tiene esa clave.
- `secondary_words`: objeto `{id_de_capa: [Word]}` con las palabras de las
  capas secundarias que tienen tiempos por palabra propios (por ejemplo una
  romanizacion generada), con los offsets ya aplicados, para que un cliente
  pueda animar un subtitulo. Las capas solo con tiempos por linea no
  aparecen.
- `agent` y `background` vienen de TTML (duetos y coros); en otros formatos
  son `null` y `false`.
- Los tiempos ya vienen con los offsets aplicados. Los campos de offset son
  informativos.
- La animacion por letra la calcula el cliente repartiendo el tiempo de cada
  palabra entre sus caracteres.

**Device**
```json
{"id": "alsa_output.usb-headset", "name": "USB Headset", "is_default": true}
```

## 5. Metodos

### Daemon
| Metodo            | Params | Resultado |
|-------------------|--------|-----------|
| `daemon.hello`    | `{"client": "my-client", "protocol": 1}` | `{"server": "ketaid", "protocol": 1, "version": "0.1.0"}` |
| `daemon.shutdown` | -      | `{}` |

Los clientes deben llamar primero a `daemon.hello`. Si la version de protocolo
no coincide, se devuelve el error `1000`.

### Reproductor
| Metodo                 | Params                   | Resultado     |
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

Reglas del reproductor:

- `player.play` con la cola vacia, o `player.next` sin pista siguiente,
  devuelven `1001`. Con la cola sin pista seleccionada, `player.play`
  reproduce la primera.
- `player.next` y `player.previous` mantienen el estado: si sonaba sigue
  sonando; si estaba en pausa queda en pausa al inicio de la nueva pista; si
  estaba detenido solo cambia la seleccion.
- `player.previous` reinicia la pista actual si ya sonaron mas de 3 segundos
  o si es la primera de la cola (sin `repeat: "queue"`).
- `player.seek` y `player.seek_relative` necesitan una pista cargada
  (`playing` o `paused`); si no, `1001`. La posicion se limita al rango
  `0`..`duration_ms`.
- `player.stop` deja la pista seleccionada y la posicion en `0`.
- `volume` fuera de `0.0`..`1.0` devuelve `-32602`. `muted` no cambia
  `volume`.
- Fin de pista: con `repeat: "track"` se repite; si no, pasa a la siguiente.
  Sin siguiente, el estado queda `stopped` con la ultima pista seleccionada.
- Si una pista no se puede reproducir, se salta a la siguiente. Si fallan
  todas las de la cola seguidas, el estado queda `stopped`.
- `queue.list` con `offset` y `limit` devuelve solo esa pagina de `tracks`;
  sin ellos devuelve la cola entera. `total` y `duration_ms` siempre son de
  la cola entera, y `offset` es el inicio usado (limitado a `total`). Los
  clientes con colas largas deberian pedir paginas.
- `queue.list` es siempre el orden de reproduccion, y todos los indices
  (`current`, `queue.jump`, `queue.remove`, `queue.move`) se refieren a el.
  Activar `shuffle` mezcla la cola en un orden nuevo con la pista actual
  primero; desactivarlo restaura el orden original y deja seleccionada la
  misma pista. Cada activacion mezcla de nuevo. Los dos cambios envian
  `queue.changed`. Con shuffle activo, `queue.add` inserta en la mezcla
  donde se pide y, en el orden original, justo despues de la pista que la
  precede en la mezcla; `queue.remove` quita de los dos ordenes;
  `queue.move` solo mueve dentro de la mezcla. Siguiente y anterior siguen
  la mezcla; con `repeat: "queue"` vuelve a empezar desde la primera pista
  de la misma mezcla.

### Cola
| Metodo         | Params                                          | Resultado |
|----------------|-------------------------------------------------|-----------|
| `queue.list`   | `offset`?, `limit`? (enteros)                   | `{"current": 2, "total": 2608, "offset": 0, "duration_ms": 612000000, "tracks": [Track]}` |
| `queue.add`    | `{"uris": ["file:///a.ogg", "file:///b.ogg"], "position": null}` | `{"added": 2}` |
| `queue.remove` | `{"indexes": [3, 5]}`                           | `{"removed": 2}` |
| `queue.move`   | `{"from": 3, "to": 0}`                          | `{}` |
| `queue.clear`  | -                                               | `{}` |
| `queue.jump`   | `{"index": 4}`                                  | `{}` |

- `queue.add` acepta una o varias `uris`. Se insertan juntas, en el orden
  enviado, a partir de `position`. `position: null` agrega al final.
- `uris` acepta `file://`, `http://` y `https://`.
- `queue.remove` acepta uno o varios `indexes`, sin repetidos, contados sobre
  la cola antes de quitar nada. Para uno solo: `{"indexes": [3]}`.
- Si se quita la pista que esta sonando, la reproduccion pasa a la siguiente
  que quede en la cola; si no queda ninguna, el estado pasa a `stopped`.
- `queue.add` y `queue.remove` son atomicas: ante una URI invalida o un
  indice fuera de rango o repetido, la cola no cambia.
- `queue.add` lee los metadatos de cada archivo local. Una URI con esquema
  no soportado devuelve `-32602`; un archivo inexistente o que no se puede
  decodificar devuelve `1003`. Las rutas `file://` admiten caracteres
  codificados con `%` (por ejemplo `%20` para un espacio).
- `queue.jump` selecciona la pista y la reproduce desde el principio.
- `queue.clear` deja el estado `stopped` y sin pista seleccionada.

### Playlists
| Metodo            | Params                                  | Resultado |
|-------------------|-----------------------------------------|-----------|
| `playlist.list`   | -                                       | `{"playlists": [{"name": "chill", "count": 12}]}` |
| `playlist.get`    | `{"name": "chill"}`                     | `{"name": "chill", "path": "/home/u/music/playlists/chill.m3u8", "tracks": [Track]}` |
| `playlist.cover`  | `{"name": "chill"}`                     | `{"path": "/run/user/1000/ketai/covers/pl_<hash>.jpg"}` o `{"path": null}` |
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

- `playlist.list` devuelve tambien `groups` (la misma lista que
  `group.list`), asi un cliente arma el arbol con un solo pedido.
- Cada playlist de `playlist.list` trae tambien `uid` (id estable, se
  mantiene al renombrar), `group` (uid de su grupo o `null`), `changed_at`
  (milisegundos de su ultimo cambio) e `image` (ruta absoluta, solo si
  tiene).
- Los grupos contienen playlists y otros grupos, sin limite de niveles. Un
  grupo no puede quedar dentro de si mismo ni de uno de sus grupos
  (`-32602`). Borrar un grupo mueve su contenido a su padre; no se pierde
  nada. Un grupo desconocido devuelve `1014`. Los cambios de grupos emiten
  `playlist.changed` con `"name": null`.
- `playlist.set_image` toma una imagen (`.jpg`, `.jpeg`, `.png`, `.webp`,
  hasta 10 MB) y guarda una copia cuadrada en la carpeta de datos de ketai,
  asi el original se puede mover o borrar. `crop` (`{"x", "y", "size"}`, en
  pixeles del original) elige el cuadrado; sin el, se usa el cuadrado mas
  grande centrado. Un recorte fuera de la imagen devuelve `-32602`. La copia
  mide como mucho 640 x 640 px, JPEG calidad 82 (liviana, perdida leve).
  `"path": null` quita la imagen.

- Las playlists viven en la base de ketai (`library.db`, ver biblioteca),
  que manda. Cada cambio es una transaccion y pasa por un solo thread: dos
  clientes que agregan a la misma playlist al mismo tiempo nunca pierden
  pistas. Una cancion puede estar en varias playlists, y varias veces en la
  misma.
- Favoritos es una playlist mas, llamada `Favoritos`, que en
  `playlist.list` trae `"kind": "favorites"` (las demas no traen `kind`). Se
  crea con el primer `favorites.set`. `favorites.set` con `favorite: true`
  la agrega si no estaba; con `false` la quita. `uri` y `favorite` son
  obligatorios (`-32602`). Emite `playlist.changed` con `Favoritos`.
- `playlist.add` con pistas que ya estan en la playlist: `duplicates`
  decide. `"ask"` (o sin el campo) no agrega nada y devuelve el error
  `1009` con `data: {"duplicates": [uris]}`, para que el cliente pregunte
  al usuario; `"add"` las agrega igual; `"skip"` agrega solo las que
  faltan (`added` cuenta las agregadas). Otro valor devuelve `-32602`.
- `playlist.remove` quita por posicion (`indexes`) o por cancion (`uris`:
  todas las copias de cada una); hay que dar uno de los dos (`-32602` si
  no, o si vienen ambos). `removed` cuenta las pistas quitadas; con `uris`
  que no estan, `removed: 0` y no cambia nada.
- `track.playlists` dice en que playlists esta una URI (sin Favoritos, por
  orden de nombre) y si es favorita.
- Cada playlist tiene una copia `.m3u8` en la carpeta de playlists,
  compatible con otros reproductores, que escribe ketai. La carpeta es `[playlists] dir` de
  `config.toml` (ver `docs/config.md`) o, si no esta, `XDG_MUSIC_DIR/playlists`
  (`XDG_MUSIC_DIR` del entorno, de `~/.config/user-dirs.dirs` o `~/music`).
  Se resuelve en cada operacion, asi un cambio en `config.toml` se aplica sin
  reiniciar, y se crea si no existe. `playlist.get` devuelve en `path` la
  ruta del archivo. Las pistas locales se guardan como rutas absolutas. Un
  `.m3u8` nuevo copiado a esa carpeta se importa como playlist; al leerlo se
  aceptan rutas absolutas, rutas relativas a la carpeta y URIs. Un archivo
  de una playlist que ya existe, editado o borrado a mano, se vuelve a
  escribir desde la base. Si cambia la carpeta, todas las playlists se
  copian a la nueva. La primera vez, las playlists que ya estaban en la
  carpeta se importan.
- Al modificar una playlist se reescribe el archivo solo con las rutas: se
  pierden comentarios y lineas `#EXTINF` que tuviera un `.m3u8` creado por
  otro programa.
- Solo se reconocen archivos con extension `.m3u8` en minusculas.
- El nombre es tambien el del archivo: no puede estar vacio, empezar con `.`
  ni contener `/`. Un nombre invalido devuelve `-32602`.
- `playlist.save` crea la playlist o reemplaza la existente. Con
  `from_queue: false` queda vacia.
- `playlist.rename` a un nombre que ya existe devuelve `1008`.
- `playlist.get` muestra tambien las pistas cuyo archivo ya no existe, con
  los metadatos en `null`.
- `playlist.cover` devuelve una caratula generada para una playlist sin
  `image` propia, asi todos los clientes muestran la misma: un collage 2x2
  con las portadas de las 4 canciones agregadas mas recientemente (el final
  de la lista), o la portada de la mas reciente si no se juntan 4 portadas
  distintas. Las portadas casi iguales (versiones de la misma cancion)
  cuentan una vez. Es un JPEG de 720x720 en la carpeta de portadas, que solo
  se vuelve a armar cuando cambian esas canciones; `null` si ninguna cancion
  tiene portada.
- `playlist.load` agrega a la cola solo las pistas que se pueden reproducir.
  Con `replace: true` vacia la cola antes y deja el estado `stopped`; con
  `replace: false` agrega al final sin cambiar la reproduccion.
- `playlist.move` reordena la playlist: saca la pista en `from` y la inserta
  en `to`. Los indices se cuentan sobre la lista antes del movimiento.
- `playlist.transfer` pasa una o varias pistas de una playlist a otra:
  - `from_name` y `to_name` deben ser distintos (`-32602`); para reordenar
    dentro de una playlist se usa `playlist.move`.
  - `indexes` son posiciones en el origen, sin repetidos. Las pistas llegan
    al destino en el orden de su posicion en el origen, no en el orden de
    la lista enviada.
  - `mode: "copy"` las deja en el origen y agrega copias en el destino.
  - `mode: "move"` las quita del origen y las agrega en el destino.
  - Si algun indice esta fuera de rango o repetido, no se transfiere ninguna
    y se devuelve el error `1002` o `-32602`.
  - `position: null` agrega al final del destino.
  - La operacion es atomica: si falla el destino, el origen no cambia.
  - Si `from_name` o `to_name` no existen, devuelve el error `1005`.
  - Emite `playlist.changed` para cada playlist modificada: con `copy` solo
    el destino.
  - Si con `move` falla la escritura del origen despues de escribir el
    destino, las pistas quedan en las dos playlists, la operacion devuelve
    error y se emite `playlist.changed` para el destino.
- `playlist.add` acepta una o varias `uris`. Se insertan juntas, en el orden
  enviado, a partir de `position`. `position: null` agrega al final.
- `playlist.remove` acepta uno o varios `indexes`, sin repetidos. Los indices
  se cuentan sobre la lista antes de quitar nada. Para un solo elemento se
  envia una lista de un item: `{"indexes": [3]}`.
- `playlist.add` y `playlist.remove` son atomicas: si una URI es invalida o
  un indice esta fuera de rango o repetido, la playlist no cambia.
- Indices fuera de rango devuelven el error `1002`.
- Cada cambio emite el evento `playlist.changed`.

### Letras (lyrics)
| Metodo              | Params                                   | Resultado |
|---------------------|------------------------------------------|-----------|
| `lyrics.layers`     | `{"track_id": "t_9f2c"}`                 | `{"layers": [LyricsLayer]}` (vacio si no hay letra) |
| `lyrics.get`        | `{"track_id": "t_9f2c", "primary": "ja-Latn-hepburn", "secondary": ["es"], "estimate_words": false}` | `LyricsPackage` o `null` |
| `lyrics.set_offset` | `{"track_id": "t_9f2c", "offset_ms": -250}` | `{}` |
| `lyrics.rescan`     | `{}`                                     | `{}` |
| `lyrics.dir`        | `{}`                                     | `LyricsDir` |
| `lyrics.import`     | `{"track_id": "t_9f2c", "text": "[00:01.00]..."}` | `{}` |

- En `lyrics.get`, `primary` es opcional (por defecto `"original"`),
  `secondary` es opcional (por defecto `[]`) y `estimate_words` es opcional
  (por defecto `false`).
- Un `id` de capa inexistente devuelve el error `1007`.
- La misma capa no puede estar en `primary` y en `secondary`; eso devuelve
  `-32602`.
- `lyrics.get` devuelve `null` si la pista no tiene letra.
- `track_id` debe ser una pista de la cola; si no, `-32602`. Las pistas
  remotas todavia no tienen letra (`layers` vacio y `get` en `null`).
- Solo se pueden pedir capas que `lyrics.layers` ofrece; una capa que existe
  pero no se pudo alinear tambien devuelve `1007`.
- `lyrics.set_offset` guarda el ajuste por archivo (URI), no por
  `track_id`: se recuerda en sesiones futuras aunque el id cambie. Se guarda
  en `$XDG_STATE_HOME/ketai/lyrics-offsets.json`. `offset_ms: 0` lo borra.
  Emite `lyrics.changed`.
- Las letras nunca se guardan en cache: cada `lyrics.layers` y `lyrics.get`
  vuelve a leer la carpeta de la pista, asi que un archivo de letra agregado
  con ketai abierto se encuentra sin reiniciar.
- El daemon revisa los archivos de letra de la pista actual cada 2 segundos
  (`KETAI_LYRICS_WATCH_MS` cambia el intervalo), por nombre, tamano, fecha y
  contenido. Si aparece o cambia un
  archivo de letra suyo, emite `lyrics.changed`. Si se borran sus archivos de
  letra, no: el cliente sigue con la letra que ya cargo hasta la proxima
  pista.
- `lyrics.import` guarda `text` como la letra de la pista (por ejemplo una
  letra pegada en un cliente). `text` puede ser TTML, LRC (con tiempos por
  linea o por palabra) o texto plano. Se guarda como TTML en la carpeta de
  letras (ver "Carpeta de letras: toda letra en TTML" en la seccion 11) y le
  gana a los archivos de letra junto al audio hasta que alguno cambie. Emite
  `lyrics.changed`. Un `text` sin lineas, sin `text` o una pista remota
  devuelven `-32602`.
- `lyrics.rescan` vuelve a buscar la letra de la pista actual y siempre emite
  `lyrics.changed` para ella (nada si no hay pista actual local). El resto de
  la cola no necesita nada: su letra se lee cuando empieza a sonar.

- `lyrics.dir` devuelve el estado de la carpeta de letras generadas:
  ```json
  {"configured": "/mnt/nas/lyrics", "using": "/home/me/ketai/lyrics",
   "error": {"code": "not_writable", "configured": "/mnt/nas/lyrics", "using": "/home/me/ketai/lyrics"}}
  ```
  `configured` es `[lyrics] dir` de `config.toml` (`null` si no esta),
  `using` la carpeta que se usa (`null` si no se puede usar ninguna) y
  `error` es `null` o dice por que no se usa la carpeta configurada. `code`
  es uno de `not_writable`, `not_found`, `no_space`, `move_conflict`,
  `default_not_writable`. Los clientes lo muestran traducido segun el codigo.
  Cuando el estado cambia el daemon emite `lyrics.dir` con el mismo objeto.

Ver la seccion 4 para los tipos y la seccion 11 para las reglas.

### Diccionarios (romanizacion japonesa)
| Metodo         | Params                     | Resultado |
|----------------|----------------------------|-----------|
| `dict.list`    | `{}`                       | `DictList` |
| `dict.install` | `{"id": "unidic-2.1.2"}`   | `{}` |
| `dict.install_local` | `{"id": "unidic-2.1.2"}` | `{}` |
| `dict.remove`  | `{"id": "unidic-2.1.2"}`   | `{}` |
| `dict.pause`   | `{"id": "unidic-2.1.2"}`   | `{}` |
| `dict.resume`  | `{"id": "unidic-2.1.2"}`   | `{}` |
| `dict.cancel`  | `{"id": "unidic-2.1.2"}`   | `{}` |

El japones se romaniza con un diccionario UniDic (NINJAL, fuente oficial).
Ninguno viene dentro del binario: ketai lo descarga solo cuando lo pides
(`dict.install`), o dejas el zip oficial a mano en la carpeta del
diccionario y lo instalas con `dict.install_local`. Se ofrecen dos versiones y eliges tu:

| `id` | Zip | Descarga | Disco | RAM al romanizar | Que se gana y que se pierde |
|------|-----|----------|-------|------------------|-----------------------------|
| `unidic-2.1.2` | `unidic-mecab-2.1.2_src.zip` | 141 MB | 199 MB | ~220 MB | mas ligero pero menor precision |
| `unidic-3.1.1` | `unidic-cwj-3.1.1.zip` | 551 MB | 717 MB | ~730 MB | mas preciso pero mas pesado |

`DictList`:

- `active` es la version instalada que se usa para romanizar japones (`null`
  si no hay ninguna): `[lyrics] japanese_dictionary` de `config.toml` si esa
  version esta instalada; si no, `unidic-3.1.1`; si no, cualquiera
  instalada. Cada entrada tambien tiene `"active": true|false`. Cambiar la
  version en uso vuelve a hacer las romanizaciones en japones (el archivo
  generado guarda que diccionario lo hizo).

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

- `status` es uno de:
  - `missing`: no instalado, nada descargado.
  - `preparing`: aceptado y esperando su turno (solo se descarga o compila
    un diccionario a la vez; los demas esperan aqui) o verificando un zip
    dejado a mano.
  - `downloading`: estan llegando bytes.
  - `paused`: hay un `<id>.zip.part` en disco y nada en curso. Una
    descarga a medias siempre gana: nunca se muestra como `installed`. Es el estado
    despues de `dict.pause`, cuando se acaban los reintentos automaticos
    (`error: "network"`) y despues de reiniciar el daemon con una descarga a
    medias.
  - `resuming`: reconectando para seguir desde el archivo parcial (despues
    de `dict.resume` o de un reintento automatico).
  - `cancelling`: se acepto `dict.cancel`; se esta borrando el archivo
    parcial.
  - `downloaded`: llego el zip completo y su SHA-256 coincide; la
    compilacion empieza enseguida.
  - `building`: compilando `system.dic` desde el zip.
  - `unloading` (se muestra como "Eliminando..."): `dict.remove`, o volver a
    instalar un diccionario instalado, espera a que el romanizador lo suelte
    de memoria; despues se borran sus archivos. Mientras tanto no se vuelve
    a cargar: una romanizacion japonesa que lo necesite no se hace (o usa
    otra version instalada).
  - `installed`, `broken` (ver `error`) o `failed`: el ultimo intento fallo
    y no se pudo conservar nada; `error` dice por que.
- `progress` es `{"done", "total", "bytes_per_sec"}` (bytes) mientras esta
  `downloading`, `resuming`, `cancelling` o `paused`; si no, `null`.
  `bytes_per_sec` es `0` cuando no llega nada.
- `error` es `null` o el codigo del ultimo fallo: `network`,
  `hash_mismatch`, `no_space`, `not_writable`, `build_failed`,
  `load_failed` (el archivo compilado no se puede leer), `outdated`
  (compilado con otra version de vibrato), `io`. Un fallo nunca vuelve a
  `missing` en silencio: queda como `failed` (o `paused` si es `network`)
  con su codigo hasta la siguiente instalacion, cancelacion o borrado. Los
  clientes lo muestran traducido segun el codigo; `no_local_zip` indica que
  el zip puesto a mano desaparecio antes de que corriera `dict.install_local`.
- `local_zip` es `true` cuando la carpeta (`path`) tiene un zip puesto a
  mano (`<id>.zip` o el nombre oficial del archivo). Todavia no esta
  verificado.
- `dict.install` responde al instante y trabaja en segundo plano (su propio
  thread): siempre descarga `url` (nunca usa un zip puesto a mano) a
  `<id>.zip.part`, verificando el SHA-256 mientras llega, y solo lo conserva
  si coincide. Si no coincide se borra el archivo y el estado es `failed`
  con `hash_mismatch`. Despues de compilar se borra el zip: solo quedan
  `system.dic` y `meta.json`. El mismo metodo vuelve a descargar un
  diccionario `installed` o `broken` y continua uno `paused`. Mientras esta
  en cola o en curso, otro `dict.install`, `dict.install_local` o
  `dict.remove` del mismo devuelve `1011`; uno de otro diccionario queda en
  cola.
- `dict.install_local` instala desde el zip puesto a mano en la carpeta,
  verificando el mismo SHA-256 (un zip que no coincide se borra, `failed`
  con `hash_mismatch`). Sin zip devuelve `1013`.
- Volver a instalar un diccionario `installed` o `broken` (con cualquiera de
  los dos metodos) primero lo quita: espera en `unloading` hasta que no
  este cargado, borra `system.dic`, `meta.json` y `broken`, y luego descarga
  o instala como siempre. Nunca conviven un diccionario instalado y una
  descarga a medias del mismo, asi que nunca esta dos veces en disco.
- Una descarga sigue desde un `<id>.zip.part` existente con
  `Range: bytes=<tamano>-`: primero se vuelve a calcular el hash de los
  bytes que ya estan en disco. Si el servidor responde `200` en vez de
  `206`, la descarga empieza de cero. Ninguna lectura bloquea mas de 5 s,
  asi pausar y cancelar funcionan aunque el servidor deje de enviar.
- Perdida de conexion: hasta 3 reintentos automaticos (a los 2 s, 5 s y
  15 s, estado `resuming`), cada uno sigue con `Range`. Un reintento que
  recibio bytes reinicia la cuenta. Si se acaban, el estado queda `paused`
  con `error: "network"`; `dict.resume` sigue despues.
- `dict.pause`, `dict.resume` y `dict.cancel` responden `{}` al instante y
  actuan en segundo plano (la descarga lo revisa entre bloques, asi que en
  pocos segundos como mucho):
  - `dict.pause` detiene una descarga `preparing`, `downloading` o
    `resuming` y conserva `<id>.zip.part` (`paused`). Sobre una ya `paused`
    no hace nada.
  - `dict.resume` continua una descarga `paused` (o deshace una pausa que
    aun no se aplico).
  - `dict.cancel` detiene la descarga, borra `<id>.zip.part` y vuelve a
    `missing` (pasando por `cancelling`). Sin nada en curso, borra el
    archivo parcial y limpia el ultimo error.
  - La compilacion no se puede pausar ni cancelar: durante `downloaded` o
    `building`, `dict.pause` y `dict.cancel` devuelven `1011`. `dict.pause`
    o `dict.resume` sin una descarga sobre la que actuar (por ejemplo
    `missing` o `installed`) devuelven `1012`.
- `dict.remove` borra la carpeta del diccionario. Si en ese momento esta
  cargado, responde `{}` al instante, muestra `unloading` hasta que se
  suelte de memoria y entonces lo borra (`missing`).
- Un `id` desconocido devuelve `1010`.
- Cada cambio de estado, y el progreso como mucho cada 250 ms, emite
  `dict.changed` (tema `lyrics`) con el mismo objeto que `dict.list`. Cuando
  un diccionario queda instalado, el daemon tambien emite `lyrics.changed`
  de la pista actual, asi una cancion en japones se romaniza sin reiniciar.
- Con los dos instalados se usa `unidic-3.1.1`, salvo que `config.toml`
  diga `[lyrics] japanese_dictionary = "unidic-2.1.2"`. El diccionario se
  carga solo mientras se romaniza una cancion y se suelta despues.

### Biblioteca / origenes
| Metodo           | Params                            | Resultado |
|------------------|-----------------------------------|-----------|
| `library.scan`   | `{"path": "/home/u/Music"}` o `{}` (todas las carpetas) | `{"job": "j_1"}` (progreso via eventos) |
| `library.folders` | -                                | `{"folders": [{"path": "/home/u/Music", "tracks": 1204}]}` |
| `library.add_folder` | `{"path": "/home/u/Music"}`   | `{}` |
| `library.remove_folder` | `{"path": "/home/u/Music"}` | `{}` |
| `library.search` | `{"query": "illit", "limit": 50}` | `{"tracks": [Track]}` |
| `library.groups` | `{"by": "artist"}` | `{"groups": [{"name": "ILLIT", "count": 12}]}` |
| `library.tracks` | `{"by": "artist", "name": "ILLIT", "offset": 0, "limit": 200}` | `{"tracks": [Track], "total": 12}` |

### Sincronizacion con el telefono
La copia en el telefono de las carpetas y playlists elegidas (ver [sync.md](sync.md) y [config.md](config.md#sync)). La identidad es el SHA-256 del contenido, pero el
manifiesto tiene una entrada por archivo: la misma cancion en dos carpetas de
la PC son dos entradas con el mismo `hash` y distinto `file`, y el telefono
guarda cada una en su ruta relativa dentro de `music/`.

| Metodo          | Params | Resultado |
|-----------------|--------|-----------|
| `sync.options`  | - | `{"folders": [{"path": "/home/u/Music/kpop", "tracks": 12}], "playlists": [{"name": "Favoritos", "tracks": 40}]}` (lo que se puede elegir) |
| `sync.selection` | - | `{"folders": ["/home/u/Music/kpop"], "playlists": ["Favoritos"]}` |
| `sync.select`   | `{"folders": ["/carpeta/absoluta"], "playlists": ["nombre"]}` (reemplaza toda la seleccion) | `{}` |
| `sync.plan`     | - | `{"manifest": Manifest, "files": [{"hash": "...", "path": "/abs/cancion.ogg", "lyrics": "/abs/cancion.ttml" o null}]}` |
| `sync.pair`     | `{"minutes": 10}` (1 a 60, opcional) | `PairingStatus` de la ventana nueva |
| `sync.pairing`  | - | `PairingStatus` (`{"open": false}` sin ventana) |
| `sync.unpair`   | - | `{"closed": true}` |

`PairingStatus` mientras esta abierta: `{"open": true, "id": 1, "uri": "ketai-sync://192.168.1.5:47800?token=...", "host": "192.168.1.5", "port": 47800, "port_fallback": false, "token": "...", "expires_in_s": 598, "peer": "192.168.1.7" o null, "served": {"files": 3, "bytes": 18900000}}`.
Despues de cerrarse: `{"open": false, "id": 1}`.

Errores de `sync.select`: `-32602` con `folders must be absolute paths`,
`folders must be a list of strings` o `unknown playlist: <name>`.
Errores de `sync.pair`: `-32602` con `minutes must be between 1 and 60` o
`nothing selected: choose folders or playlists to sync first`.

`sync.pair` abre un servidor HTTP en la red local hasta que
pasan `minutes` sin pedidos con el token (nunca mientras se manda un
archivo; `expires_in_s` cuenta ese tiempo sin actividad) o se llama a
`sync.unpair`; abrir otro cierra el anterior. La ventana
es del daemon, no del cliente que la abrio: todos los clientes la ven
(`sync.pairing`, evento `sync.changed`) y cualquiera la puede cerrar. El
puerto es `47800` salvo que `[sync] port` diga otra cosa (ver
[config.md](config.md#sync)); `port_fallback` es `true` cuando estaba ocupado
y se usa otro libre. Solo responde a direcciones de la red local,
y cada pedido necesita `Authorization: Bearer <token>`. La primera direccion
que usa el token se queda con la ventana: otra recibe `401` aunque lo tenga.
El encabezado de cada pedido tiene que llegar en 10 segundos.

| Pedido | Respuesta |
|---|---|
| `GET /manifest` | el JSON del `Manifest`, rearmado con la biblioteca en cada pedido (incluye lo que se edito en la PC con la ventana abierta) |
| `GET /music/<hash>` | los bytes de la cancion; con `Range: bytes=N-` responde `206` desde el byte N (`416` si N pasa el final), para retomar una descarga cortada |
| `GET /lyrics/<hash>` | su TTML canonico |
| `GET /image/<hash>` | la imagen de una playlist (JPEG) |
| `GET /tags/<hash>` | los tags actuales de la cancion como `Tags` (abajo), leidos del archivo en ese momento |

| `POST /upload/check` | cuerpo `{"hashes": ["..."], "sizes": {"<hash>": 6312179}}` (`sizes` opcional) -> `{"missing": ["..."]}`: las canciones que la PC no tiene (por hash, por el mismo audio, o por un archivo de la biblioteca con ese tamano y hash) |
| `GET /upload/<hash>` | `{"have": false, "offset": 1048576}`: desde donde sigue una subida cortada |
| `PUT /upload/<hash>?name=<archivo>&size=<bytes>[&dir=<carpeta>]` | cabecera `Upload-Offset: N`, cuerpo desde el byte N. `200 {"offset": N}` mientras falta, `201 {"file": "song.ogg"}` cuando queda en `~/ketai/mobile/` (con `dir`, `{"file": "kpop/song.ogg"}` en esa subcarpeta); `409 {"have": true}` o `409 {"offset": N}` (offset equivocado), `413` muy grande, `400` nombre o `dir` invalido, `422` el hash no coincide (la parte se descarta) |
| `PUT /image/<hash>` | una imagen de playlist (comprobada, hasta 10 MB) -> `201` |
| `POST /meta` | las playlists, grupos y favoritos del telefono (abajo) |
| `POST /plays` | el historial de reproducciones del telefono y el de la PC a cambio (abajo) |
| `POST /tags` | tags editados en el telefono (abajo) |

Sin token o con uno equivocado responde `401`; cualquier otra cosa, `404`.
Las canciones se escriben en `~/ketai/mobile/.uploads/<hash>.part`, se
comprueban y despues se ubican con un nombre nuevo: nunca se sobrescribe un
archivo. Las partes sin tocar por una semana se borran. Los hashes son
SHA-256 en minusculas.

`dir` es opcional: la carpeta de la cancion relativa a `music/` del telefono
(`kpop/Japanese`, separada con `/` y codificada para URL). La PC la crea bajo
`~/ketai/mobile/`, limpia cada tramo como el nombre de una carpeta de la
biblioteca (los caracteres que Android o FAT rechazan, y un punto inicial,
pasan a `_`) y elige el nombre del archivo dentro de esa carpeta, asi que el
mismo nombre en otra carpeta no choca. Una ruta absoluta, `..`, `.`, un tramo
vacio o una barra invertida da `400` y no se escribe nada. Sin `dir` (un
telefono de antes de las carpetas, o una cancion directamente en `music/`) la
cancion queda directo en `~/ketai/mobile/`, como siempre.

Cuerpo de `POST /meta`: `{"meta": Meta, "last_sync": 1764650000000, "songs": {"<uid de playlist>": ["<hash>"]}, "favorites": ["<hash>"], "choices": [{"kind": "playlist", "uid": "...", "side": "phone"}], "seen": ["<uid>"], "apply": true}`.
`Meta` tiene la misma forma que `meta` mas abajo. Sin `apply` no cambia nada
y la respuesta es `{"conflicts": [{"kind": "playlist", "uid": "...", "pc": {...}, "phone": {...}, "winner": "phone"}]}`
(`winner` es el lado mas reciente). Con `apply` la PC une, junta las
canciones (los hashes desconocidos quedan afuera), suma `favorites` a sus
favoritos (solo agrega) y responde `{"conflicts": [...], "meta": Meta}`, el
estado unido que guarda el telefono. `seen` lista los conflictos que se
mostraron al usuario: si aparece otro, la respuesta es `422 {"error": "the playlists changed during the sync: sync again"}`
y no cambia nada. Los favoritos y las playlists reservadas de la PC nunca se
renombran ni se borran desde el telefono.

Cuerpo de `POST /plays`: `{"device": "<id del dispositivo del telefono>", "after": 0, "limit": 500, "plays": [Play]}`.
Un `Play` es un evento inmutable: `{"id": "<dispositivo>:<n>", "device": "...", "song_hash": "..." | null, "file_name": "cancion.ogg", "title": "..." | null, "artist": "..." | null, "started_at": 1764650000000, "tz_offset_min": -180 | null, "listened_ms": 61000, "duration_ms": 200000 | null, "ending": "completed" | "skipped" | "stopped", "context_kind": "playlist" | null, "context_id": "<uid>" | null}`
(`started_at` son milisegundos UTC). La PC une `plays` (si ya tiene el `id`
de una, la ignora: repetir un pedido no agrega nada) y responde
`{"plays": [Play], "cursor": 42, "more": false, "merged": 3}`: las
reproducciones de la PC despues de su propio cursor `after` (0: desde el
principio), menos las de `device`, hasta `limit` (la PC lo acota a 1000).
`cursor` es lo que se manda como `after` la proxima vez y `more` avisa que
quedan: se vuelve a pedir mientras sea `true`. La PC no guarda estado por
telefono. La PC tambien anota sus propias reproducciones, en
`~/.local/share/ketai/history.db`, por ahora sin `context_*`. El cuerpo es de
hasta 8 MB; uno mal formado recibe `400`.

Las busquedas viajan en el mismo pedido. El cuerpo agrega
`"searches_after": 0, "searches": [Search]`, donde un `Search` es
`{"id": "<dispositivo>:<n>", "device": "...", "query": "twice", "searched_at": 1764650000000, "tz_offset_min": -180 | null}`.
Cada busqueda es un registro aparte, aunque el texto se repita (el resumen
del ano las cuenta). La PC las une como las reproducciones y la respuesta
agrega `"searches": [Search], "searches_cursor": 7, "searches_merged": 2`:
las busquedas despues de `searches_after`, menos las de `device`, hasta
`limit`. `more` es `true` mientras queden reproducciones o busquedas. Un
telefono que no manda `searches_after` no recibe claves `searches*`. Cada
dispositivo muestra como recientes solo sus propias busquedas; quitar una o
borrarlas es local y nunca viaja.

Cuerpo de `POST /tags`: `[{"hash": "<hash de la PC al editar>", "audio_id": "a1:ogg:...", "base": Tags, "tags": Tags, "at": 1764650000000}]`,
hasta 32 MB. `Tags` es `{"title", "artist", "album", "album_artist", "genre", "year", "track", "cover"}`
(todos opcionales; `cover` es la portada en base64). Por cada edicion la PC
busca el archivo que sirvio con ese `hash`, verifica que el audio sea el mismo
(`audio_id`) y une campo por campo contra `base`: un campo que cambio un solo
lado toma ese lado; uno que cambiaron los dos toma el mas nuevo (`at` contra
la fecha de modificacion del archivo). El audio nunca se toca. La respuesta es
`{"applied": ["<hash>"], "missing": ["<hash>"]}`; el telefono guarda las
ediciones `missing` para la proxima sincronizacion.

`audio_id` (opcional en cada cancion; una PC de antes no lo manda) es el hash
del audio solo, sin tags, asi no cambia al editar tags en ningun lado. Si el
`hash` de una cancion cambio pero su `audio_id` es una cancion que el telefono
ya tiene, el telefono copia los tags (`GET /tags/<hash>`) en vez de bajar la
cancion de nuevo. Si el manifiesto anterior del telefono no tiene `audio_id`
(vino de una PC de antes), el mismo nombre de archivo cuenta como la misma
cancion: el telefono verifica el audio antes y la baja si es otro. Por USB la
cancion se copia entera.

`Manifest` (version 2; el telefono rechaza cualquier otra version): `file` es la ruta relativa dentro de `music/` (`<carpeta>/<nombre del archivo>`, separadores `/`, nunca absoluta; se descartan las partes vacias, `.` y `..` de la carpeta; en carpetas y nombres de archivo `\ : * ? " < > |` y los caracteres de control pasan a `_`, y un `.` al inicio pasa a `_`) y `folders` tiene solo la carpeta de origen de esa entrada. Dos archivos distintos con el mismo nombre en la misma carpeta (sin distinguir mayusculas) llevan `(<primeros 8 caracteres del hash>)` antes de la extension. `{"version": 2, "tracks": [{"hash": "...", "file": "kpop/cancion.ogg", "size": 6312179, "folders": ["kpop"], "lyrics": true, "audio_id": "a1:ogg:..."}], "playlists": [{"name": "mix", "tracks": ["<hash>"]}], "playlist_priority": "phone"}`.
`playlist_priority` (solo en lo que sirve `GET /manifest`) es el
`[sync] playlist_priority` de la PC, asi el telefono une sus playlists igual que una sincronizacion por USB.
`meta` (opcional; una PC de antes de los grupos de playlists no lo manda):
`{"playlists": [{"uid": "...", "name": "mix", "group": "<uid>", "image": "<hash>", "changed_at": 1764650000000}], "groups": [{"uid": "...", "name": "Gym", "parent": null, "changed_at": 1764650000000}], "tombstones": [{"kind": "playlist", "uid": "...", "deleted_at": 1764650000000}]}`.
Trae todos los grupos, las playlists elegidas con su grupo e imagen (se
baja con `GET /image/<hash>`) y lo borrado, asi el telefono arma el mismo
arbol. Lo que se cambio en el telefono desde la ultima sincronizacion se
mantiene alli.
`file` es unico dentro de `music/` en el telefono: otra cancion con el mismo
nombre lleva el inicio de su hash (`cancion (1a2b3c4d).ogg`).

### Respaldos
Un zip portable con las playlists, letras e historial del usuario, en
`~/ketai/backups/ketai-backup-<ms>.zip`. La app del telefono escribe el mismo
formato en `ketai/backups/` del telefono, asi un zip hecho en un dispositivo se
importa en el otro. La musica y las caches no van.

| Metodo          | Params | Resultado |
|-----------------|--------|-----------|
| `backup.export` | - | `{"path": "/home/u/ketai/backups/ketai-backup-1765240000000.zip", "playlists": 12, "lyrics": 60}` |
| `backup.import` | `{"path": "/abs/backup.zip"}` | `{"playlists": 3, "missing": 2, "lyrics": 5, "plays": 140}` |

- Las playlists guardan el nombre de archivo de cada cancion, no su ruta: al
  importar se busca la cancion con ese nombre en la carpeta de musica. Las que
  no estan se cuentan en `missing` y quedan fuera.
- Importar solo suma: las canciones que le faltan a una playlist van al final,
  las letras que no existen se copian junto a su cancion (donde el daemon las
  genera) y las reproducciones se unen al historial. No se borra ni se
  reordena nada, asi importar dos veces el mismo zip no cambia nada.
- `playlists` cuenta las playlists creadas o ampliadas; `plays`, las
  reproducciones nuevas.
- Los archivos en `extras/<carpeta>/<archivo>` son de un solo cliente (por
  ejemplo los perfiles del ecualizador del telefono en `extras/eq/`). El
  daemon no guarda extras y los ignora al importar.
- Errores de `backup.import`: `-32602` con `path is required`; `-32603` si el
  archivo no se puede leer, no es un respaldo de ketai o es de una version mas
  nueva.

### Cache
| Metodo        | Params | Resultado |
|---------------|--------|-----------|
| `cache.info`  | -      | `{"path": "...", "size_bytes": 1048576, "entries": 12, "limit_bytes": 2147483648}` |
| `cache.clear` | -      | `{"freed_bytes": 1048576}` |

### Caratulas
| Metodo        | Params                   | Resultado |
|---------------|--------------------------|-----------|
| `track.cover` | `{"track_id": "t_9f2c"}` | `{"path": "/run/user/1000/ketai/covers/t_9f2c.jpg", "mime": "image/jpeg"}` |
| `track.cover` | `{"uri": "file:///music/song.flac"}` | igual; el archivo se llama `u_<hash>` |

Las caratulas se escriben en disco y se devuelve la ruta; nunca se envian
embebidas en base64.

Reglas de biblioteca, caratulas y cache (v1, solo archivos locales):

- Las carpetas propias de ketai, `~/ketai/music` (tu musica) y
  `~/ketai/mobile` (las canciones que llegan del telefono), siempre son
  carpetas de la biblioteca: el daemon las crea al arrancar y
  `library.folders` las lista primero. No se pueden quitar (`remove_folder`
  devuelve `-32602` con `ketai's own folders cannot be removed`); cualquier
  otra carpeta se agrega y se quita como siempre.
- Las carpetas de la biblioteca se guardan junto al indice. `add_folder`
  recibe una carpeta absoluta existente (`-32602` si no); agregarla dos veces
  no hace nada. `remove_folder` de una carpeta que no esta devuelve
  `-32602` y, si esta, saca del indice sus canciones. Los dos emiten
  `library.changed` (topico `library`).
- `library.scan` con `path` recibe una carpeta absoluta existente; si no,
  `-32602`. Sin `path` escanea todas las carpetas de la biblioteca en un
  solo trabajo (`-32602` si no hay ninguna).
  Responde enseguida con el `job` y escanea en segundo plano, recursivo,
  sin seguir carpetas enlazadas. Los candidatos son los archivos con
  extension de audio (`flac`, `mp3`, `m4a`, `mp4`, `aac`, `ogg`, `oga`,
  `opus`, `wav`); los que no se pueden reproducir no entran al indice.
- `library.progress` llega al empezar (`done: 0`), como maximo cada 200 ms
  y al final con `done == total`. El evento final llega cuando el indice ya
  esta actualizado: una busqueda hecha al recibirlo ya ve las pistas.
- Volver a escanear una carpeta reemplaza todo lo indexado bajo ella (lo
  borrado desaparece al terminar). Lo leido se guarda por tandas de 200
  pistas mientras escanea: si el daemon se corta a mitad, lo guardado
  queda. El indice y las carpetas se guardan en una base
  SQLite, `$XDG_DATA_HOME/ketai/library.db`, y sobreviven a reinicios.
  Cada cambio es una transaccion y los pedidos de todos los clientes pasan
  por un solo thread: dos clientes al mismo tiempo nunca se pisan. Si
  existe un `library.json` de una version anterior, se importa la primera
  vez que se crea la base (el archivo no se borra).
- `library.groups` agrupa la biblioteca por `artist`, `album`, `folder`
  (carpeta de cada archivo), `year` (como texto) o `genre`, en orden. Las
  pistas sin ese dato forman el grupo `name: null`, que va primero. Otro
  `by` devuelve `-32602`.
- `library.tracks` devuelve una pagina de pistas y el `total`. Sin `by`, de
  toda la biblioteca, por ruta. Con `by`, `name` es obligatorio (`null` es
  el grupo sin dato); en un album van por disco y numero de pista.
  `offset` arranca en 0 y `limit` va de 1 a 5000 (200 por defecto).
- `library.search`: `query` es obligatorio. Cada palabra debe aparecer, en
  cualquier parte (no solo al principio), en el titulo, artista, album, artista
  del album, genero, ano o nombre de archivo. No importan las mayusculas ni las marcas: "cancion"
  encuentra el titulo con la o acentuada y "nino" el que tiene enie, y al
  reves (acentos, dieresis, virgulilla, cedilla; ademas U+00DF = ss,
  U+00E6 = ae, U+0153 = oe, U+00F8 = o, U+0142 = l, U+0111 = d). Las marcas de
  otras escrituras se respetan porque cambian la palabra (el dakuten
  japones, U+3099: "ga" no es "ka").
  `""` devuelve todo. `limit` (por defecto 50) debe ser un entero positivo.
  Los resultados van ordenados por ruta y su `id` es `null`: no son pistas
  de la cola (se agregan con `queue.add` usando su `uri`).
- `track.cover` recibe un `track_id` de la cola (`-32602` si no existe) o,
  para pistas que no estan en la cola (playlists, resultados de busqueda),
  una `uri` local. Si vienen los dos, se usa `track_id`. Con `uri`, el
  archivo se llama `u_<hash de la uri>` y es siempre el mismo para la misma
  URI; una URI remota o un archivo inexistente devuelven `null`.
  Usa la imagen embebida (preferentemente la de tapa) y si no hay, una
  imagen de la carpeta: `cover`, `folder`, `front` o `album`, con
  extension `jpg`, `jpeg`, `png` o `webp`, sin distinguir mayusculas. Se
  escribe en `$XDG_RUNTIME_DIR/ketai/covers/` (archivo `0600`). Sin
  caratula devuelve `null`. `has_cover` considera las dos fuentes.
- La cache vive en `$XDG_CACHE_HOME/ketai/`. En v1 no se descarga nada, asi
  que normalmente esta vacia. `cache.clear` borra su contenido, no la
  carpeta. Las fuentes remotas y `download.progress` llegan en una version
  futura (ver `docs/roadmap.md`).

### Dispositivos de salida
| Metodo        | Params                                        | Resultado |
|---------------|-----------------------------------------------|-----------|
| `output.list` | -                                             | `{"devices": [Device]}` |
| `output.set`  | `{"id": "alsa_output..."}` o `{"id": null}`   | `{}` |

`null` vuelve a seguir el dispositivo por defecto del sistema.

Reglas:

- Los dispositivos son los sinks del servidor de sonido (PulseAudio, o
  PipeWire a traves de pipewire-pulse), asi aparecen tambien los de
  bluetooth. `id` es el nombre del sink y `name` su descripcion.
- `output.set` con un `id` que no esta en la lista devuelve `1004`; con un
  valor que no es texto ni `null`, `-32602`.
- Cambiar de salida mueve el stream de ketai al otro sink; el stream no se
  reabre.
- Con `id: null`, ketai sigue el default del sistema: si el default cambia,
  el stream se mueve solo.
- Si el dispositivo elegido se desconecta, el audio pasa al default, pero la
  eleccion se mantiene: al volver a conectarse, el audio vuelve a el.
- `PlayerState.output` y el campo `active` de `output.changed` son la
  eleccion del usuario (`null` = siguiendo el default).
- `output.changed` se emite cuando cambia la lista, el default o la
  eleccion.
- Si no hay servidor de sonido disponible, `output.list` devuelve una lista
  vacia.

### Eventos
| Metodo               | Params                            | Resultado |
|----------------------|-----------------------------------|-----------|
| `events.subscribe`   | `{"topics": ["player", "queue"]}` | `{}` |
| `events.unsubscribe` | `{"topics": ["queue"]}`           | `{}` |

## 6. Eventos

| Topico     | Evento              | Datos |
|------------|---------------------|-------|
| `player`   | `player.state`      | `PlayerState` (en cualquier cambio de estado, volumen o modo) |
| `player`   | `player.position`   | `{"position_ms": 54400}` (maximo 1 Hz mientras reproduce) |
| `player`   | `track.changed`     | `{"track": Track o null}` |
| `queue`    | `queue.changed`     | `{}` (el cliente vuelve a pedir `queue.list`) |
| `playlist` | `playlist.changed`  | `{"name": "chill"}` |
| `output`   | `output.changed`    | `{"devices": [Device], "active": "id o null"}` |
| `library`  | `library.progress`  | `{"job": "j_1", "done": 120, "total": 400}` |
| `library`  | `library.changed`   | `{}` (cambiaron las carpetas; el cliente vuelve a pedir `library.folders`) |
| `lyrics`   | `lyrics.changed`    | `{"track_id": "t_9f2c"}` (cambio de offset, aparecio o cambio un archivo de letra, o la romanizacion generada esta lista; el cliente vuelve a pedir `lyrics.layers` y `lyrics.get`) |
| `lyrics`   | `lyrics.dir`        | `LyricsDir` (cambio el estado de la carpeta de letras generadas, ver `lyrics.dir`) |
| `lyrics`   | `dict.changed`      | `DictList` (un diccionario japones cambio de estado o avanzo, ver `dict.list`) |
| `sync`     | `sync.changed`      | `PairingStatus`: cuando se abre la ventana, se conecta el telefono, avanza una descarga (como maximo cada segundo) o se cierra |
| `cache`    | `download.progress` | `{"track_id": "t_1", "bytes": 1000, "total": 5000}` |

Al hacer `events.subscribe`, si `player` esta entre los topicos, el daemon
envia inmediatamente el `player.state` actual.

Reglas:

- `events.subscribe` y `events.unsubscribe` reciben una lista no vacia de
  topicos de esta tabla; un topico desconocido devuelve `-32602` y no cambia
  ninguna suscripcion. Suscribirse dos veces al mismo topico no duplica
  eventos.
- La respuesta a una peticion siempre llega antes que los eventos que esa
  peticion provoca.
- `player.state` solo se emite cuando cambia algo distinto de la posicion.
- `player.position` se emite como maximo una vez por segundo mientras
  reproduce, y ademas inmediatamente despues de un `player.seek` o
  `player.seek_relative`.
- `track.changed` se emite cuando cambia la pista seleccionada, incluido el
  paso a `null` (por ejemplo tras `queue.clear`).
- `queue.changed` se emite cuando cambia el contenido o el orden de la cola,
  no cuando solo cambia la pista seleccionada.
- El topico `cache` ya se acepta, pero `download.progress` llega con las
  fuentes remotas (version futura, ver `docs/roadmap.md`).

## 7. Canal del visualizador

Binario, little-endian. El cliente se conecta y solo lee; nunca escribe.

Header, enviado una sola vez al conectar:
```
offset tamano campo
0      4      magic "KTV1"
4      4      uint32 bins        (ej. 64)
8      4      uint32 fps         (ej. 60)
```

Despues, un flujo de frames, cada uno de `bins` x `float32`, con valores
normalizados `0.0`-`1.0`. Solo se envian frames mientras `status == "playing"`.
Los clientes lentos pierden frames; el daemon nunca se bloquea por un cliente
del visualizador.

Detalles de v1:

- Socket: `$XDG_RUNTIME_DIR/ketai/viz.sock`, permisos `0600`. Con socket
  activation es el segundo socket que pasa systemd.
- `bins` = 64 y `fps` = 60. Los clientes deben leerlos del header y no
  asumirlos.
- Cada frame es el espectro de las ultimas 2048 muestras que sonaron,
  mezcladas a mono, con ventana de Hann.
- Las bandas son logaritmicas entre 30 Hz y 16 kHz (o la mitad de la
  frecuencia de muestreo si es menor): la banda 0 es la mas grave.
- El valor es el pico de la banda en dB: -60 dB o menos es `0.0` y 0 dB
  (un seno a escala completa) es `1.0`. No hay suavizado entre frames: si
  el cliente lo quiere, lo aplica el.
- Cada cliente tiene una cola de 2 frames. Si no lee a tiempo, los frames
  siguientes se descartan para el, nunca a medias: un frame se escribe
  completo o no se escribe.

## 8. Errores

| Codigo  | Significado |
|---------|-------------|
| -32700  | Error de parseo (JSON invalido) |
| -32600  | Peticion invalida (forma incorrecta, linea demasiado larga) |
| -32601  | Metodo no encontrado |
| -32602  | Params invalidos |
| -32603  | Error interno (por ejemplo, la base de datos de la biblioteca fallo) |
| 1000    | Version de protocolo incompatible |
| 1001    | Nada que reproducir / cola vacia |
| 1002    | Indice fuera de rango |
| 1003    | Origen no disponible (archivo inexistente, error de red) |
| 1004    | Dispositivo no encontrado |
| 1005    | Playlist no encontrada |
| 1006    | Letra invalida (no se pudo parsear) |
| 1007    | Capa de letra no encontrada |
| 1008    | Ya existe una playlist con ese nombre |
| 1009    | La pista ya esta en la playlist (`data.duplicates`) |
| 1010    | Diccionario desconocido |
| 1011    | El diccionario esta ocupado (instalandose), o se esta compilando y no se puede pausar ni cancelar |
| 1012    | No hay descarga que pausar o reanudar |
| 1013    | `dict.install_local` sin un zip en la carpeta del diccionario (`no_local_zip`) |
| 1014    | Grupo de playlists no encontrado |

## 9. Reglas de compatibilidad

- Agregar metodos, eventos o campos opcionales no incrementa `protocol`.
- Quitar algo o cambiar su significado si lo incrementa.
- Los clientes deben ignorar campos y eventos desconocidos.

## 10. Fuera del alcance de v1

- MPRIS (D-Bus) lo expone el daemon en paralelo (ver `docs/mpris.md`) y sigue la especificacion
  MPRIS 2; no forma parte de este protocolo.
- Letras desde proveedores online (por ejemplo LRCLIB).
- Estimacion de tiempos por diccionario: planificada para una major
  update, ver `docs/roadmap.md`.

## 11. Letras: origenes, formatos y offset

### Formatos

| Formato | Extension | Tiempos | Notas |
|---------|-----------|---------|-------|
| Texto plano | `.txt` | Ninguno | `timing: "none"` |
| LRC | `.lrc` | Por linea (`[mm:ss.xx]`) | `timing: "line"` |
| LRC mejorado (A2) | `.lrc` | Por linea y palabra (`<mm:ss.xx>`) | `timing: "word"`; se detecta dentro del mismo `.lrc` |
| TTML | `.ttml` | Por linea y palabra o silaba | `timing: "word"` o `"line"`; soporta agentes (duetos) y coros de fondo |

### Prioridad de origenes

0. **El TTML de la pista** en la carpeta de letras (`~/ketai/lyrics` o
   `[lyrics] dir`), ver "Carpeta de letras: toda letra en TTML" mas abajo. Se
   lee antes que cualquier archivo junto al audio.
1. **Archivo local (sidecar)**: mismo nombre que el audio, en la misma carpeta.
   Ejemplo: `roses.flac` -> `roses.ttml`, `roses.lrc`, `roses.txt`.
   Si hay varios, se usa el mas rico: `.ttml`, despues `.lrc`, despues `.txt`.
2. **Letra embebida** en los tags del audio:
   - MP3 (ID3v2): `SYLT` (sincronizada) y despues `USLT` (sin tiempos).
   - FLAC / Ogg / Opus (Vorbis comments): `LYRICS` y despues `UNSYNCEDLYRICS`.
   - M4A: atom `(c)lyr`.
   - Si el texto embebido tiene marcas de tiempo LRC, se parsea como LRC.
3. Si no hay nada, `lyrics.layers` devuelve una lista vacia y `lyrics.get`
   devuelve `null`.
4. **Sin capa original no hay letra**: las romanizaciones y traducciones se
   sincronizan contra la original, asi que sin ella no se ofrece ninguna.

Detalles de lectura:

- Un `.lrc` sin marcas de tiempo se lee como texto plano.
- ID3: solo el tag del principio del archivo, versiones 2.3 y 2.4. Los
  frames comprimidos o encriptados se ignoran. `SYLT` solo con marcas en
  milisegundos; si sus entradas empiezan con salto de linea se leen como
  silabas con tiempo por palabra.
- El idioma de un frame ID3 (ISO 639-2) se pasa a su forma corta BCP 47
  cuando es un idioma comun (`spa` -> `es`); si no, se usa el codigo de 3
  letras.

Esta prioridad aplica por capa: cada capa (original, cada romanizacion y
cada traduccion) se busca por separado con el mismo orden.

Si el origen de mayor prioridad existe pero no se puede parsear, se pasa al
siguiente. Solo se devuelve el error `1006` si ningun origen es valido.

### Romanizacion generada

Cuando la letra original esta en una escritura que ketai sabe romanizar
(coreano, ruso, ucraniano, chino en pinyin, y japones en Hepburn modificado
si hay un diccionario instalado, ver `dict.list`), el daemon
genera la romanizacion. El chino usa la lectura mas comun de cada caracter,
asi que un caracter con varias lecturas puede salir con la menos usada en
alguna palabra:

- El original se responde al instante; la romanizacion se genera justo
  despues y el daemon emite `lyrics.changed` cuando esta lista.
- El daemon tambien romaniza el resto de la biblioteca en segundo plano
  (despues de cada escaneo, cada cierto tiempo y al instalar un diccionario)
  salvo con `[lyrics] romanize_library = false`. La cancion que pide un
  cliente siempre va primero. Esas romanizaciones no emiten evento: el
  siguiente `lyrics.layers` o `lyrics.get` ya las encuentra.
- Se guarda en el TTML de la cancion en la carpeta de letras (ver "Carpeta
  de letras: toda letra en TTML" mas abajo), junto al original y sus
  traducciones (`<transliterations>`), con los mismos tiempos que el
  original: cada tramo
  romanizado toma el tiempo de los caracteres de los que sale, palabra por
  palabra si el original tiene tiempos por palabra. Una nota sostenida
  (`~`, `〜`) queda con su silaba (`chu~`).
- El archivo va a la carpeta de letras, repitiendo la ruta de la cancion
  respecto de su carpeta de biblioteca: `~/ketai/lyrics/Artista/Album/cancion.ttml`.
  Las canciones fuera de las carpetas de biblioteca van a `_other/`.
- El japones necesita un diccionario instalado (ver "Diccionarios"); sin
  el no se genera nada y no hay error. Las palabras en kanji e hiragana
  siguen su kana escrita (`運命` = `unmei`, `東京` = `toukyou`), las de
  katakana siguen lo escrito con las vocales largas dobles (`コーヒー` =
  `koohii`, `ヴェール` = `veeru`) y las particulas se escriben como suenan
  (`wa`, `e`, `o`). El texto que no es japones (ingles, espanol, numeros)
  nunca se romaniza y queda como esta, con un espacio entre el y el japones
  de alrededor (`この運命There's` = `kono unmei There's`). Los signos
  japoneses pasan a latinos: `、` `,`, `。` `.`, `！` `!`, `？` `?`, `「」` y
  `『』` `"`, `（）` `()`, `…` `...`, `・` y el espacio de ancho completo un
  espacio, y las letras y numeros de ancho completo su forma ASCII.
- La capa se ofrece como `<idioma>-Latn` (`ko-Latn`, `ru-Latn`, `ja-Latn`) con
  `origin: "generated"`.
- **Reemplaza la romanizacion de tus archivos.** Si tu letra ya trae una
  romanizacion (un `.romanized.lrc`, un bloque `<transliterations>` de TTML,
  un tag), no se ofrece: ketai no puede saber que tan correcta es. Tus
  archivos nunca se modifican; las traducciones se siguen ofreciendo.
- El TTML guarda una huella de la letra original de la que sale la
  romanizacion (textos y tiempos). Si la letra cambia, la huella ya no
  coincide: la letra nueva se muestra al instante y la romanizacion se
  vuelve a hacer, y despues se emite `lyrics.changed`. No se usan fechas, asi
  que una letra movida o copiada con una fecha vieja tambien se nota.
  Cualquier capa que genere ketai sigue esta regla.
- Si no se puede usar ninguna carpeta de letras (ver `lyrics.dir`), la
  romanizacion funciona igual pero solo dura la sesion.

### Carpeta de letras: toda letra en TTML

La letra de cada pista termina en un unico archivo TTML en la carpeta de
letras, venga en el formato que venga, asi la romanizacion y las
traducciones siempre trabajan sobre el mismo formato.

- Cuando el daemon encuentra la letra de una pista (un `.ttml`, `.lrc` o
  `.txt` junto al audio, archivos de traduccion como `cancion.es.lrc`, o la
  letra embebida en el audio), escribe en el TTML la original y las
  traducciones que se pueden alinear a ella. El offset del archivo
  (`[offset:]`) se aplica a los tiempos, asi que el `offset_ms` de esas capas
  es `0`.
- La original y las traducciones se ofrecen desde el TTML (`format:
  "ttml"`, `origin: "generated"`). Una romanizacion de tus archivos se sigue
  ofreciendo mientras el TTML no tenga una propia.
- El TTML guarda una huella de los archivos de los que salio. Si los editas
  o los reemplazas, se vuelve a convertir. Una letra convertida desde un
  archivo no la reemplaza la letra embebida en el audio.
- Una letra agregada con `lyrics.import` anota los archivos que habia en ese
  momento: solo se reemplaza si alguno de ellos cambia o aparece uno nuevo.
- Con `[lyrics] delete_original = true` (por defecto `false`), los archivos
  convertidos (la original en todos sus formatos y las traducciones
  guardadas en el TTML) se borran una vez que el TTML se escribio y se pudo
  volver a leer. La letra embebida en el audio y los demas archivos nunca se
  tocan, ni un `.ttml` con capas que no se guardaron. No se borra nada
  mientras el TTML se guarde solo para la sesion (`lyrics.dir` con `using:
  null`).
- Un TTML que pongas tu en la carpeta de letras (sin los metadatos de ketai)
  se usa tal cual y nunca se pisa, aunque no se pueda leer.
- Los TTML de canciones que salieron de la biblioteca no se borran: pueden
  ser la unica copia de esa letra.

### Offset

- **Offset del archivo**: el tag `[offset:+/-ms]` de LRC. En TTML no aplica
  (vale `0`). Valor positivo = la letra aparece antes.
- **Offset del usuario**: ajuste manual por pista con `lyrics.set_offset`.
  Se guarda en la configuracion del daemon y persiste entre sesiones.
- Tiempo final de cada linea y palabra:
  `tiempo_original - offset_ms - user_offset_ms`, con minimo `0`.

### Capas

Una pista puede tener una capa original, varias romanizaciones y varias
traducciones. El cliente consulta las capas con `lyrics.layers` y pide el
armado con `lyrics.get`, eligiendo una capa principal y cero o mas
secundarias.

#### Identificadores de capa y archivos locales

El `id` de cada capa sale del sufijo del archivo local, usando etiquetas
BCP 47:

| Archivo                         | Capa | `kind` |
|---------------------------------|------|--------|
| `cancion.lrc`                   | `original` | `original` |
| `cancion.es.lrc`                | `es` | `translation` |
| `cancion.ko-Latn.lrc`           | `ko-Latn` | `romanized` |
| `cancion.ja-Latn-hepburn.lrc`   | `ja-Latn-hepburn` | `romanized` |
| `cancion.romanized.lrc`         | `romanized` | `romanized` |

- Una etiqueta con script `Latn` es romanizacion; una etiqueta solo de idioma
  es traduccion.
- Para la misma capa, entre archivos locales gana `.ttml`, despues `.lrc` y
  despues `.txt`.

#### Origenes embebidos y dentro de TTML

- **TTML**: los bloques `<transliterations>` y `<translations>` de
  `iTunesMetadata` generan capas `romanized` y `translation`. Su `id` es el
  atributo de idioma del bloque.
- **Vorbis comments**: `LYRICS_ROMANIZED` genera la capa `romanized` y
  `LYRICS_TRANSLATION_<IDIOMA>` genera la capa con ese idioma, por ejemplo
  `LYRICS_TRANSLATION_ES` -> `es`.
- **ID3v2**: un `USLT`/`SYLT` con descriptor `romanized` genera la capa
  `romanized`; con descriptor `translation` genera una traduccion cuyo idioma
  sale del campo de idioma del frame (ISO 639-2, por ejemplo `spa` -> `es`).

Estos nombres de tag y descriptor son una convencion de ketai, no un
estandar.

#### Sincronizacion entre capas

Las capas no comparten la segmentacion de palabras: "aishiteru" y "te amo"
ocupan la misma ventana de tiempo pero tienen distinta cantidad de palabras,
silabas y letras. Por eso:

1. **Las lineas se alinean siempre a la capa original.** Es el ancla comun y
   lo unico que se comparte entre capas.
   - LRC: cada linea se asocia a la linea original con el mismo tiempo de
     inicio, o a la mas cercana dentro de 500 ms; si no hay ninguna, se
     descarta.
   - Texto plano: se asocia linea por linea, en orden. Si la cantidad de
     lineas no coincide, la capa no se ofrece.
   - TTML: se asocia por el identificador de cada linea (`key`).
2. **El tiempo por palabra solo sale del origen de esa misma capa.** El
   daemon nunca proyecta las palabras de la capa original sobre otra capa.
3. **Excepcion segura:** si el origen empareja explicitamente cada fragmento
   de la capa con un fragmento de la original (por ejemplo `<span>` de TTML
   emparejados por `key`), se reutiliza el tiempo exacto de ese fragmento.
4. **Estimacion opcional:** si el cliente pide `estimate_words: true` y la
   capa principal no tiene tiempo por palabra, el daemon reparte la duracion
   de cada linea entre sus palabras de forma proporcional a la cantidad de
   caracteres, y el paquete se marca `word-estimated`.
5. Una capa que no se pueda alinear se descarta sin afectar a las demas.

#### Niveles de tiempo

| `timing`         | Significado |
|------------------|-------------|
| `none`           | Sin tiempos (texto plano) |
| `line`           | Solo tiempo por linea |
| `word`           | Tiempo por palabra que viene del origen de esa capa |
| `word-paired`    | Tiempo reutilizado de la original por emparejamiento explicito 1 a 1 |
| `word-estimated` | Estimado por el daemon dentro de la linea (solo en `LyricsPackage`, y solo si se pidio) |

#### Ejemplo

Principal romanizada para cantar y traduccion al espanol como subtitulo:

```json
{"id": 9, "method": "lyrics.get",
 "params": {"track_id": "t_1", "primary": "ja-Latn-hepburn", "secondary": ["es"]}}
```

- La principal se anima por palabra si su capa tiene `word` o `word-paired`;
  si no, por linea.
- La secundaria cambia de linea en sincronia con la principal.

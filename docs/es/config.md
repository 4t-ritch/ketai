[English](../config.md) | **Espanol**

# Configuracion

El daemon (`ketaid`) lee `$XDG_CONFIG_HOME/ketai/config.toml` (por defecto
`~/.config/ketai/config.toml`). Si no existe, usa los valores por defecto.
Hay un ejemplo completo en
[examples/config.toml](../../examples/config.toml).

Esta pagina documenta solo las secciones que lee el daemon: `[lyrics]`,
`[playlists]` y `[sync]`. Los clientes pueden tener sus propias secciones en
el mismo archivo; el daemon las ignora, y cada cliente documenta las suyas.

## Formato

TOML: declarativo, admite comentarios y secciones. Cada funcion
personalizable tiene su seccion; las secciones nuevas se agregan sin romper
los archivos existentes.

- El daemon ignora las claves y secciones desconocidas.
- Un valor que el daemon no puede usar (una carpeta relativa, un puerto
  fuera de rango) queda en el log del daemon (`journalctl --user -u ketaid`)
  y se usa el valor por defecto, o, en `[sync]`, el pedido que lo necesitaba
  falla con un mensaje.

## Recarga en vivo

El daemon vuelve a leer el archivo cada vez que necesita un valor (cada
operacion de playlists, cada pasada de letras, cada ventana de
sincronizacion), asi que los cambios se aplican al guardar el archivo, sin
reiniciar el daemon.

## `[lyrics]`

Donde viven las letras y como las romaniza el daemon.

| Clave | Valores | Por defecto |
|---|---|---|
| `dir` | carpeta de las letras generadas, absoluta o que empiece con `~/` | `~/ketai/lyrics` |
| `japanese_dictionary` | `"unidic-2.1.2"` o `"unidic-3.1.1"` | `"unidic-3.1.1"` si estan los dos instalados |
| `romanize_library` | `true` o `false` | `true` |
| `delete_original` | `true` o `false` | `false` |

### Carpeta de letras (`dir`)

ketai guarda la letra de cada cancion como un archivo TTML en
`~/ketai/lyrics`, siempre esa ruta, se llame como se llame tu carpeta de
musica. `dir` la cambia. Las letras que encuentra junto al audio o embebidas
en el se convierten a TTML ahi, junto con sus traducciones y la
romanizacion automatica, y las letras importadas desde un cliente
(`lyrics.import`) tambien se guardan ahi. El TTML se lee antes que los archivos junto al audio (detalles en
[protocol.md](protocol.md#carpeta-de-letras-toda-letra-en-ttml)).

- Cuando cambia `dir`, ketai mueve los archivos ahi, manteniendo sus
  subcarpetas. Un archivo que ya existe en el destino nunca se pisa: queda en
  la carpeta anterior y ketai avisa.
- Antes de usar una carpeta ketai comprueba que puede escribir (escribe y
  borra un archivo de prueba) y que hay lugar para mover.
- Si la carpeta de `dir` no se puede usar, no se mueve nada, ketai usa
  `~/ketai/lyrics` y los clientes muestran por que. Cuando la carpeta vuelve
  a funcionar, los archivos se mueven.

### Romanizar toda la biblioteca (`romanize_library`)

ketai romaniza en segundo plano todas las canciones de la biblioteca que lo
necesitan, no solo la que abres, asi la romanizacion ya esta cuando la
reproduces.

- **Cuando:** despues de cada escaneo de la biblioteca, cada 15 minutos
  (para encontrar letras agregadas despues) y al instalar un diccionario
  japones. Las canciones con la romanizacion al dia se saltan.
- **Orden:** la cancion que abres siempre va primero; despues todas las
  japonesas juntas, asi el diccionario se carga una sola vez; despues el
  resto (coreano, ruso, ucraniano y chino tardan microsegundos).
- **Memoria:** el diccionario japones se suelta unos segundos despues de
  vaciarse la cola. Nunca se carga mientras se compila otro.
- **Conversion:** la misma pasada convierte a TTML la letra de las canciones
  que todavia no lo tienen (ver "Borrar las letras originales").
- **Sin limpieza:** el TTML de una cancion que salio de la biblioteca no se
  borra, porque puede ser la unica copia de su letra.

`romanize_library = false` apaga la pasada en segundo plano: solo se
convierte y romaniza la cancion que abres.

### Borrar las letras originales (`delete_original`)

Cuando ketai convierte la letra de una cancion a TTML conserva tus archivos
originales. Con `delete_original = true` los borra despues de convertirlos,
asi todas tus letras quedan solo en la carpeta de letras.

- Se borran solo despues de que el TTML se escribio y se pudo volver a leer
  bien.
- Que se borra: el archivo de la letra original en todos sus formatos
  (`.ttml`, `.lrc`, `.txt`) y los archivos de traduccion guardados en el
  TTML. Una traduccion que no se pudo alinear, un archivo de romanizacion
  tuyo y la letra embebida en el audio nunca se tocan. Un `.ttml` tuyo que
  trae capas que no se guardaron (por ejemplo su propia romanizacion)
  tambien se conserva.
- No se borra nada mientras ketai no pueda usar la carpeta de letras y
  guarde el TTML solo para la sesion (ver `dir`).
- Viene apagado por defecto.

```toml
[lyrics]
delete_original = true
```

### Diccionarios japoneses (`japanese_dictionary`)

Las letras en japones solo se romanizan con un diccionario UniDic
instalado. Viven en `~/ketai/dictionaries/ja/<id>/` y ninguno viene con
ketai: instala uno desde un cliente (los metodos de diccionarios del
protocolo), o deja el zip oficial a mano en su carpeta (ketai verifica su
SHA-256 antes de usarlo).

| `id` | Descarga | Disco | RAM al romanizar | |
|---|---|---|---|---|
| `unidic-2.1.2` | 141 MB | 199 MB | ~220 MB | mas ligero pero menor precision |
| `unidic-3.1.1` | 551 MB | 717 MB | ~730 MB | mas preciso pero mas pesado |

Con los dos instalados ketai usa `unidic-3.1.1`; `japanese_dictionary`
elige el otro:

```toml
[lyrics]
japanese_dictionary = "unidic-2.1.2"
```

Si el elegido no esta instalado, se usa el otro que si lo este.
Detalles en [protocol.md](protocol.md#diccionarios-romanizacion-japonesa).

## `[playlists]`

| Clave | Valores | Por defecto |
|---|---|---|
| `dir` | ruta absoluta o que empiece con `~` | `XDG_MUSIC_DIR/playlists` |

`XDG_MUSIC_DIR` sale del entorno, de `~/.config/user-dirs.dirs` o, si no
esta en ninguno, es `~/music`. La carpeta se crea si no existe. El daemon la
lee en cada operacion de playlists: cambiarla se aplica sin reiniciar. Si el
archivo tiene un error, el daemon usa la carpeta por defecto y lo registra en
su log. Las playlists se guardan en la base de ketai; al cambiar la carpeta,
todas se copian a la nueva.

## `[sync]`

La lee el daemon para la sincronizacion con el telefono (ver
[sync.md](sync.md)).

| Clave | Valores | Por defecto |
|---|---|---|
| `playlist_priority` | `"phone"` o `"pc"` | `"phone"` |
| `port` | `1` a `65535`, o `0` | `47800` |

Cuando una playlist que se manda desde la PC ya existe en el telefono (por
ejemplo `Favoritos`), no se reemplaza: se unen las dos sin repetir
canciones. `playlist_priority` decide que lado manda el orden:

- `"phone"`: primero las canciones del telefono, en su orden, y despues las
  que solo estan en la PC. El telefono se usa mas seguido, por eso gana por
  defecto.
- `"pc"`: primero las canciones de la PC, y despues las que solo se
  agregaron en el telefono.

En los dos casos no se pierde nada: una cancion que se quita de un lado
sigue si el otro lado todavia la tiene.

`port` es el puerto que abre el daemon mientras hay una ventana de
emparejamiento por Wi-Fi abierta (`sync.pair`). Es fijo para que el firewall
tenga que permitirlo una sola vez, por ejemplo `sudo ufw allow 47800/tcp` o
`sudo firewall-cmd --permanent --add-port=47800/tcp && sudo firewall-cmd --reload`.

- Sin la clave: `47800`. Si otro programa lo esta usando, esa ventana usa un
  puerto libre y el estado del emparejamiento lo avisa (un firewall lo puede
  bloquear).
- Un numero: ese puerto; si esta ocupado, `sync.pair` falla y lo dice.
- `0`: cualquier puerto libre cada vez.

Se lee cada vez que se abre una ventana.

```toml
[sync]
playlist_priority = "pc"
port = 47900
```

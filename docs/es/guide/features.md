[English](../../guide/features.md) | **Espanol**

# Funciones de ketai

Pantalla por pantalla, todo lo que hace ketai. Las teclas son las de por
defecto; los atajos globales se pueden cambiar (ver
[examples/keys/](../../../examples/keys/README.es.md)). Todo lo que se ve tambien
responde al mouse.

## Reproduciendo (`1`)

![Reproduciendo](../../assets/now-playing.png)

- Caratula grande, titulo, artista y album.
- Volumen con sus teclas (`-` / `+`) y la salida de audio activa (`d` para
  cambiarla).
- **Favorito** (`*`) y **Agregar a playlist** (`P`).
- En cuantas playlists esta la cancion.
- **Cola** a la derecha: la cola completa en su orden real, con la caratula,
  el titulo y el artista de cada cancion (el titulo de la que suena se
  desplaza si no entra; los demas se cortan, asi una lista larga no se mueve
  entera). La que
  suena va marcada y las que ya sonaron, mas tenues; avisa si la cola se
  repite al terminar o va en orden aleatorio. Se elige una cancion con las
  flechas o un clic, se reproduce con `Enter` o doble clic, se mueve con
  `K` / `J` o arrastrandola, se quita con `x` y se agrega a una playlist con
  `a` (sin reproducirla). Solo se ve si la pantalla es lo bastante ancha.
- Barra de progreso (clic o arrastrar para moverse), controles y espectro en
  vivo.
- Si el titulo no entra, se desplaza para leerlo completo.

## Tema dinamico

![El tema cambia con cada caratula](../../assets/dynamic-theme.png)

Con `cover_color = true` toda la interfaz toma los colores de la caratula que
suena: fondo, paneles, acento, textos secundarios y espectro. La caratula de
la siguiente cancion se prepara por adelantado, asi el cambio de color es
instantaneo. Tambien se pueden usar colores fijos (ver
[examples/theme/](../../../examples/theme/README.es.md)).

## Letras (`2`)

![Letras](../../assets/lyrics.png)

- Letras sincronizadas **por linea** o **por palabra** (karaoke): la palabra
  que suena se resalta.
- **Capa romanizada**: cuando la letra tiene version romanizada (la tuya, o
  la que genera ketai para coreano, ruso, ucraniano, chino y, con un
  diccionario instalado, japones), `o` la muestra u
  oculta (el encabezado dice *Romanizacion: si/no* y se guarda como
  `[lyrics] romanized`): la letra original con la romanizacion como
  subtitulo debajo de la linea que se canta, asi se leen las dos (solo ahi, para
  no recargar el resto de la letra; una linea que ya esta en latin no se
  repite). En modo karaoke se va pintando palabra por palabra mientras se
  canta; en modo clasico va quieto y entre parentesis.
- **Romanizacion del japones** (kanji, hiragana y katakana, en Hepburn
  modificado): necesita un diccionario UniDic. "Diccionarios..." en la
  paleta de acciones muestra las dos versiones con lo que se gana y lo que se
  pierde (descarga, disco y RAM), su estado (preparando, descargando,
  pausada, reanudando, cancelando, descargado, compilando, eliminando, instalado, o
  fallo con el motivo), una barra de progreso con MB y velocidad, y la
  carpeta (`~/ketai/dictionaries/ja/<id>/`) donde puedes dejar el zip
  oficial a mano. Solo se muestran las teclas validas para el diccionario
  elegido: `i` descarga (o vuelve a descargar: antes se quita la copia
  instalada, cuando se suelta de memoria), `m` instala el zip que dejaste en
  la carpeta (solo aparece si hay uno), `p` pausa o reanuda, `u` usa esa
  version instalada (queda marcada *En uso* y se guarda como
  `[lyrics] japanese_dictionary`), `c` cancela (borra la descarga a medias), `d` borra. Una descarga pausada
  sobrevive a un reinicio, y si se pierde la conexion se reintenta sola y
  despues queda en pausa. No se descarga nada hasta que lo pides. Ver [config.md](../config.md#diccionarios-japoneses-japanese_dictionary).
- **Toda la biblioteca romanizada en segundo plano**: despues de cada
  escaneo, cada 15 minutos y al instalar un diccionario, asi la
  romanizacion esta lista antes de reproducir la cancion. La cancion abierta
  va primero y el diccionario japones se carga una vez y se suelta unos
  segundos despues. Ver
  [config.md](../config.md#romanizar-toda-la-biblioteca-romanize_library).
- **Traducciones** debajo del subtitulo (`t` las muestra u oculta; el
  subtitulo queda).
- **Ajuste de tiempo** (`[` / `]`, de a 50 ms), que se guarda por archivo.
- Si la letra no trae tiempos por palabra, `w` los estima.
- La linea que se canta queda en el centro; un clic en una linea (con su
  traduccion) salta a ese tramo de la cancion. Cuantas lineas se ven arriba
  y abajo se configura en `[lyrics]`.
- **Modo karaoke** (`k`): la linea que se canta se va pintando de a poco, por
  dentro de las letras, como los karaokes de video, con el tamano de
  `[lyrics] size` (ver [../config.md](../config.md#lyrics)).
- Las letras se leen de archivos junto al audio (`cancion.lrc`,
  `cancion.ttml`, `cancion.txt`; traduccion en `cancion.es.lrc`) o de las
  letras que traiga el propio archivo de audio. ketai las convierte a un TTML
  por cancion en la carpeta de letras, asi todo usa el mismo formato; tus
  archivos se conservan salvo que actives `[lyrics] delete_original` (ver
  [../config.md](../config.md#borrar-las-letras-originales-delete_original)).
- **Agregar letra pegandola** (`i`, en Letras y Reproduciendo): pega TTML,
  LRC o texto plano y `Enter` la guarda para la cancion que suena.

## Biblioteca (`3`)

| Playlists | Todas las canciones | Por grupos |
|---|---|---|
| ![Playlist](../../assets/library-playlist.png) | ![Canciones](../../assets/library-songs.png) | ![Grupos](../../assets/library-groups.png) |

- `h` / `l` cambian de vista: **Playlists**, **Canciones** (toda la
  biblioteca), **Artistas**, **Albumes**, **Carpetas**, **Anos** y
  **Generos**.
- La lista va en columnas: numero, titulo y artista, album, ano y duracion.
- `Enter` reproduce desde la cancion elegida (pone toda la lista en la
  cola); `a` agrega una sola a la cola.
- En una playlist, `x` quita la cancion elegida. En Playlists, `c` crea una
  nueva.
- Las canciones sin el dato de un grupo (por ejemplo sin genero) quedan en
  "Sin dato".

## Buscar (`4`)

![Buscar](../../assets/search.png)

- Busca en titulo, artista, album, artista del album, genero, ano y nombre
  de archivo.
- Encuentra el texto **en cualquier parte** (no solo al principio) y **no
  importan acentos ni mayusculas**: "cancion" encuentra "Cancion" con
  acento, "nino" encuentra "Nino" con enie.
- Mejor resultado, canciones, playlists y archivos locales, con filtros
  (`h` / `l`).

## Acciones rapidas (`Ctrl+P`)

![Acciones](../../assets/actions.png)

Desde cualquier pantalla: escribi para buscar canciones y playlists, o
elegi una accion (salida de audio, escanear la biblioteca, capas de letras,
carpetas, ver los atajos de teclado, volver a buscar letras, cambiar el
idioma de la interfaz). `Enter`
reproduce o ejecuta, `Tab` agrega a la cola. *Ver atajos de teclado* muestra
cada accion con las teclas configuradas en este momento. *Cambiar idioma*
aplica el idioma al instante y lo guarda como `[ui] language`.

Un archivo de letra que pongas junto a la cancion que esta sonando aparece
solo en un par de segundos, sin reiniciar. *Letras: volver a buscar* lo
fuerza al momento.

## Playlists y favoritos

![Agregar a una playlist](../../assets/add-to-playlist.png)

- `P` abre la lista de playlists: `Enter` agrega la cancion que suena, `x`
  la quita (las que ya la tienen llevan una marca) y `c` crea una nueva.
- Si la cancion ya estaba, ketai pregunta antes de repetirla.
- `*` la marca como favorita: queda en la playlist **Favoritos**.
- Una cancion puede estar en varias playlists. Las playlists viven en la base
  de ketai y se copian como archivos `.m3u8` (por defecto en
  `~/music/playlists`), para usarlas con otros reproductores. Un `.m3u8`
  nuevo que copies a esa carpeta se importa solo.

## Salida de audio (`d`)

![Salida de audio](../../assets/devices.png)

Lista las salidas (auriculares, parlantes, HDMI) y cambia a la elegida sin
cortar la reproduccion. "Predeterminado del sistema" sigue al dispositivo
por defecto aunque cambie. La salida se abre solo mientras suena, asi ketai
no interfiere con el audio de otros programas.

## Carpetas de la biblioteca (`f`)

Las carpetas que ketai indexa, con cuantas canciones tiene cada una. `a`
agrega, `x` quita, `s` escanea la elegida y `S` todas. El escaneo guarda por
tandas: si se corta a mitad, lo leido queda.

## Sincronizar con el telefono (`Y`)

Elegis carpetas de la biblioteca y playlists y las mandas a ketai en tu
telefono, con sus letras: escaneando un codigo QR por Wi-Fi, o con
`ketai sync --usb`. Solo se manda lo nuevo, las canciones repetidas van una
vez y las playlists se unen con las del telefono. La guia:
[sync.md](../sync.md).

## Modo mini

Si la terminal es chica (menos de 72 columnas o 15 filas), ketai pasa solo a
una vista compacta: caratula, cancion, una linea de letra, progreso y
controles. Ideal para un panel de herdr o tmux.

## Mouse

Clic en pestanas, controles, botones, listas y popups; doble clic reproduce;
las barras de progreso y volumen se arrastran; la rueda mueve la lista bajo
el puntero; clic fuera de un popup lo cierra.

## Fuera de la TUI

- **MPRIS**: teclas multimedia, `playerctl` y los modulos de waybar
  controlan ketai (ver [../mpris.md](../mpris.md)).
- **Protocolo**: cualquier programa puede controlar ketai por su socket
  (ver [../protocol.md](../protocol.md), que arranca con un ejemplo rapido).
- **Varias TUIs a la vez**: todas ven y controlan el mismo reproductor.

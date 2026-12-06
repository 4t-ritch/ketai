<div align="center">

# ketai

**El nucleo de un reproductor de musica: un daemon de audio, un protocolo local y las bibliotecas detras de ellos, con letras sincronizadas, romanizacion y sincronizacion con el telefono.**

[English](README.md) | **Espanol**

[![crates.io](https://img.shields.io/crates/v/ketai?style=flat-square&logo=rust&logoColor=white&color=E43716)](https://crates.io/crates/ketai)
[![Descargas](https://img.shields.io/crates/d/ketai?style=flat-square&color=F5A623)](https://crates.io/crates/ketai)
[![Licencia](https://img.shields.io/badge/licencia-MIT-3DA639?style=flat-square)](LICENSE)
![Linux](https://img.shields.io/badge/plataforma-Linux-1793D1?style=flat-square&logo=linux&logoColor=white)
![Rust 2024](https://img.shields.io/badge/Rust-edicion%202024-B7410E?style=flat-square&logo=rust&logoColor=white)
<br>
![kitty graphics](https://img.shields.io/badge/caratulas-protocolo%20de%20graficos%20kitty-6E56CF?style=flat-square)
![MPRIS](https://img.shields.io/badge/MPRIS-playerctl%20%C2%B7%20waybar-FF6F61?style=flat-square)
![systemd](https://img.shields.io/badge/systemd-activacion%20por%20socket-30D475?style=flat-square&logo=systemd&logoColor=white)
[![Ultimo commit](docs/assets/badges/commits-es.svg)](https://github.com/4t-ritch/ketai/commits/main)

</div>

https://github.com/user-attachments/assets/83eae727-f8c6-4894-bb95-a84329965fac

<div align="center">
<sub>El video muestra el cliente oficial de terminal funcionando sobre ketaid. Las canciones, caratulas y letras son de demostracion (audio generado). Tambien en el repo: <a href="docs/assets/demo.mp4">docs/assets/demo.mp4</a>.</sub>

</div>

---

## Que es ketai

Este repositorio es el **nucleo** de ketai:

- **`ketaid`**, el daemon de audio. Reproduce, lleva la cola, la biblioteca, las playlists y las letras. Corre en segundo plano (como servicio de usuario de systemd) y sigue sonando sin ningun cliente abierto.
- **El protocolo**: JSON por un socket Unix local, mas un flujo binario para el espectro. Cualquier programa puede controlar el daemon con el: scripts, waybar, tu propio cliente.
- **Las bibliotecas del nucleo**: `ketai-core` (decodificacion, cola, biblioteca, letras, manifiesto de sincronizacion), `ketai-protocol` (tipos del protocolo) y `ketai-romanize` (romanizacion de letras).

La explicacion completa esta en [docs/es/guide/architecture.md](docs/es/guide/architecture.md).

### Clientes

El daemon no muestra nada por si solo: se usa a traves de un cliente. Los clientes oficiales, un **cliente de terminal (TUI)** y una **app de Android**, son de codigo cerrado y se distribuyen por separado como binarios precompilados: el cliente de terminal viene adjunto en cada [release](https://github.com/4t-ritch/ketai/releases/latest) (Linux x86_64). Hablan el mismo protocolo publico que se documenta aca, asi que tambien podes escribir tu propio cliente o controlar ketai desde scripts y `playerctl` (MPRIS).

<table>
<tr>
<td width="50%"><img src="docs/assets/now-playing.png" alt="Reproduciendo"></td>
<td width="50%"><img src="docs/assets/lyrics.png" alt="Letras"></td>
</tr>
<tr>
<td><img src="docs/assets/library-songs.png" alt="Biblioteca en columnas"></td>
<td><img src="docs/assets/dynamic-theme.png" alt="Tema dinamico"></td>
</tr>
</table>

<div align="center"><sub>Capturas del cliente oficial de terminal sobre ketaid.</sub></div>

## Funciones del nucleo

- **Formatos**: FLAC, MP3, AAC y HE-AAC (M4A), ALAC, Ogg Vorbis, Opus y WAV.
- **Biblioteca en SQLite**: escaneo por lotes, metadatos (genero, ano, numero de pista, artista del album) y busqueda en menos de un milisegundo con miles de canciones, sin importar tildes ni mayusculas.
- **Cola, playlists y favoritos**: guardados en la base del daemon, con copias `.m3u8` de cada playlist para usarlas con otros reproductores.
- **Letras sincronizadas**: TTML, LRC y texto plano, junto al audio o embebidas, con traducciones y ajuste de tiempo por pista; las letras de cada cancion se guardan en un solo archivo TTML.
- **Romanizacion automatica de letras**: coreano, ruso, ucraniano, chino (pinyin) y japones (kanji, hiragana y katakana, con un diccionario UniDic opcional) se romanizan en segundo plano para toda la biblioteca. Tus archivos nunca se modifican.
- **Salida de audio**: elegis el dispositivo (PulseAudio o PipeWire); la salida solo esta abierta mientras suena.
- **Sincronizacion con el telefono**: canciones, letras y playlists al telefono y de vuelta, por Wi-Fi (emparejamiento con codigo QR) o USB.
- **MPRIS** para las teclas multimedia, `playerctl` y waybar.
- **Liviano**: el daemon solo arranca cuando un cliente se conecta (activacion por socket de systemd).

## Plataforma

ketai funciona **solo en Linux**. Usa piezas propias de Linux: `/proc`, servicios de usuario de systemd, PulseAudio o PipeWire para la salida de audio, y D-Bus para MPRIS. Otras plataformas no estan soportadas por ahora.

## Instalacion

Requisitos para compilar (las dos formas compilan en tu maquina): Rust (edicion 2024),
`cmake` y un compilador de C (para `libopus` y `fdk-aac`), y las bibliotecas de
desarrollo de PulseAudio y D-Bus.

### Con cargo

```sh
cargo install ketai
```

Instala el daemon, `ketaid`, en `~/.cargo/bin`. Despues configuralo como
servicio de usuario (seccion siguiente).

Opcional: para un binario mas chico (las mismas optimizaciones que al
compilar desde el codigo), instalalo con:

```sh
CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_STRIP=true \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 cargo install ketai
```

### Desde el codigo

```sh
git clone https://github.com/4t-ritch/ketai.git
cd ketai
cargo build --release
install -Dm755 target/release/ketaid -t ~/.local/bin/
```

Para instalar desde un clon con cargo: `cargo install --path crates/ketai`.

### El daemon como servicio de usuario

Las unidades de systemd estan en [crates/ketai/systemd/](crates/ketai/systemd/).
Con activacion por socket el daemon arranca solo cuando un cliente lo necesita:

```sh
install -Dm644 crates/ketai/systemd/ketaid.{socket,service} -t ~/.config/systemd/user/
# La unidad ejecuta ~/.local/bin/ketaid. Si instalaste con cargo, apunta
# ExecStart a ~/.cargo/bin/ketaid en ~/.config/systemd/user/ketaid.service.
systemctl --user daemon-reload
systemctl --user enable --now ketaid.socket
```

Sin systemd, ejecuta `ketaid` en una terminal y dejala abierta.

La instalacion con gestores de paquetes del sistema esta planificada (ver
[docs/es/roadmap.md](docs/es/roadmap.md)).
Mas sobre el servicio en [docs/es/service.md](docs/es/service.md).

## Primeros pasos

1. Instala y arranca `ketaid` (arriba).
2. Instala un cliente: el cliente oficial de terminal (bajalo del [ultimo release](https://github.com/4t-ritch/ketai/releases/latest)) o la app de Android, o cualquier programa que hable el protocolo.
3. Agrega tu carpeta de musica desde el cliente, o con el protocolo (`library.add_folder` y `library.scan`).

La guia paso a paso esta en [docs/es/guide/getting-started.md](docs/es/guide/getting-started.md).

## Configuracion

Un solo archivo: `~/.config/ketai/config.toml`. El daemon lee sus secciones
cada vez que las usa, asi que los cambios se aplican sin reiniciar.

```toml
[playlists]
dir = "~/music/playlists"   # donde se copian las playlists (.m3u8)

[lyrics]
romanize_library = true     # romanizar toda la biblioteca en segundo plano

[sync]
port = 47800                # puerto de la sincronizacion por Wi-Fi
```

| Que | Donde aprenderlo |
|---|---|
| Ejemplo completo para empezar | [examples/config.toml](examples/config.toml) |
| Referencia de cada clave | [docs/es/config.md](docs/es/config.md) |

Los clientes pueden tener sus propias secciones en el mismo archivo; se documentan con cada cliente.

## Documentacion

Todos los documentos estan en espanol y en ingles.

| Documento | Contenido |
|---|---|
| [docs/es/guide/](docs/es/guide/README.md) | Guia de uso: primeros pasos y como esta hecho ketai |
| [docs/es/protocol.md](docs/es/protocol.md) | Protocolo para controlar ketai desde otros programas, con un inicio rapido |
| [docs/es/service.md](docs/es/service.md) | El daemon como servicio de systemd, y lo que los clientes deben hacer para arrancarlo |
| [docs/es/sync.md](docs/es/sync.md) | Sincronizar canciones, letras y playlists con el telefono, en los dos sentidos (Wi-Fi o USB) |
| [docs/es/config.md](docs/es/config.md) | Referencia de `config.toml` |
| [docs/es/mpris.md](docs/es/mpris.md) | Integracion MPRIS (playerctl, waybar, teclas multimedia) |
| [docs/es/formats.md](docs/es/formats.md) | Formatos de audio soportados |
| [examples/](examples/README.es.md) | Configuracion y un bloque para waybar |
| [docs/es/roadmap.md](docs/es/roadmap.md) | Lo planificado para las proximas versiones |

## Proximamente

Para la proxima major update del nucleo estan planificados: fuentes remotas con descarga a cache, una posicion de reproduccion mas fina para clientes con video y shaders, estimacion de tiempos por palabra con diccionarios, traduccion automatica de letras, soporte para Windows y emparejamiento de clientes moviles con un codigo QR. Detalles en [docs/es/roadmap.md](docs/es/roadmap.md).

## Participar

ketai es un proyecto personal y abierto para usar. **Los reportes y propuestas van por [issues](https://github.com/4t-ritch/ketai/issues)**: errores, ideas o preguntas, en espanol o en ingles. El repositorio no acepta pull requests; si queres proponer un cambio, abri un issue y lo vemos ahi. Mas detalles en [CONTRIBUTING.es.md](CONTRIBUTING.es.md).

## Licencia

MIT. Ver [LICENSE](LICENSE).

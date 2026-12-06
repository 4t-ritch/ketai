[English](../../guide/getting-started.md) | **Espanol**

# Primeros pasos

De cero a escuchar musica: instalar el daemon y despues usar un cliente.

## 1. Que necesitas

- **Linux**, con PulseAudio o PipeWire (casi todas las distribuciones lo traen).
- Para compilar: Rust, `cmake`, un compilador de C y las bibliotecas de
  desarrollo de PulseAudio y D-Bus (en Arch: `libpulse` y `dbus`; en
  Debian/Ubuntu: `libpulse-dev` y `libdbus-1-dev`).

## 2. Instalar el daemon

Con cargo:

```sh
cargo install ketai     # instala ketaid en ~/.cargo/bin
```

O desde el codigo:

```sh
git clone https://github.com/4t-ritch/ketai.git
cd ketai
cargo build --release
install -Dm755 target/release/ketaid -t ~/.local/bin/
```

La carpeta donde queda `ketaid` tiene que estar en tu `PATH`.

## 3. Dejar listo el servicio de audio

Lo mas facil es dejar que systemd arranque el daemon solo, la primera vez que
un cliente lo necesita. Las unidades estan en `crates/ketai/systemd/` de este
repositorio:

```sh
install -Dm644 crates/ketai/systemd/ketaid.{socket,service} -t ~/.config/systemd/user/
```

El servicio ejecuta `~/.local/bin/ketaid`. Si instalaste con cargo, edita
`~/.config/systemd/user/ketaid.service` y pone
`ExecStart=%h/.cargo/bin/ketaid`. Despues:

```sh
systemctl --user daemon-reload
systemctl --user enable --now ketaid.socket
```

Si preferis no usar systemd, ejecuta `ketaid` en una terminal y deja esa
terminal abierta. Mas en [../service.md](../service.md).

## 4. Usar un cliente

El daemon no tiene pantalla propia. Para verlo y controlarlo, usa un cliente:

- **Los clientes oficiales**: un cliente de terminal (TUI) y una app de
  Android. Son de codigo cerrado y se distribuyen por separado como binarios
  precompilados.
- **Tus propios scripts o programas**, con el protocolo
  ([../protocol.md](../protocol.md)).
- **`playerctl`**, las teclas multimedia y waybar, por MPRIS
  ([../mpris.md](../mpris.md)).

## 5. Agregar tu musica

Desde un cliente, agrega tu carpeta de musica (por ejemplo `~/music`) y
escaneala. Con el protocolo son dos pedidos: `library.add_folder` con la
carpeta y `library.scan`. La biblioteca queda guardada: no hace falta
escanear cada vez, solo cuando agregas canciones nuevas.

## 6. Hacerlo tuyo

Crea `~/.config/ketai/config.toml` para los ajustes del daemon (carpetas de
playlists y letras, romanizacion, sincronizacion con el telefono). Lo mas
simple es partir del ejemplo completo:
[examples/config.toml](../../../examples/config.toml). Cada clave esta en
[../config.md](../config.md).

## Si algo no anda

- **El cliente dice que no hay servicio**: mira el paso 3 o
  [../service.md](../service.md).
- **No se escucha nada**: revisa la salida de audio elegida (`output.list`
  en el protocolo, o el menu de salida de audio del cliente).
- **El daemon no arranca**: `journalctl --user -u ketaid` muestra por que.

**English** | [Espanol](../es/guide/getting-started.md)

# Getting started

From zero to listening to music: install the daemon, then use a client.

## 1. What you need

- **Linux**, with PulseAudio or PipeWire (almost every distribution has it).
- To build: Rust, `cmake`, a C compiler and the PulseAudio and D-Bus
  development libraries (on Arch: `libpulse` and `dbus`; on Debian/Ubuntu:
  `libpulse-dev` and `libdbus-1-dev`).

## 2. Install the daemon

With cargo:

```sh
cargo install ketai     # installs ketaid in ~/.cargo/bin
```

Or from source:

```sh
git clone https://github.com/4t-ritch/ketai.git
cd ketai
cargo build --release
install -Dm755 target/release/ketaid -t ~/.local/bin/
```

The folder where `ketaid` is installed must be in your `PATH`.

## 3. Get the audio service ready

The easiest is to let systemd start the daemon by itself, the first time a
client needs it. The units are in `crates/ketai/systemd/` in this repository:

```sh
install -Dm644 crates/ketai/systemd/ketaid.{socket,service} -t ~/.config/systemd/user/
```

The service runs `~/.local/bin/ketaid`. If you installed with cargo, edit
`~/.config/systemd/user/ketaid.service` and set
`ExecStart=%h/.cargo/bin/ketaid`. Then:

```sh
systemctl --user daemon-reload
systemctl --user enable --now ketaid.socket
```

If you prefer not to use systemd, run `ketaid` in a terminal and leave that
terminal open. More in [../service.md](../service.md).

## 4. Use a client

The daemon has no screen of its own. To see and control it, use a client:

- **The official clients**: a terminal client (TUI) and an Android app.
  They are closed source and distributed separately as prebuilt binaries.
- **Your own scripts or programs**, through the protocol
  ([../protocol.md](../protocol.md)).
- **`playerctl`**, media keys and waybar, through MPRIS
  ([../mpris.md](../mpris.md)).

## 5. Add your music

From a client, add your music folder (for example `~/music`) and scan it.
With the protocol it is two requests: `library.add_folder` with the folder
and `library.scan`. The library is saved: there is no need to scan every
time, only when you add new songs.

## 6. Make it yours

Create `~/.config/ketai/config.toml` for the daemon settings (playlists and
lyrics folders, romanization, phone sync). The simplest starting point is the
complete example: [examples/config.toml](../../examples/config.toml). Every
key is in [../config.md](../config.md).

## If something does not work

- **The client says there is no service**: see step 3 or
  [../service.md](../service.md).
- **No sound**: check the selected audio output (`output.list` in the
  protocol, or the client's audio output menu).
- **The daemon fails to start**: `journalctl --user -u ketaid` shows why.

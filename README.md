<div align="center">

# ketai

**The core of a music player: an audio daemon, a local protocol and the libraries behind them, with synced lyrics, romanization and phone sync.**

**English** | [Espanol](README.es.md)

[![crates.io](https://img.shields.io/crates/v/ketai?style=flat-square&logo=rust&logoColor=white&color=E43716)](https://crates.io/crates/ketai)
[![Downloads](https://img.shields.io/crates/d/ketai?style=flat-square&color=F5A623)](https://crates.io/crates/ketai)
[![License](https://img.shields.io/badge/license-MIT-3DA639?style=flat-square)](LICENSE)
![Linux](https://img.shields.io/badge/platform-Linux-1793D1?style=flat-square&logo=linux&logoColor=white)
![Rust 2024](https://img.shields.io/badge/Rust-2024%20edition-B7410E?style=flat-square&logo=rust&logoColor=white)
<br>
![kitty graphics](https://img.shields.io/badge/covers-kitty%20graphics%20protocol-6E56CF?style=flat-square)
![MPRIS](https://img.shields.io/badge/MPRIS-playerctl%20%C2%B7%20waybar-FF6F61?style=flat-square)
![systemd](https://img.shields.io/badge/systemd-socket%20activation-30D475?style=flat-square&logo=systemd&logoColor=white)
[![Last commit](docs/assets/badges/commits.svg)](https://github.com/4t-ritch/ketai/commits/main)

</div>

https://github.com/user-attachments/assets/83eae727-f8c6-4894-bb95-a84329965fac

<div align="center">
<sub>The video shows the official terminal client running on ketaid. The songs, covers and lyrics are for demonstration (generated audio). Also in the repo: <a href="docs/assets/demo.mp4">docs/assets/demo.mp4</a>.</sub>

</div>

> **Documentation in Spanish:** every document has a Spanish version. Look for the
>---

## What is ketai

This repository is the **core** of ketai:

- **`ketaid`**, the audio daemon. It plays, and keeps the queue, the library, the playlists and the lyrics. It runs in the background (as a systemd user service) and keeps playing with no client open.
- **The protocol**: JSON over a local Unix socket, plus a binary stream for the spectrum. Any program can control the daemon with it: scripts, waybar, your own client.
- **The core libraries**: `ketai-core` (decoding, queue, library, lyrics, sync manifest), `ketai-protocol` (protocol types) and `ketai-romanize` (lyrics romanization).

The full explanation is in [docs/guide/architecture.md](docs/guide/architecture.md) ([Spanish](docs/es/guide/architecture.md)).

### Clients

The daemon does nothing visible by itself: you use it through a client. The official clients, a **terminal client (TUI)** and an **Android app**, are closed source and distributed separately as prebuilt binaries: the terminal client is attached to each [release](https://github.com/4t-ritch/ketai/releases/latest) (Linux x86_64). They speak the same public protocol documented here, so you can also write your own client or control ketai from scripts and `playerctl` (MPRIS).

<table>
<tr>
<td width="50%"><img src="docs/assets/now-playing.png" alt="Now Playing"></td>
<td width="50%"><img src="docs/assets/lyrics.png" alt="Lyrics"></td>
</tr>
<tr>
<td><img src="docs/assets/library-songs.png" alt="Library in columns"></td>
<td><img src="docs/assets/dynamic-theme.png" alt="Dynamic theme"></td>
</tr>
</table>

<div align="center"><sub>Screenshots of the official terminal client on top of ketaid.</sub></div>

## Features of the core

- **Formats**: FLAC, MP3, AAC and HE-AAC (M4A), ALAC, Ogg Vorbis, Opus and WAV.
- **SQLite library**: scanning in batches, metadata (genre, year, track number, album artist) and search in under a millisecond with thousands of songs, ignoring accents and case.
- **Queue, playlists and favorites**: kept in the daemon's database, with `.m3u8` copies of each playlist to use them with other players.
- **Synced lyrics**: TTML, LRC and plain text, next to the audio or embedded, with translations and per-track timing offset; every song's lyrics are kept as one TTML file.
- **Automatic lyrics romanization**: Korean, Russian, Ukrainian, Chinese (pinyin) and Japanese (kanji, hiragana and katakana, with an optional UniDic dictionary) are romanized in the background for the whole library. Your own files are never modified.
- **Audio output**: choose the device (PulseAudio or PipeWire); the output is only open while playing.
- **Phone sync**: songs, lyrics and playlists to the phone and back, over Wi-Fi (pairing with a QR code) or USB.
- **MPRIS** for media keys, `playerctl` and waybar.
- **Light**: the daemon only starts when a client connects (systemd socket activation).

## Platform

ketai works **on Linux only**. It uses Linux-specific pieces: `/proc`, systemd user services, PulseAudio or PipeWire for the audio output, and D-Bus for MPRIS. Other platforms are not supported for now.

## Installation

Build requirements (both ways compile on your machine): Rust (2024 edition),
`cmake` and a C compiler (for `libopus` and `fdk-aac`), and the PulseAudio
and D-Bus development libraries.

### With cargo

```sh
cargo install ketai
```

It installs the daemon, `ketaid`, in `~/.cargo/bin`. Then set it up as a
user service (next section).

Optional: for a smaller binary (the same optimizations as a build from
source), install it with:

```sh
CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_STRIP=true \
CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 cargo install ketai
```

### From source

```sh
git clone https://github.com/4t-ritch/ketai.git
cd ketai
cargo build --release
install -Dm755 target/release/ketaid -t ~/.local/bin/
```

To install from a clone with cargo instead: `cargo install --path crates/ketai`.

### The daemon as a user service

The systemd units are in [crates/ketai/systemd/](crates/ketai/systemd/).
With socket activation the daemon starts only when a client needs it:

```sh
install -Dm644 crates/ketai/systemd/ketaid.{socket,service} -t ~/.config/systemd/user/
# The unit runs ~/.local/bin/ketaid. If you installed with cargo, point
# ExecStart to ~/.cargo/bin/ketaid in ~/.config/systemd/user/ketaid.service.
systemctl --user daemon-reload
systemctl --user enable --now ketaid.socket
```

Without systemd, run `ketaid` in a terminal and leave it open.

Installing with system package managers is planned (see
[docs/roadmap.md](docs/roadmap.md), [Spanish](docs/es/roadmap.md)).
More about the service in [docs/service.md](docs/service.md) ([Spanish](docs/es/service.md)).

## Getting started

1. Install and start `ketaid` (above).
2. Install a client: the official terminal client (download it from the [latest release](https://github.com/4t-ritch/ketai/releases/latest)) or the Android app, or any program that speaks the protocol.
3. Add your music folder from the client, or with the protocol (`library.add_folder` and `library.scan`).

The step-by-step guide is in [docs/guide/getting-started.md](docs/guide/getting-started.md) ([Spanish](docs/es/guide/getting-started.md)).

## Configuration

A single file: `~/.config/ketai/config.toml`. The daemon reads its sections
on every use, so changes apply without restarting.

```toml
[playlists]
dir = "~/music/playlists"   # where playlists are copied (.m3u8)

[lyrics]
romanize_library = true     # romanize the whole library in the background

[sync]
port = 47800                # phone sync port over Wi-Fi
```

| What | Where to learn it | Spanish |
|---|---|---|
| Complete example to start with | [examples/config.toml](examples/config.toml) | - |
| Reference of every key | [docs/config.md](docs/config.md) | [Espanol](docs/es/config.md) |

Clients may keep their own sections in the same file; they are documented with each client.

## Documentation

Every document is available in English and in Spanish.

| Document | Contents | Spanish |
|---|---|---|
| [docs/guide/](docs/guide/README.md) | User guide: getting started and how ketai is built | [Espanol](docs/es/guide/README.md) |
| [docs/protocol.md](docs/protocol.md) | Protocol to control ketai from other programs, with a quick start | [Espanol](docs/es/protocol.md) |
| [docs/service.md](docs/service.md) | The daemon as a systemd service, and what clients must do to start it | [Espanol](docs/es/service.md) |
| [docs/sync.md](docs/sync.md) | Sync songs, lyrics and playlists with the phone, both ways (Wi-Fi or USB) | [Espanol](docs/es/sync.md) |
| [docs/config.md](docs/config.md) | `config.toml` reference | [Espanol](docs/es/config.md) |
| [docs/mpris.md](docs/mpris.md) | MPRIS integration (playerctl, waybar, media keys) | [Espanol](docs/es/mpris.md) |
| [docs/formats.md](docs/formats.md) | Supported audio formats | [Espanol](docs/es/formats.md) |
| [examples/](examples/README.md) | Configuration and a waybar block | [Espanol](examples/README.es.md) |
| [docs/roadmap.md](docs/roadmap.md) | What is planned for the next versions | [Espanol](docs/es/roadmap.md) |

dmap.md) | What is planned for the next versions | [Espanol](docs/es/roadmap.md) |

## Coming next

Planned for the next major update of the core: remote sources with download to cache, a finer playback position for video and shader clients, dictionary-based word timing estimation, automatic lyrics translation, Windows support and pairing mobile clients with a QR code. Details in [docs/roadmap.md](docs/roadmap.md) ([Spanish](docs/es/roadmap.md)).

## Contributing

ketai is a personal project, open for anyone to use. **Reports and proposals go through [issues](https://github.com/4t-ritch/ketai/issues)**: bugs, ideas or questions, in English or Spanish. The repository does not accept pull requests; if you want to propose a change, open an issue and we will talk it over there. More in [CONTRIBUTING.md](CONTRIBUTING.md) ([Spanish](CONTRIBUTING.es.md)).

## License

MIT. See [LICENSE](LICENSE).

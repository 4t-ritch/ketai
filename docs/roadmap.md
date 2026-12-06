**English** | [Espanol](es/roadmap.md)

# Roadmap

Core features planned beyond v1: the daemon, the protocol and the core
libraries. Client features (the official terminal client and Android app)
are planned with those clients, which are distributed separately.

## Next major update

### Remote sources with download to cache

v1 only plays local files (`file://`). This update adds remote tracks.

- `http(s)://` sources pointing to audio files. Before starting, it is decided
  whether any other kind of source is added.
- A synchronous HTTP client with TLS (for example `ureq` with `rustls`), on
  its own thread, no async.
- Download to `$XDG_CACHE_HOME/ketai/` with a size limit; playback starts
  while downloading (`status: "buffering"`).
- The `download.progress` event (topic `cache`), already reserved in the
  protocol.
- Lyrics and covers for remote tracks.

### Finer playback position

Today the daemon reports the position once per second and clients
interpolate it. Clients that draw video or shader karaoke need a more
precise clock, so the protocol may gain a finer position event or a
timestamp per report; it is an optional addition and does not break
existing clients.

### Dictionary-based word timing estimation

Replace the proportional-by-characters estimation (`word-estimated`) with a
phonetic estimation, without depending on AI, to get a fairly close first
result.

Idea:

- With the dictionaries of the automatic romanization, split each line into
  phonetic units (morae in Japanese, syllables in Korean and Chinese,
  syllables in languages with a Latin or Cyrillic alphabet).
- Give each unit a duration with a simple model per language. Sustained
  vowels take most of a line's time; if the line's duration and the
  sustained ones are known, the rest is spread across the short units.
- The initial hypothesis (to be validated with real word-synced lyrics) is
  that this split gets it right in the vast majority of cases for
  romanizations.

Phases:

1. **Romanization**: estimate the timing of a romanized layer from each
   line's duration. It is the case with the smallest margin of error because
   the romanization follows the original's phonetics.
2. **Translation**: more steps and a larger margin of error. One possible
   approach is to work with romanization pairs between languages to align
   segments before spreading the timing.

Impact on the protocol:

- A new timing level, for example `word-phonetic`, distinct from
  `word-estimated`, so the client knows which method was used.
- Measure the precision against a set of lyrics with real timing before
  turning it on by default.

### Automatic lyrics translation

Add a translated layer to the lyrics, next to the romanized one, without
depending on online services: the translation runs on the computer, on the
CPU, with a low cost (reference: half of a 6 core PC with 14 GB of RAM).

- Model: PLaMo 3 Translate 0.8B (Preferred Networks), quantized to 4 bits
  (about 0.6 GB). It is not bundled in the binary: it is downloaded on
  demand, like the UniDic dictionary. Its license (PLaMo Community License)
  is free for personal and non-commercial use; ketai does not redistribute
  it.
- Runtime: llama.cpp, with the prompt written directly in the model's
  PFML3 format. A recent version is needed (it must know the `plamo3`
  tokenizer). Before starting, it is decided whether it is linked as a
  library or run as a separate process.
- Line by line, so each translation stays aligned with its timestamp.
  Repeated lines (choruses) are translated once. Each line carries the 4
  previous lines with their translations as history.
- It goes into the same lyrics worker queue as the romanization, as a
  `translation` layer, and the result is cached: a song is translated only
  once. The next track can be translated while the current one plays.
- Spike results (November 2026, 6 real songs in Korean, Japanese and
  Russian, to English and Spanish, 3 CPU threads):
  - PLaMo 0.8B with history: 7 to 27 s per song, about 1.7 GB of peak
    memory. The best quality of the models tried.
  - The history fixes the worst mistakes of translating lines alone:
    lines that were romanized instead of translated, the wrong person or
    gender, and the loss of meaning.
  - Passing the whole lyrics as context improves a little more but is 2 to
    3 times slower; not worth it by default.
  - LMT-60 1.7B (Apache 2.0) came close in quality but uses more memory and
    fails more in Japanese; LMT-60 0.6B makes too many mistakes.
  - Not tried yet: Chinese, Ukrainian, and pairs that end in Japanese,
    Korean or Chinese.
- Models discarded: HY-MT1.5 (its license excludes the European Union, the
  United Kingdom and South Korea) and the OPUS-MT models (lower quality, and
  most pairs between Asian languages are missing).

### Windows support

v1 runs on Linux: it depends on Unix sockets, systemd and MPRIS (D-Bus). This update makes the daemon run on Windows.

- The daemon listens on a named pipe or a local TCP port instead of a Unix
  socket, with the same protocol.
- It starts with the session through a Windows mechanism (for example a
  scheduled task or a user service) instead of systemd, keeping the idea of
  starting only when a client needs it, if Windows allows it.
- Media keys and the system media panel through the Windows API (System
  Media Transport Controls), in place of MPRIS.

- Before starting, it is decided how audio output is chosen on Windows and
  which features stay Linux only.

### Pairing mobile clients with a QR code

Today clients connect through a local Unix socket. This update lets a phone
on the same network connect to the daemon by scanning a QR code.

- The daemon can listen on the local network (off by default), with
  encryption and authentication: nobody connects without pairing.
- A client shows a QR code with the address and a pairing key; scanning it
  is enough to connect, without typing anything.
- Paired devices can be listed and revoked.
- It requires a network transport that today does not exist: the protocol
  stays the same, only how it travels changes.
- Before starting, it is decided which encryption scheme is used and how
  long a pairing key lasts.

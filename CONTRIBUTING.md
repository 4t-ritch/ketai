**English** | [Espanol](CONTRIBUTING.es.md)

# Contributing to ketai

Thanks for your interest. ketai is a personal project, open for anyone to use.
This repository holds the core: the `ketaid` daemon, the protocol and the
core libraries. The official clients (terminal client and Android app) are
closed source and distributed separately as prebuilt binaries.

## Issues yes, pull requests no

- **Everything goes through issues**: bugs, ideas, questions and change
  proposals. Open one at <https://github.com/4t-ritch/ketai/issues>. English
  or Spanish, whichever you prefer.
- **The repository does not accept pull requests.** If you have a change in
  mind, describe it in an issue (what problem it solves and how you picture
  it) and we will talk it over there.

## Reporting a bug

Include whatever helps to reproduce it:

- Linux distribution and audio system (PipeWire or PulseAudio).
- `ketaid` version (`git log -1 --oneline` if you built it), and the client
  you used with its version.
- What you did, what you expected and what happened.

- If it has to do with audio, what `ketaid` shows in its terminal (or
  `journalctl --user -u ketaid`).

## Platform

ketai works on Linux only. See
[docs/guide/architecture.md](docs/guide/architecture.md#why-linux-only).

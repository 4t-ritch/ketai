[English](CONTRIBUTING.md) | **Espanol**

# Participar en ketai

Gracias por el interes. ketai es un proyecto personal, abierto para usar.
Este repositorio contiene el nucleo: el daemon `ketaid`, el protocolo y las
bibliotecas del nucleo. Los clientes oficiales (cliente de terminal y app de
Android) son de codigo cerrado y se distribuyen por separado como binarios
precompilados.

## Issues si, pull requests no

- **Todo pasa por issues**: errores, ideas, preguntas y propuestas de
  cambios. Abri uno en <https://github.com/4t-ritch/ketai/issues>, en espanol o en
  ingles.
- **El repositorio no acepta pull requests.** Si tenes un cambio en mente,
  describilo en un issue (que problema resuelve y como lo imaginas) y lo
  conversamos ahi.

## Para reportar un error

Incluye lo que ayude a reproducirlo:

- Distribucion de Linux y sistema de audio (PipeWire o PulseAudio).
- Version de `ketaid` (`git log -1 --oneline` si lo compilaste), y el cliente
  que usaste con su version.
- Que hiciste, que esperabas y que paso.

- Si tiene que ver con el audio, lo que muestra `ketaid` en su terminal (o
  `journalctl --user -u ketaid`).

## Plataforma

ketai funciona solo en Linux. Ver
[docs/es/guide/architecture.md](docs/es/guide/architecture.md#por-que-solo-linux).

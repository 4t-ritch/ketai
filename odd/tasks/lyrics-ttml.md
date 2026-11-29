# Lyrics in TTML: paste modal and canonical TTML store

Objective: every track's lyrics live as one TTML in ketai's lyrics dir; new lyrics can be pasted from the TUI.
Branch: feat/lyrics-ttml (from dev). Delivery: ask-on-risk. Test runner: `cargo test` (workspace).

## Specs

- S1 (key): "que la vista de letras y reproduciendo tengan una tecla que sea configurable para poder agregar letras nuevas". New action `add_lyrics`, valid in the Lyrics and Now Playing views, default key `i`, configurable in `[keys]`, listed in help, docs and i18n (en, es, ja, ru).
- S2 (paste modal): "La idea es que en ese modal nuevo yo pueda cargar la lyrics que tenga en mi clipboard" / user choice: "la 1, pegando en el modal". The modal receives the text through the terminal's bracketed paste (no clipboard dependency); Enter saves it for the current track, Esc cancels.
- S3 (formats): "estas letras se pueden agregar en cualquiera de los formatos que aceptamos y la vamos a convertir a TTML esto para que sea facilmente compatible con romanizacion y traducciones". Accepted pasted formats: TTML, LRC (line and word timing), plain text. Stored as TTML in ketai's lyrics dir; romanization is then generated as today.
- S4 (detected lyrics): "lo mismo con las letras que detecte ketai, tanto para romanizacion como normales que no requieren nada, al momento de detectar la letra se convertira a TTML, se guardara en la ruta de lyrics de ketai". When the daemon discovers lyrics for a track (sidecar `.ttml/.lrc/.txt`, translation sidecars `<stem>.<tag>.<ext>`, embedded tags), the original and translations are written as TTML in the lyrics dir, whether or not they need romanization.
- S5 (delete original): "y despues se destruira la original ... Solo con una condicion la destruccion del fichero lyrics original se puede configurar para que no se destruya al convertir a TTML, por defecto vendra apagado para que no sea conflictivo con el usuario." Config `[lyrics] delete_original` (bool, default `false` = originals are kept). When `true`, the converted sidecar files are deleted only after the TTML was written and read back. Embedded lyrics are never touched.
- S6 (assumption, data safety): the TTML may be the only copy of the lyrics, so ketai stops deleting "orphan" TTMLs of tracks that left the library.
- S7 (assumption, precedence): the TTML wins over the user's files unless those files changed after the conversion (fingerprint of original + translation sources). A TTML converted from a sidecar is not replaced by embedded lyrics. Pasted lyrics record the external sources present at paste time, so they are only replaced if the user later adds or edits a lyrics file.

## Tasks

- T1 S3,S4,S7 core: generalized TTML writer (original + translations + optional romanization + source metadata) and pasted-text parser. Route: inline. Status: done (db582ab).
- T2 S3,S4,S5,S6,S7 daemon: canonical store (convert on discovery, delete originals behind the flag, no orphan deletion), generator keeps translations, protocol method `lyrics.import`, docs (protocol, config, en+es). Route: inline. Status: done (2d8faa5).
- T3 S1,S2 TUI: `add_lyrics` action and paste modal, bracketed paste, i18n, docs (tui, en+es). Route: inline. Status: done (d743905).

## Log

- L1 (2026-11-29, user): "ahorita lo que quiero es que hagas que la vista de letras y reproduciendo tengan una tecla que sea configurable para poder agregar letras nuevas, estas letras se pueden agregar en cualquiera de los formatos que aceptamos y la vamos a convertir a TTML esto para que sea facilmente compatible con romanizacion y traducciones. Y como la podemos gestionar nosotros que al momento de pasarla a TTML la guardaremos en el directorio de ketai para las letras, lo mismo con las letras que detecte ketai, tanto para romanizacion como normales que no requieren nada, al momento de detectar la letra se convertira a TTML, se guardara en la ruta de lyrics de ketai y despues se destruira la original, esto para que todo maneje el mismo formato. Solo con una condicion la destruccion del fichero lyrics original se puede configurar para que no se destruya al convertir a TTML, por defecto vendra apagado para que no sea conflictivo con el usuario."
- L2 (user): "La idea es que en ese modal nuevo yo pueda cargar la lyrics que tenga en mi clipboard"
- L3 (user, on paste vs system clipboard): "la 1, pegando en el modal"
- L4 Risk: item 1 (deletes user lyrics files behind an opt-in flag; changes what the stored TTML holds) and item 3 (protocol gains `lyrics.import`; orphan cleanup behavior changes). Independent verifier at the feature's end.
- L5 Verifier (independent, end of feature): S1-S4, S6, S7 PASS; S5 FAIL with two blockers. B1: with no usable lyrics folder the TTML lives in $XDG_RUNTIME_DIR (session only) and delete_original still deleted the originals. B2: a user `.ttml` sidecar with its own layers (romanization, unaligned translations) was deleted although those layers were not saved. Note taken too: an unreadable user TTML in the lyrics folder was overwritten.
- L6 Correction (one batch): delete only when the lyrics folder is in use (`lyrics.dir` using not null); keep a `.ttml` sidecar unless all its extra layers were saved; never overwrite a TTML without ketai metadata even if unreadable. Verifier probes added as regression tests in crates/ketai/tests/romanize.rs; all pass. Workspace 63 test binaries green, clippy clean.
- L7 (user testing, installed build): modal could not show all pasted lines -> scroll (8e8cbd5), then a real scrollbar instead of arrows (c1ae1eb); karaoke image covered the modal -> modal counts as a popup (7fa1a27); warn that pasted lyrics replace current ones + medium modal size (a5385c1); clearer warning with icon (0690024). User kept the romanization rule as is (one non-Latin character is enough).
- L8 (user): "por el momento podemos cerrar la rama de lyrics-ttml, por lo que veo todo ya esta en orden". Feature closed and merged into dev.

# Romanizacion automatica de letras

Objetivo: crate `ketai-romanize` reutilizable (TUI, GUI, movil) que romaniza coreano, cirilico, japones (kanji/kana) y chino con alineacion por tramos y tiempos; el daemon la genera en vivo y la guarda como TTML en `~/ketai/lyrics`.
Rama: `feat/romanize` (sale de `dev` en c92b32e). Entrega: commits por tarea (ask-on-risk). Tests: `cargo test` (workspace).

## Specs

- S1: Usuario: "quiero las romanizaciones sean un crate separado para que no se coman el core o el deamon, porque la idea es que se pueda reutilizar para otros projects como el cliente GUI o el cliente mobile". "aunque dije parcial creo que me iria mas por un sistema mas complejo que permita tener mejor la romanizacion".
- S2: Usuario: "quiero que mejorar el sistema para que sea capaz de romanizar las letras originales, ejemplo: ちゅ〜 chu~ pero la idea es que si hay tiempo sostenido en una de las letras o silabas se pueda romanizar eso para que sea mas facil de poder seguir y en el modo karaoke se pueda visualizar la romanizacion animada." Cada tramo romanizado sabe de que caracteres del original sale y hereda su tiempo.
- S3: Usuario: "el de japones debe tener la capacidad de trabajar con kanji, katakana y hiragana".
- S4: Diccionario japones: Usuario: "me gustaria que se pudiera embeber, pero si hay forma de extraerlo por separado sin tener que embeberlo me parece mejor para ligerar el binario, solo tener en cuenta que debe ser de una fuente oficial y confiable." -> descarga oficial (UniDic, NINJAL) con SHA-256 fijado, o feature `embed-dict`. Usuario: "agregale la opcion de redescargar en caso de que se corrompa o se elimine, y ademas debes de mostrar en la TUI donde estan los diccionarios para que el usuario los pueda agregar manualmente". Instalacion manual validada con el mismo hash.
- S5: Tiempo real: Usuario: "al momento de cargar la cancion se pueda realizar en ese momento la romanizacion y separacion de tiempos en la romanizacion para que vaya sincronizado con la letra original, y se me ocurria que se romanizara de manera asincrona para que al momento de abrir la cancion se carguen las primeras estrofas de la cancion de manera muy rapida y se despachen al momento". Original al instante, prioridad por posicion, eventos de capa, cache.
- S6: TTML: Usuario: "genera el fichero de TTML y ese ponlo como prioridad principal, en caso de que no exista pasas al LRC, y despues a los demas. Tambien la idea es que cuando se termine de romanizar la cancion se realice el fichero TTML para que ya contenga la cancion original y la romanizacion". Unificar otros formatos en el TTML: otra major (fuera de alcance).
- S7: Usuario: "si el ttml ya tiene romanizacion debes de sobreescribirla porque no podemos asegurar que tan correcta o que tan mala sea la romanizacion. Esto documentalo para que los usuarios lo sepan." El archivo original del usuario nunca se modifica (lo generado va a la carpeta de letras).
- S8: Carpeta: Usuario: "en el fichero de configuracion haz que se pueda modificar la ruta donde se guarden las lyrics, y si ketai descubre que es diferente a la ruta default ... entonces mueve los ficheros a esa ruta". "se priorice leer los lyrics de la carpeta configurada o la default y despues usar la ruta donde esta el fichero". Default: Usuario: "para evitar problemas con los ficheros de los usuarios la ruta default mejor sera esta \"~/ketai/lyrics\"". Dentro se repite la ruta relativa de la cancion.
- S9: Usuario: "debe verificar que la carpeta tenga permisos de escritura" / "en caso de no poder usar la ruta custom par el lyrics debe notificarse al cliente para que lo pueda desplegar en su TUI/GUI" / "debe de anunciarle a los clientes TUI/GUI que como no se pudo usar la ruta custom se usara la default". Evento `lyrics.dir_error` + estado consultable con `code` (`not_writable`, `not_found`, `no_space`, `move_conflict`, `default_not_writable`), `configured`, `using`. Si la default falla: romanizacion solo en memoria.
- S11 (2026-11-28) Usuario: "propongo que se deje el soporte para ambos, para que el usuario pueda decidir cual usuar, ninguno de los dos vendra en el binario por lo que se tendran si o si que descargar usando a ketai como intermediario o descargandolos de manera manual." / "en cada opcion a descargar se debe mencionar que se obtiene y que se pierde, ejemplo el de 2.1.2 \"mas ligero pero menor precision\"". Versiones: UniDic 2.1.2 (unidic-mecab-2.1.2_src.zip, 140517811 bytes) y 3.1.1 (unidic-cwj-3.1.1.zip, 551323689 bytes), de clrd.ninjal.ac.jp/unidic_archive. Sin embed-dict (reemplaza esa parte de S4). Carpeta: ~/ketai/dictionaries/ja/<version>/ (usuario propuso ~/ketai/langs; recomendado dictionaries para no confundir con los idiomas de la interfaz).
- S10: chino (pinyin) con desambiguacion por palabra. Pendiente confirmar licencia de los datos (`pinyin-data`).

## Tasks

| ID | Specs | Ruta | Estado | Evidencia |
|----|-------|------|--------|-----------|
| T1 | S1, S2 | inline | hecho (ver commit) | crate ketai-romanize: tramos alineados, deteccion de escritura, coreano (RR) y cirilico (ru/uk) |
| T2 | S3, S4 | - | pendiente | japones: analizador + diccionario (descarga verificada, embed-dict, redescarga, ruta visible) |
| T3 | S2 | inline | hecho (ver commit) | alineacion de tiempos: tramos heredan tiempos de palabras/silabas del original |
| T4 | S5-S9 | T4a/T4b delegados en paralelo (worktrees), T4c inline | hecho a09a400, a47493e, 109ddec | daemon: romanizacion asincrona, cache, TTML generado, orden de lectura, `[lyrics] dir`, mover, permisos, `lyrics.dir_error` |
| T5 | S2, S4, S9 | inline | parcial: aviso y popup de carpeta de letras hechos; popup de diccionarios va con T2 | TUI: romanizacion animada en karaoke, popups de diccionarios y de carpeta de letras, aviso de carpeta |
| T6 | S10 | - | pendiente | chino |
| T7 | S6-S9 | - | pendiente | docs en/es (incluye aviso de reemplazo de romanizacion y cambio de prioridad de lectura) |

## Log

- L1 (2026-11-28) Pedido de arranque: "cierra i18n y arranca con romanize". Diseno acordado en la conversacion (S1-S10). Decisiones: no inventar formato propio (TTML ya cubre original + transliterations + translations y ketai lo lee, docs/protocol.md:772); formato propio queda como posible major aparte. Licencias: kakasi (GPL) y CC-CEDICT/JMdict (CC BY-SA) descartados; UniDic BSD.
- L2 i18n integrado en dev (c92b32e), suite del workspace en verde.
- T1: crate con Segment{source, text, sustained}, detect(), coreano RR con reglas entre silabas (ligadura, nasalizacion, ㄹ, aspiracion, palatalizacion), ruso legible (ё=yo, е=ye inicial), ucraniano oficial 2010. 9 tests (RED observado: no compilaba), clippy limpio.
- Orden: T3 -> T4 -> T5 antes que T2 (japones). Motivo: el flujo completo (tiempos, daemon, TTML, TUI) se puede probar de punta a punta con coreano y ruso, sin red ni diccionario; T2 necesita descargar UniDic para fijar su SHA-256 y armar el diccionario compilado.
- T4: T4a escritor TTML + discover_with (generado primero, descarta otras romanizaciones). T4b lyrics_dir.rs (sin RED previo: el writer escribio codigo y tests juntos). T4c: generacion en el worker despues de responder (original al instante) + lyrics.changed, TTML en carpeta de letras (o XDG_RUNTIME_DIR si no hay), offset del LRC aplicado a los tiempos, regeneracion si las letras del usuario son mas nuevas, metodo/evento lyrics.dir, HOME aislado en el harness de tests. Prioridad por posicion: no hace falta para ko/ru (toda la cancion en un paso); revisar con japones (T2) midiendo.
- T7 parcial: protocol.md y config.md (en/es), dist/config.toml.
- T5 parcial: TUI pide lyrics.dir al conectar, escucha el evento, muestra el aviso traducido por codigo en la ultima fila y el popup "Carpeta de letras…" en la paleta. Romanizacion animada en karaoke: usa el mecanismo existente (capa primaria con words), sin prueba manual todavia.
- (2026-11-28) Usuario: "vale ahora si esta correcta la implementacion del romarizer para ruso y hangul(coreano), implementa los demas" (chino sin verificacion manual; japones lo prueba el usuario). Prototipo de UniDic+Lindera delegado (descarga, SHA-256, compilacion, medidas).

[English](README.md) | **Espanol**

# Waybar

Un bloque simple de "reproduciendo ahora" para [Waybar](https://github.com/Alexays/Waybar):
la portada y `artista - titulo` de la cancion actual, leidos de ketai por
MPRIS con `playerctl`.

- Los nombres largos se desplazan horizontalmente dentro de un ancho fijo (24 caracteres).
- En pausa, la portada se oscurece y se dibuja un simbolo de pausa encima,
  visible en portadas claras y oscuras.
- Hacer click en la portada o el nombre alterna reproducir/pausar.
- El bloque se actualiza apenas ketai cambia de estado o de cancion.

Requisitos: `playerctl`, `ffmpeg` y una fuente monoespaciada.

La portada la da ketai: la publica por MPRIS como `mpris:artUrl`, tanto la
imagen de la carpeta de la cancion (`cover.jpg`, `folder.png`...) como el
arte embebido en el audio. `ffmpeg` solo dibuja la variante en pausa, y lee
el arte embebido para otros reproductores que no publican `mpris:artUrl`.

| Archivo | Para que sirve |
|---|---|
| `config.jsonc` | Definiciones de modulos para pegar en tu config de Waybar |
| `style.css` | Espacio entre la portada y el nombre |
| `scripts/media-title.sh` | Imprime el nombre, con scroll cuando es largo |
| `scripts/media-cover.sh` | Imprime la ruta de la portada (`mpris:artUrl`, o arte embebido via `ffmpeg`), con la variante en pausa |
| `scripts/media-watch.sh` | Sigue a ketai y avisa a Waybar (`RTMIN+8`) cuando cambia el estado, la cancion o la portada |
| `scripts/media-prev.sh` | Reinicia la cancion, o va a la anterior en sus primeros 3 segundos |
| `hyprland.conf` | Atajos opcionales `SUPER+[` / `SUPER+]` para Hyprland |

## Instalacion

```sh
mkdir -p ~/.config/waybar/scripts
cp scripts/*.sh ~/.config/waybar/scripts/
chmod +x ~/.config/waybar/scripts/media-*.sh
```

Despues pega `config.jsonc` en tu barra, agrega `style.css` a tu estilo de
Waybar y recarga Waybar (`pkill -SIGUSR2 waybar`).

`-p ketai,%any` prefiere ketai y si no esta usa cualquier otro reproductor MPRIS.
Las portadas se guardan en `~/.cache/waybar-media`. Para cambiar el ancho,
edita `WIDTH` en `media-title.sh`.

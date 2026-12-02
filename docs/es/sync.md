[English](../sync.md) | **Espanol**

# Sincronizar con el telefono

ketai puede copiar la musica que elijas en la PC a ketai en tu telefono: las
canciones, sus letras (con romanizacion y traducciones) y tus playlists. La
musica va en un solo sentido: **esta PC -> telefono**.

## Que necesitas

- ketai en el telefono, con su carpeta compartida `ketai/` elegida (al
  lado de Music y Download).
- Para Wi-Fi: la PC y el telefono en la misma red.
- Para USB: `adb` (platform-tools de Android) y la depuracion USB activada.

## 1. Elegir que mandar

En la TUI aprieta `Y` (o `Ctrl+P` -> *Sincronizar con el telefono*). Ves tus
carpetas de la biblioteca y tus playlists:

| Tecla | Hace |
|---|---|
| `Espacio` (o un clic) | marcar o desmarcar |
| `Enter` | guardar la eleccion |
| flechas, `j` `k`, rueda, `RePag` `AvPag`, `Inicio` `Fin` | moverse por la lista |

La eleccion se recuerda, y `ketai sync` usa la misma. Las carpetas no se
convierten en playlists: en el telefono aparecen en *Folders*, y tus
playlists siguen siendo playlists.

## 2a. Mandar por Wi-Fi (codigo QR)

En la misma pantalla aprieta `p`, o corre `ketai sync` en una terminal.
Aparece un codigo QR. En el telefono abre ketai -> *Folders* -> *Sync from
PC* y escanealo.

- Mientras el telefono baja, la TUI (y `ketai sync`) muestran "Telefono
  conectado" y cuantas canciones y MB van.
- Solo se baja lo que el telefono todavia no tiene.
- La ventana se cierra sola despues de 10 minutos sin actividad
  (`ketai sync --minutes 30` para mas); nunca se cierra mientras el
  telefono baja, por grande que sea la sincronizacion. `u` en la TUI, `Enter` o `Ctrl+C` en `ketai sync` la cierran
  antes. `Esc` solo cierra la pantalla de la TUI: la ventana sigue abierta y
  cualquier cliente ve el mismo avance.

## 2b. Mandar por USB

```sh
ketai sync --usb
```

Copia la misma eleccion con `adb`. Con mas de un dispositivo conectado,
elige uno con `--serial <dispositivo>` (`adb devices` los lista).

## Que queda en el telefono

Todo va a la carpeta `ketai/` del telefono:

| Carpeta | Contenido |
|---|---|
| `music/` | las canciones |
| `lyrics/` | las letras, una por cancion |
| `playlists/` | tus playlists (`.m3u8`) |
| `.ketai/manifest.json` | lo que se mando, para mandar solo lo nuevo la proxima vez |

- **Las canciones repetidas se mandan una vez.** Si el mismo archivo esta
  en varias carpetas, el telefono guarda una copia y la muestra en cada una
  de esas carpetas. Dos archivos distintos con el mismo nombre se guardan
  los dos (el segundo lleva el inicio de su huella en el nombre), asi no se
  pierde ninguna cancion.
- **Las playlists se unen, no se reemplazan.** Si una playlist que mandas
  ya existe en el telefono (por ejemplo `Favoritos`), se unen sin repetir
  canciones. `[sync] playlist_priority` decide que orden va primero; por
  defecto el del telefono.
- **Los grupos y las imagenes de las playlists tambien viajan.** El
  telefono recibe los grupos de la PC, en que grupo esta cada playlist
  enviada, su imagen, y lo que renombraste o borraste en la PC. Lo que
  cambiaste en el telefono desde la ultima sincronizacion queda como esta.
  Por ahora va solo PC -> telefono; mandar los cambios del telefono a la PC
  llega con la actualizacion telefono -> PC.
- **No se borra nada de la musica del telefono.** Desmarcar una carpeta deja
  de mandarla; lo que ya esta en el telefono queda.

## Configuracion

En `~/.config/ketai/config.toml` ([config.md](config.md#sync)):

```toml
[sync]
playlist_priority = "phone"   # o "pc"
port = 47800                  # puerto del Wi-Fi; 0 = cualquiera libre
```

## Seguridad

- La ventana de Wi-Fi es de solo lectura: sirve solo lo que elegiste,
  nunca otros archivos.
- Solo responde a dispositivos de tu red local, y solo con la clave del
  QR. El primer telefono que la usa se queda con la ventana: otro
  dispositivo es rechazado aunque tenga la clave.
- Es HTTP sin cifrar en tu red local. En una red en la que no confias (un
  cafe, un hotel), usa `ketai sync --usb`.

## Firewall

La ventana de Wi-Fi usa el puerto `47800`. Si el telefono no se conecta y
tienes un firewall, permitelo una vez:

```sh
sudo ufw allow 47800/tcp
# o, con firewalld:
sudo firewall-cmd --permanent --add-port=47800/tcp && sudo firewall-cmd --reload
```

## Problemas

| Lo que ves | Que hacer |
|---|---|
| `nothing selected` | marca carpetas o playlists con `Y` y guarda con `Enter` |
| `no local network address` | conecta la PC a Wi-Fi o Ethernet |
| `port 47800 is in use` | otro programa lo usa: cambia `[sync] port` |
| El telefono no se conecta | misma red Wi-Fi? firewall? (ver arriba) |
| `The PC refused the connection` en el telefono | la ventana se cerro u otro dispositivo la tomo: muestra un codigo nuevo (`p`) y escanea otra vez |
| `adb: ...` con `--usb` | instala platform-tools, activa la depuracion USB y acepta el aviso en el telefono |

Los detalles para programas (metodos y eventos) estan en
[protocol.md](protocol.md#sincronizacion-con-el-telefono).

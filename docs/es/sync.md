[English](../sync.md) | **Espanol**

# Sincronizar con el telefono

ketai puede copiar la musica que elijas en la PC a ketai en tu telefono: las
canciones, sus letras (con romanizacion y traducciones) y tus playlists.
Tambien funciona al reves: las canciones y los cambios de playlists hechos
en el telefono pueden volver a la PC.

## Que necesitas

- ketai en el telefono, con su carpeta compartida `ketai/` elegida (al
  lado de Music y Download).
- Para Wi-Fi: la PC y el telefono en la misma red.
- Un cliente que maneje la sincronizacion, por ejemplo el cliente oficial de
  terminal (se distribuye por separado como binario precompilado), o tu
  propio programa con el protocolo.
- Para USB: un cliente que lo soporte, `adb` (platform-tools de Android) y la
  depuracion USB activada.

## 1. Elegir que mandar

Desde un cliente, elegi carpetas de la biblioteca y playlists. El daemon
guarda la eleccion (`sync.options` lista lo que se puede elegir,
`sync.select` la guarda), asi que todos los clientes y todas las
sincronizaciones usan la misma. Las carpetas no se convierten en playlists:
en el telefono aparecen en *Folders*, y tus playlists siguen siendo
playlists.

## 2a. Mandar por Wi-Fi (codigo QR)

Desde un cliente, abri una ventana de emparejamiento (`sync.pair`). El
daemon levanta un pequeno servidor HTTP en tu red local y el cliente muestra
un codigo QR con su direccion y una clave de un solo uso. En el telefono
abre ketai -> *Folders* -> *Sync from PC* y escanealo.

- Mientras el telefono baja, todos los clientes ven "Telefono conectado" y
  cuantas canciones y MB van (`sync.pairing`, evento `sync.changed`).
- Solo se baja lo que el telefono todavia no tiene.
- La ventana se cierra sola despues de 10 minutos sin actividad (`minutes`
  en `sync.pair`, hasta 60); nunca se cierra mientras el telefono baja, por
  grande que sea la sincronizacion. Un cliente la puede cerrar antes
  (`sync.unpair`). La ventana es del daemon, no del cliente que la abrio:
  cerrar ese cliente la deja abierta.

## 2b. Mandar por USB

Un cliente puede copiar la misma eleccion con `adb` en vez de Wi-Fi: le pide
al daemon el plan (`sync.plan`: el manifiesto y los archivos a copiar) y los
sube a la carpeta `ketai/` del telefono.

## Que queda en el telefono

Todo va a la carpeta `ketai/` del telefono:

| Carpeta | Contenido |
|---|---|
| `music/` | las canciones, cada una en la misma carpeta relativa que tiene en la PC (`music/kpop/ballads/cancion.ogg`) |
| `lyrics/` | las letras, una por cancion |
| `playlists/` | tus playlists (`.m3u8`) |
| `.ketai/manifest.json` | lo que se mando, para mandar solo lo nuevo la proxima vez |

- **Carpetas reales.** El manifiesto (version 2) tiene una entrada por
  archivo, con su ruta relativa `<carpeta>/<nombre del archivo>`; el telefono
  guarda cada archivo en esa ruta dentro de `music/`. La misma cancion en dos
  carpetas son dos entradas con el mismo hash y distinta ruta, y comparten la
  letra. Los nombres de carpeta y de archivo se limpian para el telefono (se
  descartan las partes vacias, `.` y `..` de la carpeta, `\ : * ? " < > |`
  pasan a `_`, y un `.` al inicio pasa a `_` para que el telefono no oculte
  el archivo). Dos archivos
  distintos con el mismo nombre en la misma carpeta se guardan los dos (el
  segundo lleva el inicio de su huella en el nombre), asi no se pierde
  ninguna cancion.
- **Las playlists se unen, no se reemplazan.** Si una playlist que mandas
  ya existe en el telefono (por ejemplo `Favoritos`), se unen sin repetir
  canciones. `[sync] playlist_priority` decide que orden va primero; por
  defecto el del telefono.
- **Los favoritos viajan siempre**, aunque no los marques, pero solo con
  las canciones que se mandan: un favorito de una carpeta que no elegiste
  no se manda.
- **Los grupos y las imagenes de las playlists tambien viajan.** El
  telefono recibe los grupos de la PC, en que grupo esta cada playlist
  enviada, su imagen, y lo que renombraste o borraste en la PC. Lo que
  cambiaste en el telefono desde la ultima sincronizacion queda como esta.
- **No se borra nada de la musica del telefono.** Desmarcar una carpeta deja
  de mandarla; lo que ya esta en el telefono queda.

## Mandar del telefono a la PC

En la pantalla de sincronizar del telefono elegi la direccion antes de
escanear: *PC to phone*, *Phone to PC* o *Both ways*. Del lado de la PC es
la misma ventana de Wi-Fi, abierta desde un cliente.

- **Las canciones** que solo estan en el telefono van a `~/ketai/mobile/`
  en la PC, una carpeta de la biblioteca que ketai siempre lee, asi que
  aparecen enseguida. Una cancion que la PC ya tiene (el mismo archivo, o
  el mismo audio empaquetado de nuevo) no se manda, aunque esa carpeta
  nunca se haya sincronizado. Una subida cortada sigue donde quedo la
  proxima vez.
- **Las playlists, los grupos y las imagenes** se unen en los dos
  sentidos: lo que creaste, renombraste, cambiaste de grupo o borraste en
  cualquier lado queda igual en los dos. Las canciones de una playlist que
  la PC no tiene quedan afuera de ella.
- **Los favoritos** marcados en el telefono se suman a los favoritos de la
  PC. Solo se agregan: quitar un favorito en el telefono no lo quita en la
  PC.
- **Conflictos.** Si la misma playlist o grupo cambio en los dos lados
  desde la ultima sincronizacion, el telefono muestra cada uno con la
  version mas reciente marcada. Elegi *PC* o *Phone* en cada uno y toca
  *Apply*, o *Stop sync*: entonces no cambia nada en ningun lado.
- **El historial de reproducciones** tambien se une: la PC anota lo que
  reproduce (en `~/.local/share/ketai/history.db`) y, al final de cada
  sincronizacion, el telefono y la PC se pasan las reproducciones que le
  faltan al otro. Repetirlo nunca duplica nada, y un fallo aca nunca hace
  fallar la sincronizacion de archivos.
- **No se sobrescribe ni se borra nada** en el disco de la PC: una cancion
  recibida siempre es un archivo nuevo.

## Configuracion

En `~/.config/ketai/config.toml` ([config.md](config.md#sync)):

```toml
[sync]
playlist_priority = "phone"   # o "pc"
port = 47800                  # puerto del Wi-Fi; 0 = cualquiera libre
```

## Seguridad

- La ventana de Wi-Fi sirve solo lo que elegiste, nunca otros archivos.
  Solo escribe canciones en `~/ketai/mobile/` e imagenes de playlists,
  despues de comprobar que cada una llego completa y sin cambios.
- Solo responde a dispositivos de tu red local, y solo con la clave del
  QR. El primer telefono que la usa se queda con la ventana: otro
  dispositivo es rechazado aunque tenga la clave.
- Es HTTP sin cifrar en tu red local. En una red en la que no confias (un
  cafe, un hotel), sincroniza por USB.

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
| `nothing selected` | primero elegi carpetas o playlists desde un cliente |
| `no local network address` | conecta la PC a Wi-Fi o Ethernet |
| `port 47800 is in use` | otro programa lo usa: cambia `[sync] port` |
| El telefono no se conecta | misma red Wi-Fi? firewall? (ver arriba) |
| `The PC refused the connection` en el telefono | la ventana se cerro u otro dispositivo la tomo: abri una ventana nueva desde un cliente y escanea otra vez |
| `the playlists changed during the sync: sync again` en el telefono | algo cambio mientras elegias los conflictos: sincroniza de nuevo |
| `adb: ...` por USB | instala platform-tools, activa la depuracion USB y acepta el aviso en el telefono |

Los detalles para programas (metodos y eventos) estan en
[protocol.md](protocol.md#sincronizacion-con-el-telefono).

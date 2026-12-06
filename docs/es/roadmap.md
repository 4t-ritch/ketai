[English](../roadmap.md) | **Espanol**

# Roadmap

Funciones del nucleo planificadas despues de v1: el daemon, el protocolo y
las bibliotecas del nucleo. Las funciones de los clientes (el cliente oficial
de terminal y la app de Android) se planifican con esos clientes, que se
distribuyen por separado.

## Proxima major update

### Fuentes remotas con descarga a cache

La v1 solo reproduce archivos locales (`file://`). Esta actualizacion agrega
pistas remotas.

- Fuentes `http(s)://` que apuntan a archivos de audio. Antes de empezar se
  define si se suma algun otro tipo de fuente.
- Cliente HTTP con TLS sincronico (por ejemplo `ureq` con `rustls`), en un
  thread propio, sin async.
- Descarga a `$XDG_CACHE_HOME/ketai/` con limite de tamano; la reproduccion
  arranca mientras descarga (`status: "buffering"`).
- Evento `download.progress` (topico `cache`), ya reservado en el protocolo.
- Letras y caratulas para pistas remotas.

### Posicion de reproduccion mas fina

Hoy el daemon informa la posicion una vez por segundo y los clientes la
interpolan. Los clientes que dibujan video o karaoke con shaders necesitan un
reloj mas preciso, asi que el protocolo podria sumar un evento de posicion
mas fino o una marca de tiempo en cada aviso; es un agregado opcional y no
rompe a los clientes existentes.

### Estimacion de tiempos por palabra basada en diccionario

Reemplazar la estimacion proporcional por caracteres (`word-estimated`) por
una estimacion fonetica, sin depender de IA, para obtener un resultado
inicial bastante cercano.

Idea:

- Con los diccionarios de la romanizacion automatica, segmentar cada linea
  en unidades foneticas (moras en japones, silabas en coreano y chino,
  silabas en idiomas con alfabeto latino o cirilico).
- Asignar duracion a cada unidad con un modelo simple por idioma. Las
  vocales sostenidas concentran la mayor parte del tiempo de una linea; si se
  conocen la duracion de la linea y la de los sostenidos, el resto se reparte
  entre las unidades cortas.
- La hipotesis inicial (a validar con letras reales sincronizadas por
  palabra) es que este reparto acierta en la gran mayoria de los casos para
  romanizaciones.

Fases:

1. **Romanizacion**: estimar los tiempos de una capa romanizada a partir de
   la duracion de cada linea. Es el caso con menor margen de error porque la
   romanizacion sigue la fonetica del original.
2. **Traduccion**: mas pasos y mas margen de error. Una aproximacion posible
   es trabajar con pares de romanizacion entre idiomas para alinear segmentos
   antes de repartir tiempos.

Impacto en el protocolo:

- Nuevo nivel de tiempo, por ejemplo `word-phonetic`, distinto de
  `word-estimated`, para que el cliente sepa que metodo se uso.
- Medir la precision contra un conjunto de letras con tiempos reales antes de
  activarla por defecto.

### Traduccion automatica de letras

Agregar una capa traducida a las letras, junto a la romanizada, sin depender
de servicios en linea: la traduccion corre en la computadora, en la CPU, con
un costo bajo (referencia: la mitad de una PC de 6 nucleos con 14 GB de RAM).

- Modelo: PLaMo 3 Translate 0.8B (Preferred Networks), cuantizado a 4 bits
  (unos 0.6 GB). No va en el binario: se descarga bajo demanda, como el
  diccionario UniDic. Su licencia (PLaMo Community License) es gratuita para
  uso personal y no comercial; ketai no lo redistribuye.
- Runtime: llama.cpp, con el prompt escrito directamente en el formato PFML3
  del modelo. Hace falta una version reciente (tiene que conocer el
  tokenizer `plamo3`). Antes de empezar se decide si se enlaza como
  biblioteca o se ejecuta como proceso aparte.
- Linea por linea, para que cada traduccion quede alineada con su
  timestamp. Las lineas repetidas (estribillos) se traducen una vez. Cada
  linea lleva como historial las 4 lineas previas con sus traducciones.
- Entra en la misma cola del worker de letras que la romanizacion, como capa
  `translation`, y el resultado se guarda en cache: una cancion se traduce
  una sola vez. La siguiente pista se puede traducir mientras suena la
  actual.
- Resultados del spike (noviembre de 2026, 6 canciones reales en coreano,
  japones y ruso, a ingles y espanol, 3 hilos de CPU):
  - PLaMo 0.8B con historial: de 7 a 27 s por cancion, unos 1.7 GB de
    memoria pico. La mejor calidad de los modelos probados.
  - El historial corrige los peores errores de traducir lineas sueltas:
    lineas que se romanizaban en lugar de traducirse, la persona o el
    genero equivocados y la perdida de sentido.
  - Pasar la letra completa como contexto mejora un poco mas pero es de 2 a
    3 veces mas lento; no compensa por defecto.
  - LMT-60 1.7B (Apache 2.0) quedo cerca en calidad pero usa mas memoria y
    falla mas en japones; LMT-60 0.6B comete demasiados errores.
  - Falta probar: chino, ucraniano y los pares que terminan en japones,
    coreano o chino.
- Modelos descartados: HY-MT1.5 (su licencia excluye a la Union Europea, el
  Reino Unido y Corea del Sur) y los modelos OPUS-MT (menor calidad y faltan
  la mayoria de los pares entre idiomas asiaticos).

### Compatibilidad con Windows

v1 corre en Linux: depende de sockets Unix, systemd y MPRIS (D-Bus). Esta actualizacion hace que el daemon funcione
en Windows.

- El daemon escucha en un named pipe o en un puerto TCP local en lugar de un
  socket Unix, con el mismo protocolo.
- Arranca con la sesion mediante un mecanismo de Windows (por ejemplo una
  tarea programada o un servicio de usuario) en lugar de systemd,
  manteniendo la idea de arrancar solo cuando un cliente lo necesita, si
  Windows lo permite.
- Teclas multimedia y el panel multimedia del sistema mediante la API de
  Windows (System Media Transport Controls), en lugar de MPRIS.
- Antes de empezar se decide como se elige la salida de audio en Windows y
  que funciones quedan solo para Linux.

### Conexion de clientes moviles con codigo QR

Hoy los clientes se conectan por un socket Unix local. Esta actualizacion
permite que un telefono en la misma red se conecte al daemon escaneando un
codigo QR.

- El daemon puede escuchar en la red local (apagado por defecto), con
  cifrado y autenticacion: nadie se conecta sin emparejarse.
- Un cliente muestra un codigo QR con la direccion y una clave de
  emparejamiento; escanearlo alcanza para conectarse, sin escribir nada.
- Los dispositivos emparejados se pueden listar y revocar.
- Requiere un transporte de red que hoy no existe: el protocolo sigue igual,
  solo cambia por donde viaja.
- Antes de empezar se decide que esquema de cifrado se usa y cuanto dura una
  clave de emparejamiento.

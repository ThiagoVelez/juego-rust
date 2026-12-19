# Etapa 4: herramientas y multijugador por LAN

Diseño de la etapa 4 de SurvivalForest (versión 0.4.0). Parte del diseño general
(`2026-11-12-juego-de-bloques-design.md`, puntos 7 y 8 y secciones 8.4 y 8.5) y de
lo que ya existe tras la etapa 3.

## Intención

Las etapas 1 a 3 dieron un mundo, supervivencia y vida. Esta etapa añade lo que
hace falta para orientarse y aprender el juego sin salir de él (mapa, panel de
información, lista de recetas). También permite jugar con amigos en la misma red.

Quien juega debe poder:
- saber dónde está y volver a un sitio marcado;
- saber qué tiene delante y con qué se rompe;
- descubrir cómo se hace un objeto y para qué sirve, sin buscar en internet;
- abrir su mundo a la red de su casa para que hasta 9 amigos entren y jueguen con él.

## Objetivos

1. **Minimapa** en la esquina superior derecha, con **M** para verlo a pantalla
   completa, y **marcadores** con nombre, color e icono.
2. **Panel «qué estoy mirando»**: nombre del bloque o criatura, su vida, la
   herramienta adecuada y el mod de origen.
3. **Lista de objetos** a la derecha de las pantallas de inventario, con buscador.
   Al hacer clic en un objeto se ve su receta, y también en qué recetas se usa.
4. **Multijugador por LAN**: un jugador abre su mundo a la red local y hasta
   **10 jugadores en total** juegan juntos.

## No objetivos

- Juego por internet, servidor dedicado, NAT o retransmisión. Solo LAN. Sí se
  puede escribir una IP a mano, que sirve en la misma red.
- Chat de texto. Solo hay avisos de entrada y salida.
- Que los mods sean de verdad (llegan en la etapa 5). El campo «mod de origen»
  existe y hoy siempre dice «SurvivalForest».
- Antitrampas. En una LAN entre amigos se confía en el cliente para su propio
  movimiento, inventario y vida.
- Compartir los marcadores entre jugadores.

## Anti-objetivos

Esto sería un fracaso aunque funcione técnicamente:
- Que entrar a una partida LAN se sienta como otro juego: el mundo, los
  controles y las pantallas deben ser los mismos que en un jugador.
- Que una desconexión o un cliente que se cuelga deje al anfitrión colgado o
  corrompa el mundo guardado.
- Que el minimapa o la lista de recetas bajen los FPS de forma notable.
- Emojis en cualquier texto o icono. Los iconos de marcadores son dibujos de
  líneas pintados por código, como los demás iconos del juego.

## Restricciones

- Rust 1.97, edición 2024, Bevy 0.20, como el resto del proyecto. Datos en RON.
- Las reglas sin gráficos van en `survivalforest-sim`. El protocolo de red va en
  un crate nuevo, `survivalforest-net`, sin Bevy, como pide el diseño general.
- Textos en español.
- Los mundos de la etapa 3 se abren sin perder nada.
- La CI actual (fmt, clippy con `-D warnings`, pruebas en Ubuntu y Windows, y
  arranque con pantalla virtual) sigue en verde.
- Máximo 10 jugadores por mundo, anfitrión incluido.

## Enfoques considerados

### Transporte de red
1. **`renet` o `lightyear`** (UDP fiable y no fiable). Lo propone el diseño
   general como ejemplo. Su compatibilidad con Bevy 0.20 es dudosa, y meten
   mucha dependencia para 10 jugadores en una LAN.
2. **TCP propio** con tramas de longitud prefijada, más UDP solo para
   anunciarse en la LAN. Usa únicamente `std::net`, más `postcard` y
   `lz4_flex`, que ya están en el proyecto. En una LAN la latencia de TCP es de
   milisegundos y el orden garantizado simplifica mucho. A cambio, un paquete
   perdido retrasa a los siguientes, cosa casi inexistente en una red local.
3. **QUIC** (`quinn`): fiable y moderno, pero añade async y TLS sin que hagan falta.

**Elegido: 2**, TCP propio. Es decisión del constructor: el diseño general
nombra `renet` y `lightyear` como ejemplos. El protocolo queda aislado en
`survivalforest-net` para poder cambiar el transporte más adelante.

### Mundo en los clientes
1. Enviar todos los chunks comprimidos desde el anfitrión.
2. **El cliente pide cada columna al anfitrión**, que responde con sus bytes si
   está modificada (en memoria o en disco) o con «sin cambios». En ese caso el
   cliente la genera con la semilla, igual que haría el anfitrión.
3. Enviar solo la semilla más una lista de ediciones.

**Elegido: 2**. Cumple el «se envían los chunks comprimidos» del diseño, pero
sin mandar lo que el cliente puede generar igual. Una sola fuente de verdad (el
anfitrión) evita desajustes. El formato es el mismo que el de disco
(`region::decode_chunk`).

### Autoridad
1. Servidor con autoridad total, incluido el movimiento.
2. **Mixto**: el anfitrión manda sobre el mundo (bloques, baúles, hornos,
   objetos en el suelo, criaturas, clima, hora y fuego). Cada cliente manda
   sobre su propio jugador (movimiento, inventario, vida, hambre y crafteo).

**Elegido: 2**. Reutiliza la física y la supervivencia que ya corren en el
cliente sin rehacerlas, y en una LAN entre amigos no hacen falta antitrampas.

## Diseño

### 1. Panel «qué estoy mirando»

- Panel pequeño arriba en el centro, con el icono y el nombre de lo que se mira
  (el mismo raycast de 5 bloques que usa romper y golpear).
- **Bloque**:
  - nombre;
  - «Se rompe con: Pico (piedra o mejor)», o «Se rompe con la mano», o
    «No se puede romper»;
  - si hace falta la herramienta para que suelte algo, la línea va en rojo
    cuando la herramienta en la mano no sirve;
  - en supervivencia, mientras se pica, «Vida» es una barra con lo que le falta
    al bloque para romperse.
- **Criatura**: nombre, vida en corazones (vida actual / máxima) y si es
  pacífica, neutral u hostil.
- **Mod de origen** en gris pequeño: hoy siempre «SurvivalForest».
- Se oculta si no se mira nada. Un ajuste nuevo, «Panel de información:
  Sí/No», lo apaga.
- La lógica, `look::describe`, es pura y está en `survivalforest-sim`. Devuelve
  un `LookInfo` con textos y valores para que el cliente solo lo dibuje.

### 2. Lista de objetos y recetas

- Se ve al abrir el inventario, la mesa, el horno, el baúl o la piedra de
  amolar: una columna a la derecha con una rejilla de iconos de todos los
  objetos y un **buscador** arriba.
- El buscador filtra por nombre en español sin distinguir mayúsculas ni tildes:
  «platano» encuentra «Plátano asado».
- Al hacer clic en un objeto, la columna muestra su **receta**:
  - rejilla de 2×2 o 3×3 con los iconos de los ingredientes y el resultado con
    su cantidad;
  - debajo, dónde se hace: «Inventario» si cabe en 2×2, «Mesa de trabajo» o
    «Horno»;
  - si hay varias recetas, flechas para pasar de una a otra.
- Una pestaña **«Usos»** lista las recetas en que el objeto es ingrediente (de
  crafteo y de horno) y si sirve de combustible. Hacer clic en un ingrediente o
  en un resultado navega a ese objeto. Un botón «Atrás» vuelve, con un historial
  de hasta 20 pasos.
- Sin receta (bloques naturales): «Se encuentra en el mundo».
- En creativo, la lista de todos los objetos del centro sigue igual. La columna
  de recetas se ve también.
- La lógica es pura y está en `survivalforest-sim::recipe_book`: `search`,
  `recipes_for` (crafteo y horno) y `uses_of`.

### 3. Minimapa

- Cuadrado de 160×160 píxeles arriba a la derecha (bajo el panel F3 si está
  abierto), un bloque por píxel, con el norte arriba.
- En el centro, una flecha con la dirección en que mira el jugador. Debajo,
  las coordenadas X y Z.
- Color de cada columna:
  - el color medio de la textura de la cara superior del bloque más alto;
  - el agua se ve azul, más oscura cuanto más profunda;
  - se aclara o se oscurece según la altura comparada con el vecino del norte,
    para que se lea el relieve.
- Lo no explorado se ve gris oscuro.
- Los colores se calculan por chunk (una tesela de 16×16) en una tarea aparte al
  cargar o editar el chunk, y se guardan en caché. La imagen del minimapa se
  recompone cuando el jugador cambia de bloque, como mucho 10 veces por segundo.
- Las teselas exploradas se guardan en el mundo (`map.bin`, postcard + lz4) y se
  cargan al entrar, así el mapa grande recuerda lo explorado.
- De noche, el minimapa se oscurece un poco, sin perder legibilidad.

### 4. Mapa grande y marcadores

- **M** abre el mapa a pantalla completa (otra pulsación de M o Esc lo cierra).
  Suelta el ratón, como las demás pantallas.
- Rueda: zoom con 0,5, 1, 2 y 4 píxeles por bloque. Arrastrar con clic
  izquierdo mueve el mapa. Abajo se muestran las coordenadas bajo el cursor.
- **Marcadores**:
  - tienen nombre (hasta 24 caracteres), uno de 8 colores (blanco, verde,
    amarillo, naranja, rojo, morado, azul y cian) y uno de 8 iconos de líneas
    (casa, cueva, estrella, bandera, calavera, árbol, pico, corazón);
  - clic derecho en el mapa abre una ventanita para crear uno ahí, con un campo
    de nombre, los colores y los iconos;
  - clic derecho sobre un marcador lo edita o lo borra;
  - **N** en el juego crea al instante un marcador «Marcador N» en los pies del
    jugador, con bandera blanca;
  - al morir se crea o se mueve el marcador «Muerte» (calavera roja).
- Los marcadores se ven en el mapa grande y en el minimapa. Los que quedan
  fuera del minimapa se pegan a su borde, en su dirección.
- Se guardan en `markers.ron` en la carpeta del mundo. En una partida LAN, cada
  cliente guarda los suyos en su carpeta de datos, por mundo
  (`servidores/<nombre>-<semilla>/markers.ron`).
- Los otros jugadores de una partida LAN se ven como puntos con su color y su
  nombre al pasar el cursor por encima.
- La lógica es pura y está en `survivalforest-sim::markers`: `Markers` (crear,
  editar, borrar, marcador de muerte, guardar y cargar) y la conversión entre
  mundo y mapa.

### 5. Multijugador por LAN

#### Flujo para quien juega
- **Abrir**: en la pausa, el botón «Abrir a LAN» abre el mundo. Se ve el aviso
  «Mundo abierto en la LAN (puerto 47800)». Se puede cerrar con «Cerrar LAN»,
  que desconecta a todos.
- **Entrar**: en el menú principal, el botón «Multijugador» lleva a una
  pantalla con:
  - la lista de partidas de la LAN, con nombre del mundo, anfitrión, jugadores
    (por ejemplo 3/10) y modo;
  - las de otra versión salen en gris con «Versión distinta»;
  - un campo «Conectar a una IP», que admite `ip` o `ip:puerto`;
  - un botón «Actualizar».
- **Nombre de jugador**: un ajuste nuevo, «Nombre», de hasta 16 caracteres.
  Por defecto es «Jugador» más 3 cifras al azar, que se guardan.
- Al entrar o salir alguien, todos ven arriba a la izquierda un aviso de unos
  5 segundos: «Ana se unió a la partida» o «Ana salió de la partida».
- **Rechazos**, con el mensaje visible en la pantalla Multijugador:
  - «La partida está llena (10/10)»;
  - «Ya hay un jugador llamado Ana»;
  - «Versión distinta: el anfitrión tiene la 0.4.1»;
  - «No se pudo conectar».
- Si el anfitrión se va o se pierde la conexión, el cliente vuelve al menú con
  «Se perdió la conexión con el anfitrión».
- Las teclas y pantallas son las mismas. En el cliente, F3+T (tiempo ×100) y
  F3+F7 (clima) no hacen nada, porque el tiempo y el clima son del anfitrión.

#### Red
- Juego por **TCP**, puerto 47800 (si está ocupado se prueban hasta el 47809).
  Cada mensaje es una trama: longitud u32 en little endian, de como máximo
  4 MiB, seguida del mensaje en postcard. Las columnas viajan ya comprimidas.
- **Anuncio por UDP**: cada segundo, a broadcast en el puerto 47801, con
  versión del protocolo, versión del juego, nombre del mundo, anfitrión,
  jugadores, máximo, modo y puerto TCP. La pantalla Multijugador escucha ese
  puerto y quita las partidas que llevan 4 segundos sin anunciarse.
- **Saludo**: el cliente envía `Hello { protocol, game_version, name }`. El
  anfitrión responde `Welcome` o `Reject(motivo)`. `Welcome` lleva: semilla,
  modo, hora, clima, id del jugador, punto de aparición, y el estado guardado de
  ese jugador si ya había jugado en ese mundo (posición, inventario, vida,
  hambre, experiencia).
- **Latido**: cada lado envía `Ping` cada segundo. Pasados 10 segundos sin
  recibir nada, se da la conexión por perdida.
- Los hilos de red son de `std::thread` y hablan con Bevy por canales
  `std::sync::mpsc`: un hilo que acepta conexiones, uno que lee y otro que
  escribe por conexión. Bevy vacía los canales en cada tick de 20 Hz, así nunca
  se bloquea un frame por la red.

#### Mensajes (resumen)

Del cliente al anfitrión:

| Mensaje | Para qué |
|---|---|
| `Hello` | Saludo |
| `Move { pos, yaw, pitch, held, mode_anim }` | Movimiento, 20 veces por segundo |
| `WantColumn(c)` | Pedir una columna |
| `Break(pos)` | Romper un bloque |
| `Place(pos, block)` | Poner un bloque |
| `Attack(mob, held)` | Golpear a una criatura |
| `Feed(mob, item)` | Dar de comer a una criatura |
| `Pickup(item_id)` | Recoger un objeto del suelo |
| `DropItems(stacks, pos, vel)` | Tirar objetos o soltarlos al morir |
| `OpenContainer(pos)` | Abrir un baúl u horno |
| `CloseContainer(pos, contenido)` | Cerrarlo y devolver su contenido |
| `PlayerState(save)` | Estado del jugador, cada 5 s y al salir |
| `Bye` | Salir |

Del anfitrión al cliente:

| Mensaje | Para qué |
|---|---|
| `Welcome` / `Reject` | Respuesta al saludo |
| `Column(c, Option<bytes>)` | `None` significa «genérala tú» |
| `Blocks(Vec<(pos, block)>)` | Cambios de bloques de todos, incluido el fuego |
| `Players(Vec<PlayerSnap>)` | Los demás jugadores, 20 veces por segundo |
| `Mobs(Vec<MobSnap>)` | Criaturas cercanas a ese jugador, 10 veces por segundo |
| `Items(Vec<ItemSnap>)` | Objetos en el suelo cercanos, 4 veces por segundo |
| `Picked(item_id, stack)` | Recogida aceptada |
| `Container(pos, contenido)` | Contenido de lo que se abrió |
| `ContainerBusy` | Otro jugador lo tiene abierto |
| `Hurt { damage, from }` | Daño que recibe ese jugador (criatura o rayo) |
| `Fed(mob, ok)` | Resultado de dar de comer |
| `Sky { time, weather, strike }` | Hora y clima, una vez por segundo; el rayo al instante |
| `Sound(PlaySound)` | Sonidos del mundo |
| `Notice(texto)` | Avisos de entrada y salida |
| `Ping` | Latido |

#### Qué hace el anfitrión
- Es una partida normal: guarda el mundo como siempre y su propio jugador sigue
  igual que en un jugador.
- Mantiene cargadas las columnas en un radio de 4 chunks alrededor de cada
  cliente, sin mallarlas, para que criaturas, fuego y objetos funcionen cerca de
  ellos.
- **Columnas**: responde a `WantColumn`. Si la columna está en memoria y tiene
  cambios, la codifica. Si no, mira en disco (`load_raw`). Si tampoco está, la
  respuesta es «sin cambios».
- **Ediciones**: valida `Break` y `Place` (distancia de hasta 6 bloques, la
  columna cargada, y en `Place` que el sitio esté libre) con las mismas reglas
  que su propio jugador, aplica, y reenvía `Blocks` a todos. Lo que suelta el
  bloque cae como objeto en el suelo del anfitrión. Romper un baúl u horno suelta
  su contenido, igual que en un jugador.
- **Criaturas**: `Mobs::tick` recibe ya la lista de todos los jugadores
  (`PlayerView` con su id). Los `MobEvent::AttackPlayer` para un cliente se le
  envían como `Hurt`. Los rayos cerca de un cliente también.
- **Objetos en el suelo**: el anfitrión es el dueño. `Pickup` se acepta si el
  objeto existe y está a menos de 2 bloques del jugador; si no, se ignora. Si al
  cliente no le cabe, lo devuelve con `DropItems`.
- **Baúles y hornos**: quien abre uno lo toma prestado. El anfitrión le envía el
  contenido y lo marca en uso. Nadie más lo puede abrir hasta que se cierre
  (`ContainerBusy`: «El baúl está en uso»). Un horno prestado se simula en el
  cliente mientras está abierto, con el mismo código, y vuelve al cerrarlo. Si
  el cliente se desconecta con algo prestado, el anfitrión conserva el último
  contenido que tenía.
- **Jugadores remotos guardados** en `players/<nombre>.ron` dentro del mundo,
  con el mismo formato que el jugador local más el inventario. Se guardan al
  recibir `PlayerState` y al guardar el mundo.
- Límite: 10 jugadores contando al anfitrión.

#### Qué hace el cliente
- Crea un `World` sin carpeta propia y no guarda nada del mundo. Genera las
  columnas con la semilla, pero solo después de recibir la respuesta a
  `WantColumn`.
- Los `Blocks` que llegan para una columna pedida y aún no recibida se guardan
  y se aplican al insertarla, para no perder ninguna edición.
- Simula su jugador como siempre: física, caídas, hambre, ahogo, crafteo y
  minado. Al terminar de picar un bloque envía `Break`. Lo pone en su copia al
  instante y lo corrige si el anfitrión responde con otro valor en `Blocks`.
- Las criaturas, los objetos en el suelo y los otros jugadores se dibujan a
  partir de las instantáneas, interpolando entre las dos últimas con 100 ms de
  retraso.
- Al morir, envía su inventario con `DropItems` y el anfitrión pone el orbe de
  experiencia, como en un jugador.

#### Otros jugadores en pantalla
- Figura de bloques pintada por código, como las criaturas: cabeza, cuerpo,
  brazos y piernas. El color de la camisa sale del nombre (8 colores). Mueven
  brazos y piernas al andar.
- Nombre encima de la cabeza, siempre mirando a la cámara.
- Llevan en la mano un cubo pequeño con el color del icono del objeto que
  sostienen.

### 6. Depuración y pruebas

- F3 añade «Red: anfitrión (3/10)», «Red: cliente de 192.168.1.5, ping 3 ms» o
  «Red: un jugador».
- `--smoke-lan <segundos>`: el anfitrión abre la LAN y se conecta un cliente
  falso dentro del mismo proceso, con el crate de red, que entra, anda y rompe
  un bloque. La captura muestra su figura con el nombre. Se añade a la CI.
- `--shot-screen criaturas`: las criaturas en fila sobre una plataforma, para
  revisarlas a ojo (ya se usó para revisar la etapa 3).

## Lo que queda al constructor

- La distribución exacta de la pantalla Multijugador y de la ventanita de
  marcadores, siguiendo el estilo de los menús actuales.
- Los dibujos de los 8 iconos de marcador y de la figura del jugador.
- El reparto entre módulos dentro de cada crate.
- Cuántas criaturas y objetos entran en cada instantánea, con un máximo de
  128 y 256 por mensaje.

## Decisiones tomadas por el diseñador (revisables)

- TCP propio en vez de `renet` o `lightyear` (ver Enfoques).
- El cliente manda sobre su propio jugador.
- Marcadores privados de cada jugador.
- Sin chat.
- Puertos 47800 (TCP) y 47801 (UDP).
- Minimapa de 160 píxeles a un bloque por píxel; zoom del mapa grande entre 0,5
  y 4.

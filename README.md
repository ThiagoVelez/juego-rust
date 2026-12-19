# SurvivalForest

Juego de supervivencia y construcción en un mundo de bloques, enorme y procedural, escrito al 100 % en Rust con [Bevy](https://bevy.org). Es el primer juego del apartado **Games** de CoffeeWorks.

> Estado: **etapa 5 de 5** (plataforma), versión 0.6.0. Launcher, TexturePacks, efectos gráficos y mods de datos. Pendiente: mods con código (WASM), bloques y criaturas desde mods. El diseño completo está en [`docs/superpowers/specs`](docs/superpowers/specs/2026-11-12-juego-de-bloques-design.md).

## Qué hay en la etapa 5 (plataforma)

- **Paquetes de texturas**: carpetas dentro de `texturepacks/` (junto a las partidas; la ruta aparece en Ajustes). Cada una puede traer `blocks/<textura>.png`, `items/<clave>.png` y un `pack.ron` con `(name: "...", description: "...")`. PNG de 32×32 o 16×16. Lo que falte usa la textura original. Se elige en Ajustes › Texturas y se aplica al momento. El `LEEME.txt` de la carpeta lista los nombres.
- **Efectos gráficos** en Ajustes: Apagados, Suaves (hojas y plantas que se mecen, agua que ondula) o Completos (además, brillo del sol en el agua y colores algo más vivos).
- **Brújula** arriba en el centro: puntos cardinales (N, NE, E, SE, S, SO, O, NO), marcas cada 15° y el rumbo en grados. Se apaga en Ajustes › Brújula.
- **Mods de datos** en `mods/` (junto a las partidas): objetos nuevos (herramientas, comida, materiales), recetas de mesa y horno, pestañas e iconos. No ejecutan código. Ejemplo completo en [`docs/mods/ejemplo`](docs/mods/ejemplo). Se activan y desactivan en el menú principal › Mods (al reiniciar). Un mundo guarda sus mods y no se abre si falta alguno; en LAN todos deben tener los mismos.
- **Lista creativa por pestañas**: Construcción, Naturaleza, Útiles, Herramientas, Comida y Materiales, con páginas si no caben. La lista de recetas sale en el mismo orden.
- Fondo del menú con un recorrido por los biomas y sus criaturas, y luz del sol para las criaturas (0.4.1).

## Qué hay en la etapa 4 (herramientas y LAN)

- **Panel «qué estoy mirando»** arriba al centro: nombre del bloque o criatura, herramienta que hace falta, lo que falta para romperlo y la vida de las criaturas. Se apaga en Ajustes.
- **Lista de objetos y recetas** a la derecha del inventario, la mesa, el horno, el baúl y la piedra de amolar: buscador (sin tildes ni mayúsculas), receta de cada objeto, pestaña «Usos» y botón «Atrás».
- **Minimapa** de 160×160 arriba a la derecha y **mapa grande** con la tecla M (rueda para el zoom, arrastrar para moverse). Lo explorado se recuerda.
- **Marcadores** con nombre, 8 colores y 8 iconos: clic derecho en el mapa para crearlos o editarlos, N para dejar uno a tus pies; al morir se marca el lugar.
- **Multijugador por LAN** hasta 10 jugadores: «Abrir a LAN» en la pausa y «Multijugador» en el menú principal (lista de partidas de la red o conexión por IP). Los demás se ven como figuras de bloques con su nombre y su color, y como puntos en los mapas. Avisos al entrar y salir, y línea «Red» en F3.
- **Nombre de jugador** en Ajustes (hasta 16 caracteres).
- Los mundos de la etapa 3 se abren sin perder nada.

## Qué hay en la etapa 3 (vida y clima)

- **12 criaturas** hechas de bloques y pintadas por código: vaca de páramo, gallina, cabra, guacamaya y tortuga (pacíficas); oso de anteojos, jaguar y abejas (neutrales: atacan si se les molesta); y de noche el fantasma, el wendigo, el espanto del cafetal y la araña gigante (hostiles). Cada una aparece en sus biomas, de día o de noche, según la luz.
- **Comportamiento**: pasean, huyen al ser golpeadas, buscan camino alrededor de obstáculos, vuelan, nadan o trepan paredes según la especie. Las pacíficas se crían dándoles su comida y las crías crecen con el tiempo.
- **Combate**: clic izquierdo golpea a la criatura que miras; el machete y las herramientas hacen más daño y empujan. Al morir sueltan carne, cuero, plumas, miel o trofeos (la carne se asa en el horno). En creativo no aparecen criaturas hostiles.
- **Clima**: días despejados, lluvia y tormentas con rayos que pueden prender fuego. El **fuego** se extiende por la madera y las hojas y la lluvia lo apaga. Niebla en las montañas altas.
- **Veredas**: pequeños caseríos en la montaña cafetera, la sabana y el valle de guaduales, con casas, caminos y un baúl con botín. Colmenas en algunos árboles de selva y montaña.
- **Sonidos** sintetizados por código (voces de las criaturas, golpes, lluvia, truenos, fuego) y volumen en Ajustes.
- Los mundos de la etapa 2 se abren sin perder nada; las zonas nuevas que se exploren pueden traer veredas.

## Qué hay en la etapa 2 (supervivencia)

- **Vida y hambre**: 10 corazones y 10 jamones. La vida se regenera con el hambre alta; con el hambre a cero baja hasta medio corazón. Daño por caída (más de 3 bloques) y por ahogarse (10 burbujas de aire). Se puede **nadar** (Espacio sube).
- **Morir**: todo el inventario cae donde moriste y dura 10 minutos; la mitad de la experiencia queda en un orbe. Se reaparece en el punto de aparición.
- **Inventario** de 36 casillas (barra de 9 + mochila) con crafteo de 2×2; **mesa de trabajo** de 3×3, **horno de barro** con combustible y **baúl** de 27 casillas.
- **Herramientas**: pico, hacha, pala y machete en madera, piedra, cobre y hierro. Cada bloque tarda según su dureza y la herramienta; las menas piden un pico mínimo (carbón y cobre: madera; hierro y cuarzo: piedra; oro: cobre) y la piedra necesita al menos un pico de madera. Las herramientas se gastan y se rompen.
- **Experiencia**: picando menas, fundiendo y haciendo cada receta por primera vez; la barra muestra el nivel en un grano de café. La **piedra de amolar** gasta niveles para dejar una herramienta como nueva.
- **Comida**: plátano (plataneras de las zonas cálidas), guayaba (guayabos de sabana y guadual), mora (arbustos de páramo y bosque de niebla) y plátano asado en el horno.
- **Recetas propias** (`crates/survivalforest-core/data/recipes.ron`): una prueba comprueba que ninguna repite la forma de la receta de otro juego. Todos los valores (vida, hambre, dureza, experiencia, tiempos) están en archivos de datos RON.
- Los mundos de la etapa 1 se abren sin perder nada (empiezan con el inventario vacío).

## Qué hay en la etapa 1 (mundo)

- **Mundo procedural prácticamente infinito** (±30 millones de bloques, altura de −64 a 320), determinista por semilla, con 11 biomas: montaña cafetera, páramo, selva húmeda, valle de guaduales, sabana, desierto rojo, nevado, costa, océano, manglar y bosque de niebla.
- Cuevas, menas (carbón, cobre, hierro, oro y cuarzo), árboles, guaduales, cafetales en hileras y frailejones.
- Texturas propias de 32×32 (los TexturePacks pueden ser de 32×32 o de 16×16, que se amplía sin suavizar).
- Luz de cielo y de antorchas, oclusión ambiental y niebla.
- **Modos supervivencia y creativo** (en creativo, doble espacio para volar).
- Romper y poner bloques.
- **Ciclo de día y noche** (20 minutos) con sol, luna, estrellas y nubes.
- Menús en español: crear mundo (nombre, semilla y modo), lista de mundos, ajustes y pausa. Autoguardado cada minuto y al salir.

## Controles

| Tecla | Acción |
|---|---|
| W A S D | Moverse |
| Ratón | Mirar |
| Espacio | Saltar (doble espacio en creativo: volar) |
| Shift | Bajar volando |
| Ctrl | Correr |
| Clic izquierdo (mantener) | Romper |
| Clic derecho | Poner bloque, abrir mesa / horno / baúl / piedra de amolar, comer (mantener) |
| Shift + clic derecho | Poner un bloque encima de una mesa, horno o baúl |
| 1–9, rueda | Elegir casilla de la barra |
| E | Inventario (en creativo: todos los objetos) |
| Q / Ctrl+Q | Tirar uno / tirar la pila |
| En las pantallas | Clic: tomar o dejar · clic derecho: la mitad o uno · Shift+clic: mover entre partes |
| Esc | Cerrar la pantalla abierta o pausa |
| Clic izquierdo sobre una criatura | Golpear |
| Clic derecho sobre una criatura | Darle comida (cría) |
| M | Mapa grande (clic derecho: crear o editar un marcador) |
| N | Marcador rápido a tus pies |
| F3 | Información (posición, bioma, FPS, hora, criaturas, clima) |
| F3 + F7 | Cambiar el clima (despejado, lluvia, tormenta; solo el anfitrión) |
| F3 + T | Tiempo ×100 (solo el anfitrión) |

## Compilar y jugar

Requisitos: Rust 1.97 (lo fija `rust-toolchain.toml`). En Linux, además:

```bash
sudo apt-get install -y libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev
```

```bash
cargo run --release -p survivalforest-client
```

Las partidas se guardan en `%APPDATA%\SurvivalForest\saves` (Windows) o `~/.local/share/SurvivalForest/saves` (Linux).

Para jugar en LAN, el anfitrión usa el puerto TCP 47800 (o el siguiente libre hasta el 47809) y anuncia la partida por UDP en el 47801. La primera vez, Windows puede pedir permiso en el cortafuegos: hay que permitirlo en redes privadas.

Pruebas:

```bash
cargo test --workspace
```

Prueba de arranque (crea un mundo temporal, entra, guarda `smoke.png` y sale):

```bash
cargo run -p survivalforest-client -- --smoke 30
```

Con `--shot-screen <hud|inventario|mesa|horno|baul|amoladora|muerte|creativo>` abre esa pantalla con objetos de ejemplo antes de la captura.

## Estructura

| Crate | Qué hace |
|---|---|
| `survivalforest-core` | Coordenadas, bloques, objetos, recetas y valores (datos en `data/*.ron`) |
| `survivalforest-world` | Chunks, generación procedural, luz, mallado y guardado |
| `survivalforest-sim` | Física, nado, rayos, edición, hora del día e inventario, crafteo, horno, vida, hambre, experiencia, objetos y guardado de la supervivencia (sin gráficos) |
| `survivalforest-net` | Multijugador por LAN: protocolo, tramas, anuncio por UDP y conexiones (sin gráficos) |
| `survivalforest-client` | El juego con Bevy: render, jugador, menús, HUD y pantallas |

## Licencias

El código es MIT. Todo el arte (texturas de 32×32 pintadas por código, cielo y nubes) es propio; la fuente Nunito usa la licencia SIL OFL 1.1 (`assets/fonts/OFL-Nunito.txt`). Las licencias de las dependencias están en [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

SurvivalForest es un juego original: no usa nombres, texturas, sonidos ni código de otros juegos.

# SurvivalForest · Etapa 3 (Vida y clima): diseño

Fecha: 2026-12-18 · Estado: aprobado por el dueño (resumen aprobado en la conversación del 2026-12-18)

Diseño general del juego: `docs/superpowers/specs/2026-11-12-juego-de-bloques-design.md` (sección 9, «Etapas»).

## Para qué

La etapa 2 dejó un juego de supervivencia en un mundo vacío. La etapa 3 lo llena de **vida y tiempo**: animales de la región que se crían y dan comida, criaturas de leyenda que salen de noche, clima que cambia el paisaje y veredas con casas encaladas para encontrar.

Al terminar, la versión jugable (0.3.0) permite:

- ver vacas de páramo, gallinas, cabras, guacamayas y tortugas en sus biomas, cazarlas, asar su carne y criarlas;
- molestar a un oso de anteojos, a un jaguar o a unas abejas y sufrir las consecuencias;
- sobrevivir a la noche frente a fantasmas, wendigos y espantos del cafetal, y a las arañas gigantes de las cuevas;
- ver llover, nevar en el páramo, tronar con rayos que prenden fuego y bajar la niebla de montaña;
- encontrar una vereda con casas encaladas y su baúl.

## Decisiones del dueño

1. **Criaturas** (diseño general, sección 7). Diseños, nombres en el juego, sonidos y comportamientos propios:
   - **Pacíficas:** vaca de páramo, gallina, cabra, guacamaya, tortuga.
   - **Neutrales:** oso de anteojos, jaguar, abejas.
   - **Hostiles:** fantasmas (de noche), wendigo (bosques y nevados, de noche), espantos del cafetal, arañas gigantes (cuevas).
2. Animaciones de andar, atacar, comer, recibir daño y morir; IA, aparición, botín y reproducción.
3. **Clima:** lluvia, tormentas con rayos, nieve y niebla de montaña. El clima cambia la luz, el sonido y la aparición de criaturas. Los rayos pueden prender fuego.
4. **Estructuras:** veredas con casas encaladas.
5. Aprobado en la conversación: las criaturas se hacen **con cuerpos de bloques pintados por código**, como el resto del arte; los **sonidos se sintetizan por código**; las hostiles **no aparecen en creativo**; el machete ya hace daño; las criaturas sueltan carne, plumas o cuero, y la carne se asa en el horno; veredas de 3 a 6 casas con un baúl.
6. Arquitectura que sigue la de la etapa 2: datos en RON, reglas en `survivalforest-sim` sin Bevy, el cliente solo dibuja y manda acciones.

## Objetivos

1. **Criaturas** con vida, cuerpo de colisión, física contra los bloques (gravedad, saltar un bloque, nadar o volar según la especie) y estado guardable.
2. **IA por comportamientos** combinables en datos: deambular, mirar alrededor, huir al recibir daño, seguir a quien lleva su comida favorita, reproducirse, perseguir y atacar cuerpo a cuerpo, enfadarse al recibir daño (neutrales), volar, nadar y trepar paredes.
3. **Búsqueda de caminos** A* sobre bloques, con radio y número de nodos limitados, para perseguir y seguir comida.
4. **Aparición** según bioma, luz, hora, clima y modo de juego, con topes por categoría; desaparición de hostiles lejanos y de los fantasmas al amanecer.
5. **Combate:** el clic izquierdo sobre una criatura la golpea (tiene prioridad sobre el bloque de detrás si está más cerca). Daño según lo que se lleva en la mano, empuje, enfriamiento entre golpes y desgaste de la herramienta. Las criaturas también golpean al jugador.
6. **Botín y experiencia** al morir. Carne cruda que se asa en el horno.
7. **Reproducción:** dos adultos de la misma especie alimentados con su comida tienen una cría que crece con el tiempo.
8. **Animaciones procedurales** sobre el cuerpo de bloques: patas y alas según la velocidad, cabeza que mira, embestida al atacar, cabeza abajo al comer, destello rojo y empuje al recibir daño, caída y desvanecimiento al morir.
9. **Sonidos sintetizados por código:** llamada de cada especie, daño, muerte, pasos del jugador no (fuera de alcance), lluvia, viento de nieve, trueno, fuego y daño del jugador. Control de volumen en Ajustes.
10. **Clima:** estado del mundo (despejado, lluvia, tormenta) con duraciones aleatorias deterministas por semilla y guardado. La precipitación depende del bioma: nieve en páramo alto y nevado, nada en desierto rojo y sabana, lluvia en el resto. Cielo más oscuro, niebla más cercana y luz del sol más baja con lluvia y tormenta.
11. **Rayos** durante las tormentas: destello, trueno con retardo según la distancia, daño si cae cerca del jugador y fuego en el bloque inflamable donde cae.
12. **Fuego:** bloque nuevo que da luz, quema al jugador y a las criaturas que lo pisan, se propaga a bloques inflamables vecinos, se apaga solo y se apaga con la lluvia.
13. **Niebla de montaña:** en bosque de niebla y páramo, y en cualquier bioma por encima de cierta altura al amanecer, la niebla se acerca.
14. **Veredas:** conjuntos de 3 a 6 casas encaladas con techo de teja, piso de tablones, ventanas de vidrio, antorcha dentro y caminos de grava entre ellas, en montaña cafetera, valle de guaduales, sabana y bosque de niebla. Una casa tiene un baúl con botín. Deterministas por semilla.
15. **Guardado:** criaturas pacíficas y neutrales se guardan con el mundo; el clima, en los metadatos del mundo. Los mundos de la etapa 2 se abren sin perder nada.

## No objetivos (otras etapas o más adelante)

- Montar, domesticar o ponerles nombre a las criaturas. Aldeanos o comercio.
- Armaduras, escudos, arcos o ataques a distancia del jugador. Camas para saltarse la noche.
- Capas de nieve que se acumulan o agua que se congela.
- Criaturas que rompen o ponen bloques (las hostiles no destruyen construcciones).
- Minimapa, panel de qué se mira, lista de recetas y multijugador: etapa 4.
- Mods que añaden criaturas: etapa 5 (los datos en RON lo dejan preparado).
- Modelos glTF hechos en Blockbench: se cambian por cuerpos de bloques definidos en datos.

## Anti-objetivos

- **Que se parezca a Minecraft:** ni creeper, ni zombi, ni enderman, ni su araña; mismos nombres, siluetas, colores o sonidos. La araña gigante, por ejemplo, tiene otra proporción, otros colores y otra forma de moverse. Las mecánicas del género (criaturas que aparecen de noche, crías con comida) sí se permiten con valores propios.
- **Que las reglas de las criaturas vivan en el cliente**, porque la etapa 4 las ejecuta en el servidor.
- **Que el juego vaya a menos de 60 FPS** con gráfica integrada a 12 chunks por culpa de las criaturas o la lluvia.
- **Que un mundo de la etapa 2 deje de abrir** o pierda algo.
- **Que las veredas dependan del orden en que se generan los chunks.**

## Restricciones

- Todo en Rust con Bevy 0.20 en `ThiagoVelez/juego-rust`. Sin dependencias nuevas con licencias no permisivas.
- Arte y sonido propios generados por código: nada de archivos de audio ni modelos descargados.
- Valores ajustables en RON dentro de `survivalforest-core` (`include_str!`).
- CI en verde: `cargo fmt`, `clippy -D warnings`, `cargo test --workspace` y la prueba de humo con xvfb.

## Enfoques considerados

- **A. Criaturas como datos en `survivalforest-sim`, con un espejo visual en el cliente** (elegido). La lista de criaturas es una estructura propia (`Mobs`) que avanza con `tick`, como los objetos del suelo. El cliente crea y mueve entidades de Bevy que solo dibujan, igual que `drops_view.rs`. Se prueba sin ventana y la etapa 4 lo ejecuta en el servidor sin cambios.
- **B. Criaturas como entidades y sistemas de Bevy en el cliente.** Es lo más rápido de empezar, pero las reglas quedarían en el cliente: va contra la arquitectura y habría que rehacerlo para la LAN. Descartado.
- **C. Usar `bevy_ecs` dentro de `survivalforest-sim`.** Da el ECS en la simulación, pero ata la simulación a una versión de Bevy que rompe la API a menudo y complica las pruebas. Descartado.

## Diseño

### Datos (`survivalforest-core`)

- **`data/mobs.ron`**, una entrada por especie:
  - clave, nombre en español, categoría (pacífica, neutral u hostil);
  - vida, velocidad al andar y al huir o perseguir, tamaño de la caja de colisión, altura de los ojos;
  - movimiento: andar, volar, nadar o trepar;
  - comportamientos y sus parámetros: radio de visión, daño y alcance del ataque, enfriamiento, comida que tienta y cría, tiempo de crecimiento;
  - aparición: biomas, luz máxima o mínima, horas (día, noche o siempre), clima, tamaño del grupo, peso relativo, solo en superficie o solo bajo tierra;
  - botín: objeto, cantidad mínima y máxima, probabilidad; experiencia;
  - cuerpo: lista de cajas (tronco, cabeza, patas, alas, cola…) con tamaño, posición, color base y articulación, y rasgos pintados (manchas, ojos, anteojos del oso);
  - sonido: tipo de llamada y tono.
- **Objetos nuevos** en `items.ron`: cuero, pluma, miel (comida), carne de vaca cruda y asada, pollo crudo y asado, carne de cabra cruda y asada, seda de araña, y un material propio por hostil (nombres y usos los decide quien construye; al menos sirven de combustible, de ingrediente de una receta o de comida).
- **Recetas de horno nuevas:** las tres carnes crudas pasan a asadas.
- **Daño de ataque** en los datos de herramienta: mano 1, herramientas 2–4 según nivel, machete 4–7 según nivel (valores iniciales, ajustables).
- **Bloques nuevos** al final del registro: **fuego** (no sólido, luz 12, inflamable no), **colmena** (en árboles de selva y montaña cafetera; al romperla suelta miel y enfada a las abejas). Cada bloque tiene una nueva propiedad **inflamable** en `block_rules.ron` (tronco, hojas, tablones, guadua, cafeto, frailejón, plataneras, baúl, mesa…).
- **`tuning.ron`**: topes de criaturas, radios de aparición y desaparición, ritmos del fuego, duraciones del clima, probabilidad de rayos, daño de rayo y de fuego, enfriamiento de golpe, empuje.

### Criaturas (`survivalforest-sim::mobs`)

- `Mob { id, kind, pos, vel, yaw, health, age, state, target, anger, love, cooldowns, path }` y `Mobs` con la lista, un contador de ids y un generador aleatorio con semilla propia (las pruebas son deterministas).
- `Mobs::tick(world, players, time, weather, dt) -> Vec<MobEvent>`: avanza IA, física, ataques, crías, aparición y desaparición. Los eventos (`Hurt`, `Died { drops, xp }`, `Attack { player, damage }`, `Sound`) los aplica quien llama: el cliente ahora, el servidor en la etapa 4.
- **Física:** la misma colisión por cajas de `physics.rs`, con caja por especie. Las que andan saltan un bloque. Las voladoras ignoran la gravedad y esquivan bloques. Las nadadoras flotan y se mueven en el agua. La araña sube por las paredes.
- **IA:** máquina de estados simple por criatura (quieta, deambula, huye, sigue comida, busca pareja, persigue, ataca, muere), con los comportamientos activados en datos. La búsqueda de caminos A* tiene un tope de nodos y se repite como mucho cada segundo; si no encuentra camino, la criatura va en línea recta.
- **Neutrales:** el oso y el jaguar atacan solo si se les golpea o, en el caso del jaguar, si el jugador se acerca mucho de noche. Las abejas atacan en grupo si se golpea a una o se rompe su colmena.
- **Hostiles:** fantasmas flotan y atraviesan el aire de noche, y se desvanecen al amanecer. El wendigo es alto y lento hasta que ve al jugador. El espanto del cafetal se queda quieto entre los cafetos y se lanza cuando el jugador está cerca. La araña gigante vive en cuevas oscuras y trepa.
- **Aparición:** alrededor de cada jugador, entre 24 y 64 bloques, en bloques con suelo, con la luz y la hora adecuadas, respetando los topes por categoría y jugador. Las pacíficas aparecen sobre todo al generar un chunk nuevo y luego poco a poco. En creativo no aparecen hostiles y las que hay no atacan.
- **Combate y daño:** el jugador golpea con un rayo contra las cajas de las criaturas; las criaturas reciben empuje y un breve tiempo invulnerable. El fuego, la caída, el agua (para las que no nadan) y los rayos también hacen daño a las criaturas.
- **Guardado:** las pacíficas y neutrales se guardan por región junto a los objetos del suelo y los baúles (formato con versión; un archivo de la etapa 2 sin criaturas sigue cargando). Las hostiles no se guardan.

### Clima (`survivalforest-sim::weather`)

- `Weather { state, remaining, rain_level, thunder_level, seed }`: despejado, lluvia o tormenta, con duraciones aleatorias deterministas y una transición suave de los niveles.
- `precipitation(biome, y) -> None | Rain | Snow`.
- `lightning(...)`: durante las tormentas, cada cierto tiempo elige un punto de superficie cargado cerca de un jugador; devuelve el evento para que el cliente dibuje el destello y el sonido, y aplica el fuego y el daño.
- Influye en la aparición: con tormenta, las hostiles pueden aparecer también de día.
- Se guarda en los metadatos del mundo con un campo opcional (los mundos viejos empiezan despejados).

### Fuego (`survivalforest-sim::fire`)

- Bloque de fuego con edad. Cada tick aleatorio puede propagarse a un bloque inflamable vecino, quemar el bloque de debajo y apagarse. Bajo la lluvia se apaga pronto. Hace daño por segundo a quien está dentro.

### Veredas (`survivalforest-world::worldgen::villages`)

- El mundo se divide en celdas grandes (unos 384 bloques). Cada celda, con su semilla, decide si tiene vereda (si el bioma del centro es uno de los cuatro permitidos y el terreno es bastante plano) y el plan: posiciones de 3 a 6 casas y los caminos entre ellas.
- Cada casa cabe dentro de un solo chunk, así cada chunk se dibuja a sí mismo leyendo el plan, sin depender de sus vecinos. Los caminos se dibujan tramo a tramo dentro de cada chunk.
- Casa: paredes encaladas, techo de teja, piso de tablones, hueco de puerta, ventanas de vidrio y una antorcha. Altura sobre la superficie local con cimientos de piedra partida si hace falta.
- El baúl se genera vacío y se llena la primera vez que se abre, con un botín determinista por posición (comida, lingotes, alguna herramienta).

### Cliente

- **`mobs_view.rs`:** crea, mueve y anima las entidades visuales a partir de `Mobs`, con mallas de cajas construidas desde los datos del cuerpo y materiales pintados. Las criaturas lejanas no se animan.
- **Golpear:** `interact.rs` compara la criatura más cercana en la línea de mira con el bloque, y manda la acción de atacar.
- **`weather_view.rs`:** partículas de lluvia o nieve alrededor de la cámara (pocas mallas instanciadas), oscurecimiento del cielo y la niebla, destello de rayo y niebla de montaña.
- **`audio.rs`:** sintetiza al arrancar los sonidos (ondas y ruido con envolventes) a buffers WAV en memoria y los reproduce con el audio de Bevy, con volumen según la distancia. Volumen general en Ajustes.
- **HUD:** el destello rojo de daño también sale con los golpes de criaturas. Pantalla de depuración (F3) con número de criaturas y estado del clima.
- **Guion de prueba** `--script etapa3` y captura para revisar: aparecer junto a criaturas, golpear una, llover, caer un rayo y llegar a una vereda.

## Pruebas

- IA y física de criaturas en un mundo de prueba: deambulan sin atravesar paredes, huyen al recibir daño, siguen la comida, se reproducen, la araña trepa, la guacamaya vuela, la tortuga nada.
- Aparición: respeta bioma, luz, hora, clima, topes y el modo creativo.
- Combate: daño según la herramienta, empuje, botín y experiencia; desgaste del machete.
- Clima determinista con la misma semilla; precipitación por bioma; rayo que prende fuego.
- Fuego: se propaga solo a inflamables, se apaga y se apaga con la lluvia.
- Veredas deterministas e independientes del orden de generación de los chunks; las casas caben en un chunk.
- Guardado: criaturas y clima se guardan y cargan; un mundo de la etapa 2 abre igual.
- Prueba de humo del cliente con criaturas y lluvia activas.

## Queda a criterio de quien construye

- Las proporciones, colores y rasgos de cada criatura, y los valores de vida, daño y velocidad, siempre en datos.
- Los nombres y usos de los materiales que sueltan las hostiles.
- La síntesis exacta de cada sonido.
- El tamaño de las celdas de vereda, la probabilidad y las variantes de casa.
- Cómo se reparte el trabajo de IA por tick para no pasar del presupuesto de rendimiento.

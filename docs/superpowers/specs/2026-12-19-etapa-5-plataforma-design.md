# Etapa 5: Plataforma — diseño

## Intención

Cerrar el plan original del juego: que el jugador pueda cambiar el aspecto
(TexturePacks y efectos gráficos), que la comunidad pueda añadir contenido
(Mods) y pulir lo que ya hay. El dueño pidió además ordenar la lista de objetos
del modo creativo por categorías, como las pestañas de los juegos de bloques
conocidos (naturaleza, herramientas, etc.).

La publicación de versiones con manifiesto y la integración con el Launcher ya
quedaron hechas en las etapas anteriores (v0.3.0 a v0.4.1).

## Orden (de lo menos a lo más complicado)

1. **TexturePacks** (v0.5.0)
2. **Lista creativa por categorías** (v0.5.0)
3. **Efectos gráficos («shaders»)** (v0.5.0)
4. **Mods** (v0.6.0, PR aparte)

## 1. TexturePacks

- Carpeta: `<datos del juego>/texturepacks/<carpeta>/` (junto a las partidas y
  `settings.ron`). Se crea sola con un `LEEME.txt` que explica el formato y
  lista los nombres de las texturas.
- Dentro: `pack.ron` opcional `(name: "...", description: "...")`; si falta,
  el nombre es el de la carpeta.
- Bloques: `blocks/<textura>.png` (los nombres de `TILE_NAMES`). Objetos:
  `items/<clave>.png`. 32×32, o 16×16 que se amplía. Lo que falte o no encaje
  usa la textura original.
- Se sigue leyendo `assets/textures/` como antes.
- Ajustes: fila «Texturas: <nombre>» con flechas que recorren Original y los
  paquetes encontrados. Se aplica al momento (bloques e iconos), sin reiniciar.
- `Settings.texture_pack: Option<String>`; si la carpeta ya no existe, Original.

## 2. Lista creativa por categorías

- `ItemCategory` en el núcleo: Construcción, Naturaleza, Útiles, Herramientas,
  Comida, Materiales.
- Reglas por defecto: herramienta → Herramientas; comida → Comida; bloque →
  Construcción; resto → Materiales. Excepciones en `data/categories.ron`
  (troncos, hojas, tierra, plantas, menas → Naturaleza; mesa, horno, baúl,
  antorcha… → Útiles). Así un mod futuro puede poner sus objetos donde quiera.
- La lista creativa muestra pestañas arriba (icono de un objeto representativo
  más el nombre) y solo los objetos de la pestaña elegida, con páginas si no
  caben.

## 3. Efectos gráficos

Se hacen dentro del shader de bloques que ya existe (no se añade otra
tecnología). Ajuste «Efectos gráficos»: Apagados / Suaves / Completos.

- Suaves: hojas y plantas se mecen con el viento; el agua ondula.
- Completos: además, brillo del sol en el agua y colores algo más vivos.
- Apagados: como hasta ahora (para equipos lentos).

Los paquetes de shaders escritos por jugadores quedan fuera: un shader roto
dejaría el mundo invisible. Se puede estudiar con los mods.

## 4. Mods (v0.6.0)

Primera entrega: **mods de datos**, que no ejecutan código y por eso no pueden
dañar la computadora de nadie.

- Carpeta `<datos del juego>/mods/<carpeta>/`, con un `LEEME.txt` que se crea
  solo. Ejemplo completo en `docs/mods/ejemplo/`.
- `mod.ron`: `(id: "mimod", name: "Mi mod", version: "1.0", description: "")`.
  El id usa minúsculas, cifras y `_`.
- `items.ron`: objetos con el mismo formato que los del juego (herramientas,
  comida, materiales, combustible). Las claves llevan el prefijo del mod:
  `mimod:espada`. Así no chocan entre mods ni con el juego.
- `recipes.ron`: `(crafting: [...], smelting: [...])`, el mismo formato que el
  juego. Pueden usar objetos del juego y del propio mod.
- `categories.ron`: pestaña de la lista creativa de cada objeto del mod.
- `items/<nombre>.png`: icono de `mimod:<nombre>` (32×32 o 16×16). Sin icono,
  se usa uno genérico.
- Los objetos de los mods se añaden después de los del juego, así los números
  internos de los objetos del juego no cambian.
- Un mod con errores no se carga y la pantalla «Mods» del menú principal
  explica por qué. Desde ahí se activan y desactivan; el cambio se aplica al
  reiniciar el juego, porque los registros se arman al arrancar.
- **Mundos**: cada mundo guarda la lista de mods con la que se jugó. Si falta
  alguno, el mundo no se abre y se explica cuál falta (abrirlo sin él rompería
  los objetos de ese mod).
- **LAN**: el saludo lleva la lista de mods; si no coincide con la del
  anfitrión, se rechaza con un mensaje que la nombra.

Fuera de esta entrega: bloques nuevos (el registro de bloques y el array de
texturas son fijos), criaturas nuevas (su aspecto está en código) y mods con
código WASM. Estos últimos se diseñarán aparte: necesitan un intérprete
aislado y una lista de lo que se les deja hacer.

## Fuera de alcance

- Paquetes de sonido.
- Descargar paquetes desde el juego.

## Decisiones del constructor

- Nombres de las categorías y qué objetos van en cada una.
- Que el cambio de texturas sea en vivo y no al reiniciar.
- Tres niveles de efectos en vez de casillas sueltas, para que el menú siga
  siendo corto.

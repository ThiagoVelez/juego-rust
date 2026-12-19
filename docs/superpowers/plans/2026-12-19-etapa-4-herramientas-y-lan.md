# Etapa 4: herramientas y LAN — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Añadir a SurvivalForest el panel «qué estoy mirando», la lista de objetos con recetas, el minimapa con mapa grande y marcadores, y el multijugador por LAN de hasta 10 jugadores (versión 0.4.0).

**Architecture:** Las reglas sin gráficos van en `survivalforest-sim` (`look`, `recipe_book`, `markers`, `lan`). El protocolo, las tramas, el anuncio UDP y los hilos de red van en un crate nuevo, `survivalforest-net`, sin Bevy. El cliente solo dibuja y conecta: un recurso `NetRole` (Offline, Host, Remote) decide qué sistemas corren. El anfitrión manda sobre el mundo y cada cliente sobre su propio jugador.

**Tech Stack:** Rust 1.97 (edición 2024), Bevy 0.20, serde + postcard + lz4_flex (ya en el proyecto), `std::net` y `std::thread` para la red.

**Spec:** `docs/superpowers/specs/2026-12-19-etapa-4-herramientas-y-lan-design.md`

## Global Constraints

- Textos en español. Nada de emojis en textos ni iconos: los iconos son dibujos de líneas pintados por código.
- Datos en RON con `include_str!`. Las reglas puras van en `survivalforest-sim`, y la red en `survivalforest-net` (sin Bevy).
- Máximo 10 jugadores contando al anfitrión. TCP en el puerto 47800 (si está ocupado se prueba hasta el 47809) y anuncio UDP en el 47801.
- Tramas: longitud u32 little endian de como máximo 4 MiB, seguida del mensaje en postcard.
- Latido cada 1 s. Sin recibir nada durante 10 s, la conexión se da por perdida.
- Minimapa de 160×160 px, a un bloque por píxel. Zoom del mapa grande: 0,5, 1, 2 y 4.
- Marcadores: nombre de hasta 24 caracteres, 8 colores y 8 iconos. Nombre de jugador: hasta 16 caracteres.
- Los mundos de la etapa 3 se abren sin perder nada.
- La CI (fmt, clippy `-D warnings`, pruebas en Ubuntu y Windows, smoke con xvfb) sigue en verde. Versión 0.4.0.

## Review Focus

1. **Edición que llega antes que su columna:** un `Blocks` para una columna pedida y aún no recibida se aplica al insertarla. Prueba en Task 8 (`PendingEdits`).
2. **Cliente que se cae con un baúl prestado:** el anfitrión conserva el último contenido conocido y lo libera para los demás. Prueba en Task 7 (`ContainerLocks`).
3. **Dos jugadores recogen el mismo objeto a la vez:** solo el primero lo recibe y nadie lo duplica. Prueba en Task 7 (`pickup`).
4. **Undécimo jugador, nombre repetido o versión distinta:** se rechaza con el mensaje exacto del diseño y el anfitrión sigue jugando. Prueba en Task 6.
5. **Trama dañada o de más de 4 MiB:** se cierra esa conexión y el anfitrión sigue funcionando. Pruebas en Task 5 y Task 6.

---

### Task 1: Lógica pura del panel y del libro de recetas

**Files:**
- Create: `crates/survivalforest-sim/src/look.rs`, `crates/survivalforest-sim/src/recipe_book.rs`
- Modify: `crates/survivalforest-sim/src/lib.rs`, `crates/survivalforest-sim/src/mining.rs` (exponer la regla del bloque si hace falta)

**Interfaces:**
- Produces:
  - `look::ORIGIN: &str = "SurvivalForest"`
  - `look::LookInfo { title: String, lines: Vec<(String, bool /*rojo*/)>, bar: Option<(f32, f32)> /*actual, máx*/, origin: &'static str }`
  - `look::describe_block(b: BlockId, held: Option<&ItemStack>, mode: GameMode, progress: Option<f32>) -> LookInfo`
  - `look::describe_mob(m: &Mob) -> LookInfo`
  - `recipe_book::fold(s: &str) -> String` (minúsculas, sin tildes)
  - `recipe_book::search(q: &str) -> Vec<ItemId>` (en el orden de `items()`)
  - `recipe_book::Source { Craft(&'static Recipe), Smelt(&'static SmeltRecipe) }`
  - `recipe_book::recipes_for(item: ItemId) -> Vec<Source>`
  - `recipe_book::uses_of(item: ItemId) -> Vec<Source>`
  - `recipe_book::is_fuel(item: ItemId) -> bool`
  - `recipe_book::station(s: &Source) -> &'static str` («Inventario», «Mesa de trabajo» u «Horno»)

- [ ] **Step 1: Escribir las pruebas que fallan** en cada módulo:
  - `stone_needs_pickaxe`: piedra con la mano en supervivencia; una línea `("Se rompe con: Pico (madera o mejor)", true)`.
  - `dirt_by_hand`: la tierra contiene «Se rompe con la mano».
  - `bedrock_unbreakable`: «No se puede romper».
  - `mob_shows_health`: `bar == Some((health, max))` y la categoría en las líneas.
  - `fold_strips_accents`: `fold("Plátano ASADO") == "platano asado"`.
  - `search_ignores_accents`: `search("platano")` contiene `platano` y `platano_asado`.
  - `recipes_for_planks_is_craft`, `recipes_for_iron_ingot_is_smelt`.
  - `uses_of_stick_includes_pick`.
  - `coal_is_fuel`.
  - `station_by_size`: tablones (1×1) en «Inventario», pico en «Mesa de trabajo».
- [ ] **Step 2:** `cargo test -p survivalforest-sim look recipe_book`. Expected: no compila (no existen los módulos).
- [ ] **Step 3: Implementar.** El nombre de la herramienta y el grado mínimo salen de `block_rules.ron`. Los nombres de grado son: 1 madera, 2 piedra, 3 cobre y 4 hierro.
- [ ] **Step 4:** Repetir la prueba. Expected: PASS.
- [ ] **Step 5: Commit** «feat(sim): datos del panel de información y libro de recetas».

### Task 2: Panel «qué estoy mirando» y columna de recetas en el cliente

**Files:**
- Create: `crates/survivalforest-client/src/look_view.rs`, `crates/survivalforest-client/src/recipes_view.rs`
- Modify: `settings.rs` (`info_panel: bool`, serde default `true`), `menu.rs` (fila «Panel de información: Sí/No»), `screens.rs` (lugar para la columna), `main.rs`

**Interfaces:**
- Consumes: Task 1.
- Produces:
  - `RecipeBrowser { query: String, selected: Option<ItemId>, tab: Tab{Recipe,Uses}, page: usize, history: Vec<ItemId> }`
  - `RecipeBrowser::open(&mut self, item)` y `back(&mut self)`, con historial de hasta 20 pasos.

- [ ] **Step 1: Pruebas que fallan** de `RecipeBrowser`:
  - `history_capped_at_20`;
  - `back_returns_previous`;
  - `open_resets_page_and_tab`.

  Y de `Settings`: `old_settings_get_info_panel_on`.
- [ ] **Step 2:** `cargo test -p survivalforest-client recipes_view settings`. Expected: FAIL.
- [ ] **Step 3: Implementar.**
  - El panel va arriba en el centro, se actualiza cada frame con `Target`, el objetivo de criatura de `pick_target` y el progreso de minado, y se oculta con el ajuste.
  - La columna de recetas se ve con cualquier `GameScreen` distinto de `None` y `Death`.
  - Las teclas escriben en el buscador cuando tiene el foco (clic sobre él); con el foco puesto, E no cierra la pantalla.
- [ ] **Step 4:** Las pruebas pasan. `cargo build`, y la prueba de humo con `--shot-screen inventario` muestra la columna. Revisar la captura.
- [ ] **Step 5: Commit** «feat: panel de qué se mira y lista de objetos con recetas».

### Task 3: Marcadores y colores del mapa

**Files:**
- Create: `crates/survivalforest-sim/src/markers.rs`, `crates/survivalforest-client/src/map_tiles.rs`
- Modify: `crates/survivalforest-sim/src/lib.rs`

**Interfaces:**
- Produces:
  - `markers::MarkerColor` (8 valores: Blanco, Verde, Amarillo, Naranja, Rojo, Morado, Azul, Cian, con `rgb()`).
  - `markers::MarkerIcon` (8 valores: Casa, Cueva, Estrella, Bandera, Calavera, Arbol, Pico, Corazon).
  - `markers::Marker { id: u32, name: String, x: i32, y: i32, z: i32, color, icon }`.
  - `markers::Markers { list, next_id }`. Métodos:
    - `add(name, pos, color, icon) -> u32` (el nombre se recorta a 24 caracteres);
    - `edit(id, name, color, icon)`;
    - `remove(id)`;
    - `quick(pos) -> u32` («Marcador N», bandera blanca);
    - `set_death(pos)` (un único «Muerte» con calavera roja).
  - `markers::load(dir) -> Markers` y `markers::save(dir, &Markers)`, en `markers.ron`; si falta, vacío.
  - `markers::edge_clamp(rel: Vec2, half: f32) -> (Vec2, bool /*fuera*/)`.
  - `map_tiles::Palette::from_tiles(tile_pixels: &[[u8;4]]...)`: color medio por capa de textura.
  - `map_tiles::tile_colors(col: &ChunkColumn, north: Option<&ChunkColumn>, pal: &Palette) -> [[u8;3]; 256]`.
  - `map_tiles::MapCache { tiles: HashMap<(i32,i32), Vec<u8>> }`, con `save(dir)` y `load(dir)` en `map.bin` (postcard + lz4).

- [ ] **Step 1: Pruebas que fallan:**
  - `name_capped_24`;
  - `quick_numbers_increase`;
  - `single_death_marker_moves`;
  - `markers_roundtrip`;
  - `edge_clamp_outside`;
  - `water_darker_when_deeper`;
  - `higher_than_north_is_lighter`;
  - `map_cache_roundtrip`;
  - `corrupt_map_cache_is_empty`.
- [ ] **Step 2:** Ejecutar. Expected: FAIL.
- [ ] **Step 3: Implementar.** El relieve se calcula así: `factor = clamp(1 + 0.08 × (h - h_norte), 0.7, 1.3)`. El agua es azul, con `0.55 + 0.45 × (1 - min(profundidad, 8) / 8)`.
- [ ] **Step 4:** PASS.
- [ ] **Step 5: Commit** «feat: marcadores y colores del mapa».

### Task 4: Minimapa, mapa grande y edición de marcadores

**Files:**
- Create: `crates/survivalforest-client/src/map_view.rs`
- Modify:
  - `main.rs`;
  - `session.rs` (cargar y guardar `Markers` y `MapCache`);
  - `survival.rs` (`set_death` al morir);
  - `interact.rs` (N);
  - `icons.rs` (8 iconos de marcador, como líneas en 16×16);
  - `screens.rs` (`GameScreen::Map` y la ventanita de marcador).

**Interfaces:**
- Consumes: Task 3.
- Produces:
  - `MapState { zoom_idx: usize, pan: Vec2, editing: Option<MarkerEdit> }`;
  - `zoom_levels() = [0.5, 1.0, 2.0, 4.0]`;
  - `world_to_screen(center, zoom, p) -> Vec2` y `screen_to_world(...)`, puras.

- [ ] **Step 1: Pruebas que fallan:**
  - `screen_world_roundtrip`;
  - `zoom_clamped` (no baja de 0,5 ni sube de 4).
- [ ] **Step 2:** FAIL.
- [ ] **Step 3: Implementar.**
  - Las teselas se calculan en `AsyncComputeTaskPool` al insertar o remallar una columna.
  - La imagen del minimapa se recompone al cambiar de bloque, como mucho cada 0,1 s.
  - M abre o cierra `GameScreen::Map`. Clic derecho crea un marcador o edita uno (a menos de 6 px de distancia). Arrastrar mueve el mapa y la rueda hace zoom.
  - N crea un marcador rápido. Al morir se llama a `set_death`.
  - De noche, el minimapa se multiplica por `0.75 + 0.25 × luz_del_cielo`.
- [ ] **Step 4:** PASS. Prueba de humo con `--shot-screen mapa`, que abre el mapa con dos marcadores de ejemplo. Revisar la captura.
- [ ] **Step 5: Commit** «feat: minimapa, mapa grande con M y marcadores».

### Task 5: Crate de red, protocolo y tramas

**Files:**
- Create: `crates/survivalforest-net/{Cargo.toml, src/lib.rs, src/proto.rs, src/frame.rs, src/discovery.rs}`
- Modify: `Cargo.toml` (miembro del workspace)

**Interfaces:**
- Produces:
  - `PROTOCOL: u16 = 1`; `MAX_FRAME: usize = 4 << 20`; `MAX_PLAYERS: usize = 10`; `GAME_PORT: u16 = 47800`; `DISCOVERY_PORT: u16 = 47801`.
  - `proto::ToHost` y `proto::ToClient`: enums con los mensajes de la tabla del diseño. Las posiciones son `[f64;3]`, los bloques `u16` y las pilas `(u16 item, u16 n, u16 wear)`, para no depender de Bevy.
  - `proto::RejectReason { Full, NameTaken(String), Version(String), Bad }`, con `message() -> String` exacto:
    - «La partida está llena (10/10)»;
    - «Ya hay un jugador llamado {n}»;
    - «Versión distinta: el anfitrión tiene la {v}»;
    - «No se pudo conectar».
  - `frame::write_frame<W: Write, T: Serialize>(w, &T) -> io::Result<()>`.
  - `frame::read_frame<R: Read, T: DeserializeOwned>(r) -> io::Result<T>`. Devuelve `InvalidData` si la trama es demasiado grande o no se puede decodificar.
  - `discovery::Announce { protocol, game_version, world, host, players, max, mode: u8, port }`, con `to_bytes()` y `from_bytes()`; un paquete que no es suyo da `None`, porque empieza con la firma `b"SFLAN1"`.
  - `discovery::GameList::seen(addr, Announce, now)` y `discovery::GameList::fresh(now) -> Vec<..>`, que quita lo que lleva más de 4 s sin anunciarse.

- [ ] **Step 1: Pruebas que fallan:**
  - `frame_roundtrip`;
  - `oversized_frame_rejected` (una longitud de 5 MiB da `InvalidData`);
  - `garbage_frame_rejected`;
  - `announce_roundtrip`;
  - `foreign_packet_ignored`;
  - `stale_games_dropped_after_4s`;
  - `reject_messages_exact`.
- [ ] **Step 2:** `cargo test -p survivalforest-net`. Expected: FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** PASS.
- [ ] **Step 5: Commit** «feat(net): protocolo, tramas y anuncio en la LAN».

### Task 6: Hilos de red del anfitrión y del cliente

**Files:**
- Create: `crates/survivalforest-net/src/host.rs`, `crates/survivalforest-net/src/client.rs`

**Interfaces:**
- Consumes: Task 5.
- Produces:
  - `host::HostEvent { Joined { conn: u32, name: String }, Msg { conn: u32, msg: ToHost }, Left { conn: u32 } }`.
  - `host::Host::open(info: HostInfo) -> io::Result<Host>`. `HostInfo` lleva world, host_name, mode y game_version, y una función `accept(&Hello) -> Result<Welcome, RejectReason>` que el anfitrión aporta para cargar el estado guardado.
  - Métodos de `Host`: `port()`, `poll() -> Vec<HostEvent>`, `send(conn, ToClient)`, `broadcast(ToClient)`, `kick(conn)`, `players() -> usize` (incluido el anfitrión) y `close()`.
  - El anfitrión rechaza por su cuenta lo lleno (si `players() >= 10`), los nombres repetidos y una versión de protocolo o de juego distinta. Envía el anuncio UDP cada segundo y `Ping` cada segundo, y desconecta tras 10 s sin datos.
  - `client::Client::connect(addr, hello: Hello, timeout) -> Result<(Client, Welcome), String>`. El error es el mensaje para quien juega.
  - Métodos de `Client`: `poll() -> Vec<ToClient>`, `send(ToHost)`, `alive() -> bool` y `close()`.
  - `discovery::Listener::start() -> Listener` y `Listener::games() -> Vec<(SocketAddr, Announce)>`.

- [ ] **Step 1: Pruebas que fallan** (sobre 127.0.0.1, con el puerto 0 para no chocar):
  - `client_joins_and_gets_welcome`;
  - `eleventh_player_rejected_full`;
  - `duplicate_name_rejected`;
  - `version_mismatch_rejected`;
  - `messages_flow_both_ways`;
  - `client_close_emits_left`;
  - `garbage_connection_does_not_stop_host` (se envían bytes basura y después entra un cliente bueno);
  - `heartbeat_timeout_drops_silent_peer` (timeout configurable en pruebas).
- [ ] **Step 2:** FAIL.
- [ ] **Step 3: Implementar.** Un hilo acepta conexiones. Cada conexión tiene un hilo lector y otro escritor, unidos por `mpsc`. El puerto se elige del 47800 al 47809, o 0 en pruebas.
- [ ] **Step 4:** PASS (`cargo test -p survivalforest-net`).
- [ ] **Step 5: Commit** «feat(net): conexiones del anfitrión y del cliente».

### Task 7: Reglas puras de LAN y lado del anfitrión

**Files:**
- Create: `crates/survivalforest-sim/src/lan.rs`, `crates/survivalforest-client/src/net_host.rs`
- Modify:
  - `streaming.rs` (cargar sin mallar en un radio de 4 alrededor de los clientes; `World::encoded(p) -> Option<Vec<u8>>`);
  - `survival.rs` (`life_step` recibe los `PlayerView` remotos; `AttackPlayer` va a `Hurt`);
  - `menu.rs` (botones «Abrir a LAN» y «Cerrar LAN» en la pausa);
  - `session.rs` (guardar `players/<nombre>.ron`);
  - `main.rs`;
  - `crates/survivalforest-world/src/region.rs` (`encode_chunk` público si hace falta).

**Interfaces:**
- Consumes: Task 6, `Mobs::tick`, `PlayerView`, `region::decode_chunk`.
- Produces:
  - `lan::ContainerLocks`: `try_open(pos, conn) -> bool`, `close(pos, conn) -> bool`, `drop_conn(conn) -> Vec<BlockPos>`.
  - `lan::validate_edit(player: DVec3, pos: BlockPos, place: bool, w: &impl ChunkAccess) -> bool`: distancia de hasta 6, columna cargada y, al poner, el sitio libre.
  - `lan::pickup(items: &mut GroundItems, id: u64, at: DVec3) -> Option<ItemStack>`: a menos de 2 bloques, y solo una vez.
  - `lan::RemotePlayer { conn, name, pos, yaw, pitch, held, mode, alive, last_save: PlayerSaveFull }`.
  - `lan::save_remote(dir, name, &PlayerSaveFull)` y `load_remote(dir, name) -> Option<PlayerSaveFull>`.
  - Cliente: recurso `NetRole { Offline, Host(HostSession), Remote(RemoteSession) }` y el sistema `host_step` (FixedUpdate, después de `life_step`).

- [ ] **Step 1: Pruebas que fallan** en `lan.rs`:
  - `container_lock_exclusive`;
  - `dropped_conn_releases_locks`;
  - `edit_too_far_rejected`;
  - `place_into_occupied_rejected`;
  - `pickup_only_once`;
  - `pickup_too_far_ignored`;
  - `remote_save_roundtrip`.
- [ ] **Step 2:** FAIL.
- [ ] **Step 3: Implementar** la lógica y `host_step`:
  - columnas;
  - ediciones validadas, con reenvío de `Blocks` (incluidos el fuego y las ediciones del anfitrión);
  - instantáneas de jugadores (20 Hz), criaturas (10 Hz, a menos de 64 bloques, como mucho 128) y objetos (4 Hz, como mucho 256);
  - recogidas, baúles y hornos prestados;
  - `Hurt`, `Sky` y `Notice`;
  - guardado de los remotos.
- [ ] **Step 4:** PASS, y el cliente compila sin avisos.
- [ ] **Step 5: Commit** «feat: abrir el mundo a la LAN (anfitrión)».

### Task 8: Lado del cliente remoto y pantalla Multijugador

**Files:**
- Create: `crates/survivalforest-client/src/net_remote.rs`
- Modify:
  - `menu.rs` (`Screen::Multiplayer`, lista, campo de IP, «Actualizar», mensaje de error; ajuste «Nombre» en Ajustes);
  - `settings.rs` (`player_name`, por defecto «Jugador» más 3 cifras);
  - `session.rs` (`enter_remote`);
  - `streaming.rs` (origen de columnas: disco o anfitrión; sin guardar en remoto);
  - `survival.rs`, `interact.rs` y `screens.rs` (en remoto se envían los mensajes en vez de tocar el mundo);
  - `sky.rs` (hora del anfitrión);
  - `main.rs` (condiciones de ejecución según el rol).

**Interfaces:**
- Consumes: Tasks 6 y 7.
- Produces:
  - `lan::PendingEdits`: `requested(c)`, `edit(pos, b) -> bool` (`true` si se guardó por estar la columna pedida y no recibida), `take(c) -> Vec<(BlockPos, BlockId)>`.
  - `lan::Interp<T>`: interpolación con 100 ms de retraso entre instantáneas; `push(t, v)` y `sample(t) -> Option<T>`.
  - `settings::valid_name(s) -> String`: recorta a 16 y quita caracteres de control.

- [ ] **Step 1: Pruebas que fallan:**
  - `edit_before_column_is_kept`;
  - `edit_after_column_not_buffered`;
  - `interp_between_snapshots`;
  - `interp_holds_last`;
  - `name_trimmed_16`;
  - `old_settings_get_a_name`.
- [ ] **Step 2:** FAIL.
- [ ] **Step 3: Implementar.**
  - Conexión desde la lista o la IP; al recibir `Welcome` se entra en `AppState::Loading` con `enter_remote`.
  - En remoto no corren: `Mobs::tick`, el fuego, el clima, los hornos (salvo el prestado), `load_nearby_regions`, el autoguardado del mundo, F3+T ni F3+F7.
  - Si se pierde la conexión, se vuelve al menú con «Se perdió la conexión con el anfitrión».
- [ ] **Step 4:** PASS.
- [ ] **Step 5: Commit** «feat: entrar a partidas LAN (cliente)».

### Task 9: Otros jugadores en pantalla, avisos y F3

**Files:**
- Create: `crates/survivalforest-client/src/players_view.rs`
- Modify: `hud.rs` (avisos arriba a la izquierda durante 5 s, línea «Red» en F3, puntos de jugadores en el minimapa), `map_view.rs`, `main.rs`

**Interfaces:**
- Consumes: Tasks 7 y 8.
- Produces: `shirt_color(name: &str) -> Color` (8 colores, siempre el mismo para el mismo nombre) y `net_line(role) -> String`.

- [ ] **Step 1: Pruebas que fallan:**
  - `shirt_color_stable`;
  - `net_line_offline` («Red: un jugador»);
  - `net_line_host` («Red: anfitrión (3/10)»).
- [ ] **Step 2:** FAIL.
- [ ] **Step 3: Implementar.**
  - La figura es de bloques, con piernas y brazos que se mueven con la velocidad.
  - El nombre va en `Text2d` mirando a la cámara.
  - En la mano lleva un cubo con el color del objeto.
- [ ] **Step 4:** PASS.
- [ ] **Step 5: Commit** «feat: otros jugadores, avisos de entrada y salida y línea de red en F3».

### Task 10: Prueba de LAN, capturas, versión y entrega

**Files:**
- Create: `crates/survivalforest-net/tests/partida_lan.rs`
- Modify:
  - `main.rs` (`--smoke-lan <s>` con un cliente falso en el mismo proceso; `--shot-screen criaturas`);
  - `.github/workflows/ci.yml` (paso `--smoke-lan 40`);
  - `Cargo.toml` (versión `0.4.0`);
  - `README.md` (estado: etapa 4 de 5; sección «Qué hay en la etapa 4»; controles M, N; Multijugador).

- [ ] **Step 1: Prueba de integración** `partida_lan.rs`. Un anfitrión de prueba con un mundo plano de `testworld`, o con la lógica de `lan`, y dos clientes:
  - los dos entran;
  - uno rompe un bloque y el otro recibe `Blocks`;
  - ambos piden el mismo objeto y solo uno lo recibe;
  - el undécimo es rechazado;
  - al cerrar uno, el otro recibe `Notice`.
- [ ] **Step 2:** Ejecutar. Expected: PASS una vez montado el anfitrión de prueba.
- [ ] **Step 3:** `--smoke-lan 40` bajo xvfb termina con exit 0, y la captura muestra la figura del cliente falso con su nombre. Revisar la captura.
- [ ] **Step 4:** Suite completa: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`.
- [ ] **Step 5: Commit** «chore: etapa 4 lista: prueba LAN, capturas y versión 0.4.0».

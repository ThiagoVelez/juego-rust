# SurvivalForest · Etapa 3 (Vida y clima): plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** criaturas con IA, clima, fuego y veredas en una versión jugable 0.3.0.

**Architecture:** los datos nuevos van en RON dentro de `survivalforest-core`; las reglas (criaturas, clima, fuego) son código puro en `survivalforest-sim`, que devuelve eventos y ediciones de bloques; `survivalforest-world` genera las veredas; el cliente Bevy solo dibuja, suena y traduce la entrada, igual que `drops_view.rs` con los objetos del suelo.

**Tech Stack:** Rust 1.97 (edición 2024), Bevy 0.20, glam 0.33, serde + ron 0.12.

**Spec:** `docs/superpowers/specs/2026-12-18-etapa-3-vida-y-clima-design.md`

## Global Constraints

- Todo en Rust; sin dependencias nuevas salvo que tengan licencia MIT, Apache-2.0, BSD o Zlib. No hace falta ninguna nueva para esta etapa.
- Arte y sonido generados por código; ningún archivo de audio ni modelo descargado.
- Valores ajustables en RON dentro de `crates/survivalforest-core/data/` cargados con `include_str!`.
- Los ids de bloque existentes no cambian; los nuevos van al final (`FIRE = 38`, `BEEHIVE = 39`).
- Los objetos se guardan por clave: añadir objetos no rompe guardados.
- Un mundo de la etapa 2 abre sin perder nada (archivos sin los campos nuevos cargan con valores por defecto).
- Nada de nombres, siluetas, colores o sonidos de Minecraft.
- Reglas en `survivalforest-sim`, nunca en el cliente.
- CI en verde: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, prueba de humo `--smoke` con xvfb.
- Textos de interfaz en español con tildes.

## Review Focus

1. **Criaturas en chunks que se descargan:** una criatura cuyo chunk no está cargado no se mueve ni cae al vacío; se queda quieta hasta que vuelve a cargarse. Prueba en Task 5.
2. **Golpe a criatura detrás de una pared:** si el bloque está más cerca que la criatura en la línea de mira, se golpea el bloque, no la criatura. Prueba en Task 8.
3. **Fuego bajo techo durante la lluvia:** la lluvia solo apaga el fuego que tiene cielo abierto encima. Prueba en Task 4.
4. **Muerte del jugador por una criatura en creativo:** en creativo ninguna criatura hace daño, aunque ya estuviera persiguiendo al cambiar de modo. Prueba en Task 6.
5. **Abrir un baúl de vereda dos veces o tras guardar:** el botín se genera una sola vez y queda guardado; no se regenera al recargar. Prueba en Task 10.

---

### Task 1: Datos nuevos de objetos, bloques y valores

**Files:**
- Modify: `crates/survivalforest-core/src/block.rs` (bloques `FIRE = 38 "fire" "Fuego"` op=false so=false br=false li=12; `BEEHIVE = 39 "beehive" "Colmena"` op=true so=true br=true)
- Modify: `crates/survivalforest-core/src/item.rs` (`Tool.attack: f32` con `#[serde(default)]`; `BlockRules.flammable: bool` con default false; `pub fn attack_damage(held: Option<ItemId>) -> f32`)
- Modify: `crates/survivalforest-core/data/items.ron`, `block_rules.ron`, `recipes.ron` (horno), `tuning.ron`
- Modify: `crates/survivalforest-core/src/tuning.rs`
- Modify: `crates/survivalforest-client/src/textures.rs` (teselas `fire`, `beehive_top`, `beehive_side` e iconos de los objetos nuevos)

**Interfaces:**
- Produces: `block::{FIRE, BEEHIVE}`; `item::attack_damage(Option<ItemId>) -> f32`; `block_rules(b).flammable`; claves de objeto `leather`, `feather`, `honey`, `beef_raw`, `beef_cooked`, `chicken_raw`, `chicken_cooked`, `goat_raw`, `goat_cooked`, `spider_silk`, `ghost_mist`, `wendigo_antler`, `espanto_straw`; campos de `Tuning` listados en el paso 3.

- [ ] **Step 1: Pruebas en `item.rs` y `tuning.rs`**

```rust
#[test] fn attack_damage_by_tool() {
    assert_eq!(attack_damage(None), 1.0);
    assert_eq!(attack_damage(item_by_key("machete_wood")), 4.0);
    assert_eq!(attack_damage(item_by_key("machete_iron")), 7.0);
    assert_eq!(attack_damage(item_by_key("pick_stone")), 3.0);
    assert_eq!(attack_damage(item_by_key("planks")), 1.0);
}
#[test] fn flammable_blocks() {
    assert!(block_rules(block::LOG).flammable && block_rules(block::LEAVES).flammable);
    assert!(!block_rules(block::STONE).flammable && !block_rules(block::FIRE).flammable);
}
#[test] fn raw_meat_smelts_to_cooked() { /* las tres carnes tienen receta de horno a su versión asada */ }
#[test] fn new_items_exist_and_honey_is_food() { /* todas las claves de Produces existen; honey.food.is_some() */ }
```

- [ ] **Step 2: `cargo test -p survivalforest-core` falla (no existen)**
- [ ] **Step 3: Implementar datos.** Daño: mano 1; herramientas no machete 2/3/3/4 por nivel 1–4; machete 4/5/6/7. Carnes: cruda hambre 2, asada 8 (vaca), 6 (pollo, cabra). Miel hambre 4, se come en 0,8 s. Hostiles sueltan materiales que sirven de combustible (`ghost_mist`, `espanto_straw` 0,5) o de nada más por ahora (`wendigo_antler`, `spider_silk`). Inflamables: log, leaves, guava_leaves, planks, bamboo, coffee_bush, frailejon, platanera, blackberry_bush, chest, crafting_table, beehive. Colmena suelta 1–3 `honey`. Campos nuevos de `Tuning` (con valores iniciales): `mob_cap_passive: 16`, `mob_cap_hostile: 20`, `mob_spawn_min: 24.0`, `mob_spawn_max: 64.0`, `mob_despawn: 96.0`, `hit_cooldown: 0.5`, `knockback: 0.45`, `mob_invuln: 0.4`, `fire_damage_per_sec: 1.0`, `fire_spread_chance: 0.04`, `fire_burnout_secs: [6.0, 20.0]`, `rain_extinguish_secs: 3.0`, `weather_clear_secs: [600.0, 1500.0]`, `weather_rain_secs: [240.0, 600.0]`, `storm_chance: 0.3`, `lightning_every_secs: [8.0, 30.0]`, `lightning_damage: 6.0`, `breed_cooldown: 300.0`, `grow_secs: 600.0`.
- [ ] **Step 4: `cargo test -p survivalforest-core` pasa; `cargo build -p survivalforest-client` compila**
- [ ] **Step 5: Commit** `feat(core): carne, cuero, miel, fuego, colmena, daño de ataque e inflamables`

### Task 2: Especies en datos (`mobs.ron`)

**Files:**
- Create: `crates/survivalforest-core/src/mob.rs`, `crates/survivalforest-core/data/mobs.ron`
- Modify: `crates/survivalforest-core/src/lib.rs`

**Interfaces:**
- Produces:
  - `pub struct MobKind(pub u16)` (se guarda por clave, como `ItemId`); `pub fn mob_kinds() -> &'static [MobDef]`; `pub fn mob_kind(k: MobKind) -> &'static MobDef`; `pub fn mob_by_key(&str) -> Option<MobKind>`.
  - `pub enum Category { Passive, Neutral, Hostile }`, `pub enum Movement { Walk, Fly, Swim, Climb }`, `pub enum When { Day, Night, Always }`.
  - `MobDef { kind, key, name_es, category, health, speed, run_speed, size: [f32; 3] /*ancho, alto, largo*/, eye: f32, movement, sight: f32, attack: Option<Attack { damage, reach, cooldown }>, food: Vec<String>, breeds: bool, spawn: Spawn { biomes: Vec<String> /*claves de bioma*/, when, max_light: Option<u8>, min_light: Option<u8>, underground: bool, group: (u8, u8), weight: f32 }, drops: Vec<Drop>, xp: f32, body: Vec<BodyPart { name, size: [f32;3], offset: [f32;3], color: [u8;3], joint: Joint }>, marks: Vec<Mark>, call: Call { wave: String, pitch: f32 } }`.
  - `pub enum Joint { Fixed, Head, LegFront, LegBack, Wing, Tail }`.

- [ ] **Step 1: Pruebas en `mob.rs`**

```rust
#[test] fn twelve_species_from_the_owner_list() {
    for k in ["paramo_cow","hen","goat","macaw","turtle","spectacled_bear","jaguar","bees",
              "ghost","wendigo","espanto","giant_spider"] { assert!(mob_by_key(k).is_some(), "{k}"); }
}
#[test] fn categories_match_design() { /* 5 pacíficas, 3 neutrales, 4 hostiles por clave */ }
#[test] fn drops_and_food_resolve_to_items() { /* cada drops.item y cada food existe en items */ }
#[test] fn spawn_biomes_exist() { /* cada clave de bioma corresponde a un Biome */ }
#[test] fn no_minecraft_names() {
    for d in mob_kinds() { for bad in ["creeper","zombie","enderman","skeleton"] {
        assert!(!d.key.contains(bad) && !d.name_es.to_lowercase().contains(bad)); } }
}
#[test] fn bodies_have_legs_or_wings_and_a_head() { /* toda especie tiene ≥1 Joint::Head, y LegFront o Wing salvo ghost */ }
```

- [ ] **Step 2: falla** — `cargo test -p survivalforest-core mob`
- [ ] **Step 3: Escribir `mob.rs` (deserializa como `items.ron`) y `mobs.ron`.** Nombres en el juego: Vaca de páramo, Gallina, Cabra, Guacamaya, Tortuga, Oso de anteojos, Jaguar, Abejas, Fantasma, Wendigo, Espanto del cafetal, Araña gigante. Aparición: vaca páramo/sabana; gallina montaña cafetera/valle de guaduales; cabra páramo/nevado; guacamaya selva/bosque de niebla (vuela); tortuga costa/manglar (nada); oso bosque de niebla/páramo; jaguar selva/manglar; abejas junto a colmenas (selva, montaña cafetera); fantasma cualquier bioma de noche, luz ≤ 7; wendigo bosque de niebla, nevado y páramo de noche; espanto montaña cafetera de noche; araña bajo tierra, luz ≤ 4, siempre. El biome se refiere por clave en minúsculas (`coffee_mountain`, `paramo`, …): añadir `Biome::key()` y `Biome::from_key()` en `survivalforest-world` no es posible desde core, así que `mob.rs` valida las claves contra una lista local `BIOME_KEYS` y `survivalforest-world` tiene una prueba que comprueba que `BIOME_KEYS` coincide con `Biome::ALL`.
- [ ] **Step 4: pasa**
- [ ] **Step 5: Commit** `feat(core): las 12 especies de criaturas en datos`

### Task 3: Clima

**Files:**
- Create: `crates/survivalforest-sim/src/weather.rs`
- Modify: `crates/survivalforest-sim/src/lib.rs`, `crates/survivalforest-sim/src/persist.rs` (`weather.ron` en la carpeta del mundo)
- Modify: `crates/survivalforest-world/src/worldgen/biome.rs` (`Biome::key(&self) -> &'static str`, prueba contra `mob::BIOME_KEYS`)

**Interfaces:**
- Produces:
  - `pub enum Sky { Clear, Rain, Storm }`; `pub enum Precip { None, Rain, Snow }`.
  - `#[derive(Serialize, Deserialize, Default)] pub struct Weather { pub sky: Sky, pub remaining: f32, pub rain: f32 /*0..1*/, pub thunder: f32, pub lightning_in: f32, rng: u64 }`.
  - `impl Weather { pub fn new(seed: u64) -> Self; pub fn tick(&mut self, dt: f32) -> Option<()> /*Some cuando toca un rayo*/; pub fn darkness(&self) -> f32; pub fn set(&mut self, sky: Sky) }`.
  - `pub fn precipitation(biome: Biome, y: i32) -> Precip` (nevado y páramo por encima de y=110: nieve; desierto rojo y sabana: nada; resto: lluvia).
  - `pub fn strike_point(w: &impl ChunkAccess, around: BlockPos, rng: &mut u64) -> Option<BlockPos>` (bloque de superficie cargado dentro de 48 bloques).
  - `persist::{load_weather(dir, seed) -> Weather, save_weather(dir, &Weather) -> io::Result<()>}`.

- [ ] **Step 1: Pruebas**

```rust
#[test] fn same_seed_same_weather() { /* dos Weather::new(7) avanzados 3 h de juego dan la misma secuencia de Sky */ }
#[test] fn rain_level_ramps_smoothly() { /* al pasar a Rain, rain sube ≤ 0.1 por segundo */ }
#[test] fn lightning_only_in_storms() { /* en Clear y Rain, tick nunca devuelve Some en 1 h */ }
#[test] fn precipitation_by_biome() {
    assert_eq!(precipitation(Biome::SnowPeak, 150), Precip::Snow);
    assert_eq!(precipitation(Biome::Paramo, 80), Precip::Rain);
    assert_eq!(precipitation(Biome::RedDesert, 80), Precip::None);
}
#[test] fn stage2_world_starts_clear() { /* load_weather en carpeta sin weather.ron → Sky::Clear */ }
#[test] fn weather_roundtrip() {}
```

- [ ] **Step 2: falla** · **Step 3: implementar** (duraciones de `tuning`; generador `splitmix64` local) · **Step 4: pasa**
- [ ] **Step 5: Commit** `feat(sim): clima determinista con lluvia, tormenta y nieve por bioma`

### Task 4: Fuego

**Files:**
- Create: `crates/survivalforest-sim/src/fire.rs`
- Modify: `crates/survivalforest-sim/src/lib.rs`

**Interfaces:**
- Produces:
  - `#[derive(Default, Serialize, Deserialize)] pub struct Fires(pub HashMap<BlockPos, f32 /*segundos restantes*/>, u64 /*rng*/)`.
  - `impl Fires { pub fn ignite(&mut self, w: &impl ChunkAccess, p: BlockPos) -> Option<(BlockPos, BlockId)>; pub fn tick(&mut self, w: &impl ChunkAccess, raining: bool, dt: f32) -> Vec<(BlockPos, BlockId)>; pub fn burning_at(&self, aabb: &Aabb) -> bool }`.
  - `ignite` solo prende si `p` es aire y el bloque de debajo o un vecino es inflamable (devuelve la edición `(p, FIRE)`). Las ediciones las aplica quien llama (cliente: `streaming::set_block`).

- [ ] **Step 1: Pruebas** (mundo de prueba con `HashMap<ChunkPos, ChunkColumn>`)

```rust
#[test] fn fire_spreads_only_to_flammable() { /* fuego junto a tronco y piedra: tras 120 s la piedra sigue, el tronco ardió o se volvió fuego/aire */ }
#[test] fn fire_burns_out() { /* fuego sobre piedra sola: en ≤ 20 s la edición (p, AIR) */ }
#[test] fn rain_extinguishes_open_sky_only() { /* fuego al aire libre con raining=true se apaga en ≤ 3 s; fuego con un bloque de techo encima sigue tras 3 s */ }
#[test] fn cannot_ignite_without_fuel() { /* ignite sobre piedra devuelve None */ }
#[test] fn burning_at_detects_overlap() {}
```

- [ ] **Step 2–4:** falla, implementar, pasa. «Cielo abierto» = `p.y` mayor que la altura del heightmap de su columna.
- [ ] **Step 5: Commit** `feat(sim): fuego que se propaga, se apaga solo y con la lluvia`

### Task 5: Criaturas: estado, física y deambular

**Files:**
- Create: `crates/survivalforest-sim/src/mobs/mod.rs`, `crates/survivalforest-sim/src/mobs/body.rs` (física por tipo de movimiento)
- Modify: `crates/survivalforest-sim/src/lib.rs`, `crates/survivalforest-sim/src/physics.rs` (`Aabb::sized(feet: DVec3, w: f64, h: f64) -> Aabb`)

**Interfaces:**
- Produces:
  - `pub type MobId = u32;`
  - `#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Mob { pub id: MobId, pub kind: MobKind, pub pos: DVec3, pub vel: DVec3, pub yaw: f32, pub health: f32, pub age: f32 /*s; <0 = cría*/, pub state: MobState, #[serde(skip)] pub ai: AiMemory, pub love: f32, pub breed_cd: f32, pub angry_at: Option<u32 /*jugador*/>, pub hurt_t: f32, pub dying: f32, pub on_ground: bool }`.
  - `pub enum MobState { Idle, Wander, Flee, Follow, Mate, Chase, Attack, Eat }` (serializable; el cliente lo usa para animar).
  - `#[derive(Default, Serialize, Deserialize)] pub struct Mobs { pub list: Vec<Mob>, next_id: MobId, rng: u64 }`.
  - `pub struct PlayerView { pub id: u32, pub feet: DVec3, pub mode: GameMode, pub held: Option<ItemId>, pub alive: bool }`.
  - `pub struct TickCtx<'a, W: ChunkAccess> { pub w: &'a W, pub players: &'a [PlayerView], pub night: f32, pub sky: Sky, pub dt: f32, pub light_at: &'a dyn Fn(BlockPos) -> u8, pub biome_at: &'a dyn Fn(i32, i32) -> &'static str /*clave del bioma*/, pub fires: &'a Fires }`.
  - `pub enum MobEvent { Hurt { id, pos }, Died { id, kind, pos, drops: Vec<ItemStack>, xp: f32 }, AttackPlayer { player: u32, damage: f32, from: DVec3 }, Sound { kind, pos, what: SoundWhat }, Born { id } }`; `pub enum SoundWhat { Call, Hurt, Death }`.
  - `impl Mobs { pub fn new(seed: u64) -> Self; pub fn spawn(&mut self, kind: MobKind, pos: DVec3, baby: bool) -> MobId; pub fn get(&self, id) -> Option<&Mob>; pub fn tick<W: ChunkAccess>(&mut self, c: &TickCtx<W>) -> Vec<MobEvent> }`.

- [ ] **Step 1: Pruebas en `mobs/mod.rs`** (mundo plano de prueba con una pared)

```rust
#[test] fn walker_falls_and_rests_on_ground() {}
#[test] fn wanderer_never_enters_walls() { /* 60 s de deambular: la caja nunca se solapa con un bloque sólido */ }
#[test] fn walker_steps_up_one_block_not_two() {}
#[test] fn mob_in_unloaded_chunk_stays_put() { /* sin columna cargada bajo ella, pos no cambia en 10 s */ }
#[test] fn macaw_flies_and_turtle_floats() { /* guacamaya no cae al suelo; tortuga en agua queda a flote */ }
#[test] fn spider_climbs_walls() { /* araña junto a una pared de 4 bloques termina encima en ≤ 10 s */ }
#[test] fn same_seed_same_behavior() {}
```

- [ ] **Step 2–4:** falla, implementar, pasa. Física con `move_and_collide`; voladoras sin gravedad con altura objetivo de 3–8 bloques sobre el suelo; nadadoras con flotación en `WATER`; trepadoras suben a `speed` cuando chocan horizontalmente.
- [ ] **Step 5: Commit** `feat(sim): criaturas con física por especie y deambular`

### Task 6: Criaturas: IA (huir, comida, crías, perseguir, atacar, enfado)

**Files:**
- Create: `crates/survivalforest-sim/src/mobs/ai.rs`, `crates/survivalforest-sim/src/mobs/path.rs`

**Interfaces:**
- Consumes: Task 5.
- Produces:
  - `path::find_path(w: &impl ChunkAccess, from: BlockPos, to: BlockPos, height: i32, max_nodes: usize) -> Option<Vec<BlockPos>>` (A* sobre celdas transitables: suelo sólido debajo, `height` bloques libres; subir 1, bajar hasta 3).
  - `impl Mobs { pub fn feed(&mut self, id: MobId, item: ItemId) -> bool /*true si la comió (gasta 1)*/; pub fn anger_group(&mut self, at: DVec3, kind: MobKind, player: u32, radius: f64) }`.

- [ ] **Step 1: Pruebas**

```rust
#[test] fn path_around_wall() {}
#[test] fn path_gives_up_after_max_nodes() {}
#[test] fn passive_flees_after_hit() { /* tras hit, se aleja del jugador ≥ 6 bloques en 4 s */ }
#[test] fn cow_follows_player_holding_food() {}
#[test] fn two_fed_adults_make_a_baby_that_grows() { /* Born; la cría tiene age<0 y es adulta tras grow_secs */ }
#[test] fn breed_cooldown_blocks_second_baby() {}
#[test] fn hostile_chases_and_attacks_survival_player() { /* AttackPlayer con damage de datos */ }
#[test] fn no_attacks_in_creative_even_mid_chase() { /* persigue en supervivencia, se cambia el PlayerView a Creative: 0 AttackPlayer en 10 s */ }
#[test] fn bear_neutral_until_hit() {}
#[test] fn bees_anger_as_group() {}
#[test] fn ghost_fades_at_dawn() { /* night=0 → Died sin drops ni xp en ≤ 5 s */ }
#[test] fn dead_player_is_not_targeted() {}
```

- [ ] **Step 2–4:** falla, implementar, pasa. La búsqueda de caminos se recalcula como mucho cada 1 s por criatura y con `max_nodes = 400`; si falla, línea recta.
- [ ] **Step 5: Commit** `feat(sim): IA de criaturas: huir, comida, crías, perseguir y atacar`

### Task 7: Aparición y desaparición

**Files:**
- Create: `crates/survivalforest-sim/src/mobs/spawn.rs`

**Interfaces:**
- Produces: `impl Mobs { pub fn spawn_tick<W: ChunkAccess>(&mut self, c: &TickCtx<W>) -> usize /*creadas*/ ; pub fn despawn_far(&mut self, players: &[PlayerView]) }` (llamadas desde `tick`, públicas para pruebas).

- [ ] **Step 1: Pruebas**

```rust
#[test] fn hostiles_only_at_night_and_dark() {}
#[test] fn storms_allow_daytime_hostiles() {}
#[test] fn no_hostiles_in_creative() {}
#[test] fn caps_per_category() { /* tras 10 min de ticks, pacíficas ≤ mob_cap_passive y hostiles ≤ mob_cap_hostile por jugador */ }
#[test] fn spawn_distance_band() { /* toda criatura creada está entre 24 y 64 bloques del jugador */ }
#[test] fn species_in_their_biomes() { /* en un mundo todo páramo nunca aparece una gallina */ }
#[test] fn spiders_underground_only() {}
#[test] fn far_hostiles_despawn_passives_stay() {}
```

- [ ] **Step 2–4:** falla, implementar, pasa.
- [ ] **Step 5: Commit** `feat(sim): aparición de criaturas por bioma, luz, hora y clima`

### Task 8: Combate

**Files:**
- Create: `crates/survivalforest-sim/src/mobs/combat.rs`
- Modify: `crates/survivalforest-sim/src/vitals.rs` (`pub fn damage(&mut self, amount: f32, mode: GameMode) -> f32`), `crates/survivalforest-sim/src/action.rs` (`Action::Attack(MobId)`, `Action::Feed(MobId)`)

**Interfaces:**
- Produces:
  - `impl Mobs { pub fn raycast(&self, eye: DVec3, dir: DVec3, reach: f64) -> Option<(MobId, f64)>; pub fn hit(&mut self, id: MobId, damage: f32, from: DVec3, player: u32) -> Vec<MobEvent> }`.
  - `pub fn pick_target(mob_hit: Option<(MobId, f64)>, block_hit_dist: Option<f64>) -> Option<MobId>` (criatura solo si está más cerca que el bloque).
  - `pub fn attack_wear(inv: &mut Inventory, slot: usize)` (gasta 1 de durabilidad del arma; las herramientas que no son machete gastan 2).

- [ ] **Step 1: Pruebas**

```rust
#[test] fn machete_kills_faster_than_hand() {}
#[test] fn knockback_and_invulnerability() { /* dos hit seguidos dentro de mob_invuln: solo uno resta vida */ }
#[test] fn death_gives_drops_and_xp_from_data() {}
#[test] fn block_in_front_wins() {
    assert_eq!(pick_target(Some((3, 4.0)), Some(2.5)), None);
    assert_eq!(pick_target(Some((3, 2.0)), Some(2.5)), Some(3));
    assert_eq!(pick_target(Some((3, 2.0)), None), Some(3));
}
#[test] fn hitting_a_neutral_angers_it() {}
#[test] fn player_damage_respects_creative() { /* Vitals::damage en Creative devuelve 0 */ }
#[test] fn attack_wears_tools() {}
#[test] fn fire_and_lightning_hurt_mobs() { /* Mobs::tick con Fires ardiendo en su caja resta vida */ }
```

- [ ] **Step 2–4:** falla, implementar, pasa.
- [ ] **Step 5: Commit** `feat(sim): golpear criaturas, empuje, botín y daño al jugador`

### Task 9: Guardado de criaturas

**Files:**
- Modify: `crates/survivalforest-sim/src/persist.rs` (`ExtrasFile.mobs: Vec<Mob>` con `#[serde(default)]`; `EXTRAS_VERSION` +1; `save_extras`/`try_load_extras` reciben y devuelven `Vec<Mob>`; `regions_in` cuenta las criaturas)

**Interfaces:**
- Produces: `save_extras(dir, r, be, items, mobs: &[Mob])`, `try_load_extras(dir, r) -> Result<(BlockEntities, GroundItems, Vec<Mob>), String>`, `save_all_extras(dir, be, items, mobs: &Mobs)`. Solo se guardan las de categoría `Passive` y `Neutral`.

- [ ] **Step 1: Pruebas** `mobs_roundtrip`, `hostiles_not_saved`, `stage2_extras_file_loads_without_mobs` (un archivo literal de la versión anterior, sin campo `mobs`).
- [ ] **Step 2–4:** falla, implementar, pasa (adaptar las llamadas del cliente en `survival.rs` y `session.rs` para que compile).
- [ ] **Step 5: Commit** `feat(sim): las criaturas pacíficas y neutrales se guardan por región`

### Task 10: Veredas, colmenas y baúles con botín

**Files:**
- Create: `crates/survivalforest-world/src/worldgen/villages.rs`, `crates/survivalforest-sim/src/loot.rs`
- Modify: `crates/survivalforest-world/src/worldgen/mod.rs`, `features.rs` (colmena colgada bajo las hojas en algunos árboles de selva y montaña cafetera), `crates/survivalforest-sim/src/containers.rs`

**Interfaces:**
- Produces:
  - `villages::plan(wg: &WorldGen, cell: (i32, i32)) -> Option<VillagePlan>`; `pub struct VillagePlan { pub houses: Vec<House { pub origin: BlockPos, pub size: (u8, u8), pub chest: Option<BlockPos> }>, pub paths: Vec<(IVec2, IVec2)> }`; `villages::build(col: &mut ChunkColumn, wg: &WorldGen)` (llamado desde `generate` después de `decorate`); `pub const CELL: i32 = 384;`.
  - `loot::village_chest(seed: u64, pos: BlockPos) -> Chest`.
  - `BlockEntities::open_or_loot(&mut self, pos: BlockPos, is_loot: impl Fn(BlockPos) -> bool, seed: u64) -> &mut BlockEntity` (si no hay entidad y es baúl de vereda, crea el botín una sola vez).
  - `WorldGen::is_village_chest(&self, p: BlockPos) -> bool`.

- [ ] **Step 1: Pruebas**

```rust
#[test] fn village_plan_is_deterministic() {}
#[test] fn every_house_fits_in_one_chunk() {}
#[test] fn chunk_order_does_not_matter() { /* generar 5×5 chunks de una celda con vereda en orden normal y en orden inverso: columnas idénticas */ }
#[test] fn villages_only_in_allowed_biomes() {}
#[test] fn three_to_six_houses_and_one_chest() {}
#[test] fn loot_once_and_kept() { /* open_or_loot dos veces: mismo contenido; tras save_extras/try_load_extras sigue el contenido, y vaciarlo no lo regenera */ }
#[test] fn beehives_hang_from_trees() {}
```

- [ ] **Step 2–4:** falla, implementar, pasa. Las casas se colocan con su esquina en la rejilla de chunks (origen del chunk + 3..=5), tamaño 5×5 a 7×7, alineadas a la altura del terreno en su centro con cimientos de `COBBLE` hasta el suelo.
- [ ] **Step 5: Commit** `feat(world): veredas con casas encaladas, colmenas y baúles con botín`

### Task 11: Cliente: dibujar criaturas, golpear y aplicar eventos

**Files:**
- Create: `crates/survivalforest-client/src/mobs_view.rs`
- Modify: `crates/survivalforest-client/src/survival.rs` (recurso `MobsRes(Mobs)`, `FiresRes(Fires)`, `WeatherRes(Weather)`, sistema `life_step` en `FixedUpdate` tras `survival_step`), `interact.rs` (golpear y alimentar), `session.rs` (cargar y guardar), `main.rs` (registro de sistemas)

**Interfaces:**
- Consumes: Tasks 3–10.
- Produces: `mobs_view::sync_mobs` (Update), `survival::life_step` (FixedUpdate). Los eventos se aplican así: `AttackPlayer` → `Vitals::damage` + destello + empuje del jugador; `Died` → `scatter` de drops y orbe de xp; `Sound` → mensaje `PlaySound` (Task 13); ediciones de fuego → `streaming::set_block`.

- [ ] **Step 1: Prueba de lógica pura** en `mobs_view.rs`: `fn pose(def: &MobDef, state: MobState, speed: f32, t: f32, hurt: f32, dying: f32) -> Vec<Transform>`: con `speed=0` las patas no rotan; con `speed>0` las patas delanteras y traseras van en contrafase; `dying=1` tumba el cuerpo 90°.
- [ ] **Step 2–4:** falla, implementar, pasa. Malla de cajas por parte con colores de datos y rasgos pintados (ojos, manchas, anteojos del oso) en una textura pequeña por especie generada al arrancar. Más allá de 48 bloques no se anima.
- [ ] **Step 5: Comprobar** `cargo build -p survivalforest-client` y `xvfb-run -a ./target/debug/survivalforest --smoke 40` deja `smoke.png` sin pánico.
- [ ] **Step 6: Commit** `feat(client): criaturas dibujadas y animadas; golpear, alimentar y botín`

### Task 12: Cliente: lluvia, nieve, rayos y niebla

**Files:**
- Create: `crates/survivalforest-client/src/weather_view.rs`
- Modify: `crates/survivalforest-client/src/sky.rs` (oscurecer cielo y bajar el sol con `Weather::darkness`), `render.rs` (`fog_range` acepta un factor de niebla)

**Interfaces:**
- Produces: `weather_view::{spawn_weather, update_weather}`; `pub fn mountain_fog(biome_key: &str, y: f64, day_fraction: f32) -> f32 /*0..1*/`.

- [ ] **Step 1: Pruebas puras** de `mountain_fog`: bosque de niebla > 0,5 siempre; montaña cafetera a y=200 al amanecer > 0,5; desierto rojo al mediodía 0.
- [ ] **Step 2–4:** falla, implementar, pasa. Partículas: 1 500 gotas o copos reciclados en un cilindro de 24 bloques alrededor de la cámara, solo donde hay cielo abierto. Rayo: destello del cielo 0,2 s y un segmento quebrado brillante.
- [ ] **Step 5: Commit** `feat(client): lluvia, nieve, tormentas con rayos y niebla de montaña`

### Task 13: Sonido sintetizado y volumen

**Files:**
- Create: `crates/survivalforest-client/src/audio.rs`
- Modify: `crates/survivalforest-client/src/settings.rs` (`volume: f32` con default 0,8), `menu.rs` (control de volumen en Ajustes)

**Interfaces:**
- Produces: mensaje `PlaySound { what: Sfx, pos: Option<DVec3> }`; `pub enum Sfx { Call(MobKind), MobHurt(MobKind), MobDeath(MobKind), PlayerHurt, Thunder, Fire }`; bucles de lluvia y viento según `Weather`; `pub fn synth(spec: &SynthSpec, rate: u32) -> Vec<i16>`; `pub fn wav(samples: &[i16], rate: u32) -> Vec<u8>`.

- [ ] **Step 1: Pruebas puras:** `wav` produce cabecera RIFF válida y longitud correcta; `synth` de una llamada dura lo especificado y no satura (|muestra| ≤ 32767 sin recorte en más del 1 %); dos especies tienen sonidos distintos.
- [ ] **Step 2–4:** falla, implementar, pasa. Volumen por distancia lineal hasta 32 bloques. El trueno llega con retardo de distancia/340 s.
- [ ] **Step 5: Commit** `feat(client): sonidos sintetizados de criaturas y clima, con volumen`

### Task 14: Depuración, guion de prueba, versión y entrega

**Files:**
- Modify: `crates/survivalforest-client/src/hud.rs` (F3: criaturas cargadas por categoría, clima), `main.rs` (`--script etapa3`: aparecer en campo, criaturas cerca, golpear una, forzar tormenta, rayo, ir a la vereda más cercana; captura de cada paso con `CAPTURA=dir`), teclas de depuración solo con F3 abierto: **F7** cambia el clima
- Modify: `Cargo.toml` (versión `0.3.0`), `README.md` (estado: etapa 3 de 5; sección «Qué hay en la etapa 3»)
- Create: `crates/survivalforest-sim/tests/partida_etapa3.rs`

- [ ] **Step 1: Prueba de integración** `partida_etapa3`: mundo generado con semilla fija; aparecen pacíficas al día; se alimentan dos vacas y nace una cría; se mata una vaca con machete y se asa la carne en el horno; de noche aparece un hostil y ataca; una tormenta lanza un rayo que prende fuego sobre un árbol; se encuentra una vereda y su baúl tiene botín; guardar y cargar conserva las vacas.
- [ ] **Step 2: Pasa toda la suite** `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
- [ ] **Step 3: Humo y capturas** `xvfb-run -a -s "-screen 0 1280x720x24" ./target/debug/survivalforest --smoke 40` y el guion `etapa3`; revisar las capturas.
- [ ] **Step 4: Commit, push, PR a `main`, esperar CI verde y fusionar** (permiso del dueño del 2026-12-18).

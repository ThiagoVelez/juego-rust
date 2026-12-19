//! Supervivencia en el cliente: estado del jugador (inventario, vida, experiencia), objetos
//! y bloques con contenido del mundo, y el paso de simulación de cada tick.

use bevy::math::DVec3;
use bevy::prelude::*;
use std::collections::HashSet;
use survivalforest_core::GameMode;
use survivalforest_core::tuning::tuning;
use survivalforest_sim::containers::BlockEntities;
use survivalforest_sim::death::die;
use survivalforest_sim::drops::GroundItems;
use survivalforest_sim::inventory::{Inventory, ItemStack};
use survivalforest_sim::persist::SurvivalSave;
use survivalforest_sim::vitals::Vitals;
pub use survivalforest_sim::vitals::VitalsCtx;
use survivalforest_sim::xp::Experience;
use survivalforest_world::ChunkAccess;

/// Estado de supervivencia del jugador mientras juega.
#[derive(Resource, Clone, Debug, Default)]
pub struct PlayerState {
    pub inv: Inventory,
    pub vitals: Vitals,
    pub xp: Experience,
    pub crafted: HashSet<String>,
    /// Lo que lleva el cursor en las pantallas.
    pub cursor: Option<ItemStack>,
    /// Bloque que se está rompiendo y segundos acumulados.
    pub breaking: Option<(survivalforest_core::BlockPos, f32)>,
    /// Segundos comiendo (con el clic derecho mantenido).
    pub eating: Option<f32>,
    pub dead: bool,
    pub death_pos: Option<DVec3>,
    /// Segundos que quedan del destello rojo de daño.
    pub hurt_flash: f32,
    pub spawn: Option<[i32; 3]>,
}

impl PlayerState {
    pub fn from_save(s: SurvivalSave) -> Self {
        Self {
            inv: s.inventory,
            vitals: s.vitals,
            xp: s.xp,
            crafted: s.crafted.into_iter().collect(),
            spawn: s.spawn,
            ..default()
        }
    }

    pub fn to_save(&self) -> SurvivalSave {
        let mut crafted: Vec<String> = self.crafted.iter().cloned().collect();
        crafted.sort();
        SurvivalSave {
            inventory: self.inv.clone(),
            vitals: self.vitals.clone(),
            xp: self.xp.clone(),
            crafted,
            spawn: self.spawn,
            ..default()
        }
    }
}

/// Baúles, hornos y objetos en el suelo del mundo abierto, con las regiones ya leídas.
#[derive(Resource, Clone, Debug, Default)]
pub struct WorldExtras {
    pub be: BlockEntities,
    pub items: GroundItems,
    /// Criaturas del mundo abierto (las de las regiones leídas y las que aparecen).
    pub mobs: survivalforest_sim::mobs::Mobs,
    pub weather: survivalforest_sim::weather::Weather,
    pub fires: survivalforest_sim::fire::Fires,
    /// Último rayo: dónde cayó y hace cuántos segundos (para dibujarlo y sonar).
    pub last_strike: Option<(DVec3, f32)>,
    /// Segundos hasta la próxima quemadura del jugador mientras está en el fuego.
    pub burn_t: f32,
    pub loaded: HashSet<(i32, i32)>,
    /// Regiones cuyo archivo estaba dañado: no se leen ni se escriben más (hay una copia `.bak`).
    pub failed: HashSet<(i32, i32)>,
}

fn hurt(st: &mut PlayerState, dmg: f32) {
    if dmg > 0.0 {
        st.hurt_flash = 0.3;
    }
}

/// El jugador toca el suelo (o el agua): daño por caída.
pub fn land(st: &mut PlayerState, y: f64, in_water: bool, mode: GameMode) -> f32 {
    let d = st.vitals.on_ground(y, in_water, mode);
    hurt(st, d);
    d
}

/// Un tick de supervivencia: vida, hambre y aire; objetos del suelo; recoger; morir.
pub fn survival_tick(
    st: &mut PlayerState,
    ex: &mut WorldExtras,
    w: &impl ChunkAccess,
    feet: DVec3,
    ctx: VitalsCtx,
    dt: f32,
    remote: bool,
) {
    st.hurt_flash = (st.hurt_flash - dt).max(0.0);
    // En una partida ajena los objetos del suelo son del anfitrión: no se mueven ni se recogen
    // aquí (se piden con `Pickup`).
    if !remote {
        ex.items.tick(w, dt);
    }
    if st.dead {
        return;
    }
    let d = st.vitals.tick(dt, ctx);
    hurt(st, d);
    if st.vitals.is_dead() && ctx.mode == GameMode::Survival {
        st.dead = true;
        st.death_pos = Some(feet);
        st.breaking = None;
        st.eating = None;
        if let Some(c) = st.cursor.take()
            && let Some(rest) = st.inv.add(c)
        {
            ex.items.spawn(feet, rest, tuning().death_item_ttl);
        }
        die(
            &mut st.inv,
            &mut st.xp,
            &mut ex.items,
            feet + DVec3::new(0.0, 0.5, 0.0),
        );
        return;
    }
    if !remote {
        ex.items.pickup(feet, &mut st.inv, &mut st.xp);
    }
}

/// Volver a la vida con todo lleno (la posición la pone quien llama).
pub fn respawn(st: &mut PlayerState) {
    st.dead = false;
    st.vitals = Vitals::default();
    st.hurt_flash = 0.0;
}

// ---------- Sistemas de Bevy ----------

use crate::player::{MoveInput, Player, WorldPos};
use crate::streaming::{RemeshRequest, World, set_block};
use survivalforest_core::BlockPos;
use survivalforest_core::block::{FURNACE, FURNACE_LIT};
use survivalforest_sim::persist::{region_of, try_load_extras};

/// Lee del disco los baúles, hornos y objetos de las regiones cercanas que falten.
pub fn load_nearby_regions(dir: &std::path::Path, ex: &mut WorldExtras, feet: DVec3) {
    let r = region_of(BlockPos::new(
        feet.x.floor() as i32,
        0,
        feet.z.floor() as i32,
    ));
    for dz in -1..=1 {
        for dx in -1..=1 {
            let k = (r.0 + dx, r.1 + dz);
            if ex.loaded.contains(&k) || ex.failed.contains(&k) {
                continue;
            }
            match try_load_extras(dir, k) {
                Ok((be, items, mobs)) => {
                    ex.loaded.insert(k);
                    ex.be.0.extend(be.0);
                    ex.items.0.extend(items.0);
                    ex.mobs.adopt(mobs);
                }
                Err(e) => {
                    warn!(
                        "No se pudieron leer los baúles y objetos ({e}); se deja el archivo intacto"
                    );
                    ex.failed.insert(k);
                }
            }
        }
    }
}

/// Tick de 20 Hz: caídas, vida, hambre, aire, objetos, hornos y regiones.
#[allow(clippy::too_many_arguments)]
pub fn survival_step(
    time: Res<Time>,
    mut world: ResMut<World>,
    mode: Res<crate::player::Mode>,
    input: Res<MoveInput>,
    mut st: ResMut<PlayerState>,
    mut ex: ResMut<WorldExtras>,
    mut remesh: MessageWriter<RemeshRequest>,
    net: Res<crate::net_host::NetRole>,
    q: Single<(&Player, &WorldPos)>,
) {
    let dt = time.delta_secs();
    let (p, wp) = *q;
    let remote = net.is_remote();
    let mode = mode.0;
    if !p.flying && !st.dead {
        if p.on_ground || p.in_water.0 {
            land(&mut st, wp.pos.y, p.in_water.0, mode);
        } else {
            st.vitals.airborne(wp.pos.y);
        }
    }
    let ctx = VitalsCtx {
        mode,
        moving: input.dir != Vec2::ZERO,
        sprinting: input.sprint,
        jumped: p.jumped,
        head_in_water: p.in_water.1,
    };
    let dir = world.dir.clone();
    if !remote {
        load_nearby_regions(&dir, &mut ex, wp.pos);
    }
    survival_tick(&mut st, &mut ex, &*world, wp.pos, ctx, dt, remote);
    // Un horno prestado a un cliente lo simula ese cliente: el anfitrión no lo toca.
    let lent: Vec<(BlockPos, survivalforest_sim::containers::BlockEntity)> = match net.host() {
        Some(h) => ex
            .be
            .0
            .keys()
            .copied()
            .filter(|p| {
                h.locks
                    .holder(*p)
                    .is_some_and(|c| c != crate::net_host::HOST_CONN)
            })
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|p| ex.be.0.remove(&p).map(|e| (p, e)))
            .collect(),
        None => Vec::new(),
    };
    for (pos, lit) in ex.be.tick_furnaces(dt) {
        // En remoto el bloque encendido lo decide el anfitrión.
        if !remote {
            set_block(
                &mut world,
                pos,
                if lit { FURNACE_LIT } else { FURNACE },
                &mut remesh,
            );
        }
    }
    ex.be.0.extend(lent);
}

// ---------- Vida y clima ----------

use crate::audio::{PlaySound, Sfx};
use survivalforest_sim::mobs::{MobEvent, PlayerView, SoundWhat, TickCtx};
use survivalforest_sim::physics::Aabb;
use survivalforest_sim::weather::strike_point;

/// Luz para las criaturas: la de los bloques o la del cielo según la hora y el clima.
pub fn light_for_mobs(w: &impl ChunkAccess, p: BlockPos, night: f32, dark: f32) -> u8 {
    let Some(c) = w.column(p.chunk()) else {
        return 0;
    };
    if !p.in_height() {
        return 15;
    }
    let l = p.local();
    let day = (1.0 - night).min(1.0 - dark).clamp(0.0, 1.0);
    let sky = (c.sky(l) as f32 * day).round() as u8;
    sky.max(c.block_light(l))
}

/// Aplica lo que pasó a las criaturas: daño al jugador, botín y sonidos.
pub fn apply_mob_events(
    events: Vec<MobEvent>,
    st: &mut PlayerState,
    ex: &mut WorldExtras,
    mode: GameMode,
    player_vel: &mut DVec3,
    feet: DVec3,
    sounds: &mut Vec<PlaySound>,
) {
    let t = tuning();
    for e in events {
        match e {
            MobEvent::AttackPlayer { damage, from, .. } => {
                let d = st.vitals.damage(damage, mode);
                hurt(st, d);
                if d > 0.0 {
                    let away =
                        DVec3::new(feet.x - from.x, 0.0, feet.z - from.z).normalize_or_zero();
                    *player_vel += away * t.knockback * 12.0 + DVec3::Y * 4.0;
                    sounds.push(PlaySound {
                        what: Sfx::PlayerHurt,
                        pos: None,
                    });
                }
            }
            MobEvent::Died { pos, drops, xp, .. } => {
                let at = pos + DVec3::new(0.0, 0.5, 0.0);
                survivalforest_sim::drops::scatter(&mut ex.items, at, drops, t.ground_item_ttl);
                if xp > 0.0 {
                    ex.items.spawn_orb(at, xp, t.ground_item_ttl);
                }
            }
            MobEvent::Sound { kind, pos, what } => sounds.push(PlaySound {
                what: match what {
                    SoundWhat::Call => Sfx::Call(kind),
                    SoundWhat::Hurt => Sfx::MobHurt(kind),
                    SoundWhat::Death => Sfx::MobDeath(kind),
                },
                pos: Some(pos),
            }),
            MobEvent::Hurt { .. } | MobEvent::Born { .. } => {}
        }
    }
}

/// Tick de 20 Hz de la vida del mundo: clima y rayos, fuego, criaturas.
#[allow(clippy::too_many_arguments)]
pub fn life_step(
    time: Res<Time>,
    gt: Res<crate::sky::GameTime>,
    mode: Res<crate::player::Mode>,
    mut world: ResMut<World>,
    mut st: ResMut<PlayerState>,
    mut ex: ResMut<WorldExtras>,
    mut remesh: MessageWriter<RemeshRequest>,
    mut sound_out: MessageWriter<PlaySound>,
    mut net: ResMut<crate::net_host::NetRole>,
    q: Single<(&mut Player, &WorldPos)>,
) {
    let dt = time.delta_secs();
    let (mut p, wp) = q.into_inner();
    let mut host = net.host_mut();
    let feet = wp.pos;
    let mode = mode.0;
    let ex = &mut *ex;
    let mut sounds = Vec::new();

    // Clima y rayos.
    if let Some((_, age)) = ex.last_strike.as_mut() {
        *age += dt;
    }
    if ex.weather.tick(dt) {
        let around = BlockPos::new(
            feet.x.floor() as i32,
            feet.y.floor() as i32,
            feet.z.floor() as i32,
        );
        let at = strike_point(&*world, around, ex.weather.rng());
        if let Some(at) = at {
            let pos = DVec3::new(at.x as f64 + 0.5, at.y as f64, at.z as f64 + 0.5);
            ex.last_strike = Some((pos, 0.0));
            sounds.push(PlaySound {
                what: Sfx::Thunder,
                pos: Some(pos),
            });
            if let Some(edit) = ex.fires.ignite(&*world, at) {
                set_block(&mut world, edit.0, edit.1, &mut remesh);
                sounds.push(PlaySound {
                    what: Sfx::Fire,
                    pos: Some(pos),
                });
            }
            let ev = ex.mobs.strike(pos);
            apply_mob_events(ev, &mut st, ex, mode, &mut p.vel, feet, &mut sounds);
            if pos.distance(feet) < 3.0 {
                let d = st.vitals.damage(tuning().lightning_damage, mode);
                hurt(&mut st, d);
            }
            if let Some(h) = host.as_deref_mut() {
                for r in h.remotes.values().filter(|r| r.pos.distance(pos) < 3.0) {
                    h.hurts.push((r.id, tuning().lightning_damage, pos));
                }
            }
        }
    }

    // Fuego.
    let raining = ex.weather.raining();
    for (pos, b) in ex.fires.tick(&*world, raining, dt) {
        if b == survivalforest_core::block::FIRE {
            let at = DVec3::new(pos.x as f64 + 0.5, pos.y as f64, pos.z as f64 + 0.5);
            sounds.push(PlaySound {
                what: Sfx::Fire,
                pos: Some(at),
            });
        }
        set_block(&mut world, pos, b, &mut remesh);
    }
    if ex.fires.burning_at(&Aabb::player(feet)) && !st.dead {
        ex.burn_t -= dt;
        if ex.burn_t <= 0.0 {
            ex.burn_t = 1.0;
            let d = st.vitals.damage(tuning().fire_damage_per_sec, mode);
            hurt(&mut st, d);
        }
    } else {
        ex.burn_t = 0.0;
    }

    // Criaturas.
    let night = gt.time.night();
    let dark = ex.weather.darkness();
    let mut players = vec![PlayerView {
        id: 0,
        feet,
        mode,
        held: st.inv.held().map(|h| h.item),
        alive: !st.dead,
    }];
    if let Some(h) = host.as_deref() {
        players.extend(h.views());
    }
    let w = &*world;
    let light = |b: BlockPos| light_for_mobs(w, b, night, dark);
    let gen_ = w.gen_.clone();
    let biome = move |x: i32, z: i32| gen_.biome_at(x, z).key();
    let ctx = TickCtx {
        w,
        players: &players,
        night,
        sky: ex.weather.sky,
        dt,
        light_at: &light,
        biome_at: &biome,
        fires: &ex.fires,
    };
    let ev = ex.mobs.tick(&ctx);
    let (ev, remote) = crate::net_host::split_remote_attacks(ev);
    if let Some(h) = host {
        h.hurts.extend(remote);
    }
    apply_mob_events(ev, &mut st, ex, mode, &mut p.vel, feet, &mut sounds);
    for s in sounds {
        sound_out.write(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use survivalforest_core::block::STONE;
    use survivalforest_core::item::item_by_key;
    use survivalforest_core::{BlockPos, ChunkPos, GameMode};
    use survivalforest_sim::inventory::ItemStack;
    use survivalforest_world::ChunkColumn;

    fn flat() -> HashMap<ChunkPos, ChunkColumn> {
        let mut c = ChunkColumn::new(ChunkPos::new(0, 0));
        for x in 0..16 {
            for z in 0..16 {
                c.set(BlockPos::new(x, 60, z).local(), STONE);
            }
        }
        HashMap::from([(c.pos, c)])
    }

    fn ctx(mode: GameMode) -> VitalsCtx {
        VitalsCtx {
            mode,
            moving: true,
            sprinting: true,
            jumped: false,
            head_in_water: false,
        }
    }

    #[test]
    fn survival_tick_drains_hunger_and_picks_up() {
        let w = flat();
        let mut st = PlayerState::default();
        st.vitals.saturation = 0.0;
        let mut ex = WorldExtras::default();
        ex.items.spawn(
            DVec3::new(5.5, 61.0, 6.0),
            ItemStack::new(item_by_key("coal").unwrap(), 2),
            300.0,
        );
        let feet = DVec3::new(5.5, 61.0, 5.5);
        for _ in 0..(20 * 200) {
            survival_tick(
                &mut st,
                &mut ex,
                &w,
                feet,
                ctx(GameMode::Survival),
                0.05,
                false,
            );
        }
        assert!(st.vitals.hunger < 20.0);
        assert_eq!(st.inv.slots.count(item_by_key("coal").unwrap()), 2);
        assert!(ex.items.0.is_empty());
    }

    #[test]
    fn remote_tick_leaves_items_to_host() {
        let w = flat();
        let mut st = PlayerState::default();
        let mut ex = WorldExtras::default();
        ex.items.spawn(
            DVec3::new(5.5, 61.0, 5.5),
            ItemStack::new(item_by_key("coal").unwrap(), 2),
            300.0,
        );
        let feet = DVec3::new(5.5, 61.0, 5.5);
        for _ in 0..100 {
            survival_tick(
                &mut st,
                &mut ex,
                &w,
                feet,
                ctx(GameMode::Survival),
                0.05,
                true,
            );
        }
        assert_eq!(
            ex.items.0.len(),
            1,
            "no se recoge aquí: se pide al anfitrión"
        );
        assert!(st.inv.slots.is_empty());
    }

    #[test]
    fn death_drops_inventory_once() {
        let w = flat();
        let mut st = PlayerState::default();
        st.inv.slots.0[0] = Some(ItemStack::new(item_by_key("coal").unwrap(), 5));
        st.vitals.health = 0.5;
        st.vitals.hunger = 0.0;
        st.vitals.airborne(80.0);
        let mut ex = WorldExtras::default();
        let feet = DVec3::new(5.5, 61.0, 5.5);
        let dmg = land(&mut st, feet.y, false, GameMode::Survival);
        assert!(dmg > 0.0);
        survival_tick(
            &mut st,
            &mut ex,
            &w,
            feet,
            ctx(GameMode::Survival),
            0.05,
            false,
        );
        assert!(st.dead);
        assert_eq!(st.death_pos, Some(feet));
        assert!(st.inv.slots.is_empty());
        let n = ex.items.0.len();
        survival_tick(
            &mut st,
            &mut ex,
            &w,
            feet,
            ctx(GameMode::Survival),
            0.05,
            false,
        );
        assert_eq!(
            ex.items.0.len(),
            n,
            "no recoge ni vuelve a morir estando muerto"
        );
        respawn(&mut st);
        assert!(!st.dead && st.vitals.health == 20.0 && st.vitals.hunger == 20.0);
    }

    #[test]
    fn creative_ignores_damage() {
        let w = flat();
        let mut st = PlayerState::default();
        st.vitals.airborne(200.0);
        assert_eq!(land(&mut st, 61.0, false, GameMode::Creative), 0.0);
        let mut ex = WorldExtras::default();
        for _ in 0..100 {
            survival_tick(
                &mut st,
                &mut ex,
                &w,
                DVec3::new(1.0, 61.0, 1.0),
                ctx(GameMode::Creative),
                0.05,
                false,
            );
        }
        assert_eq!(st.vitals.health, 20.0);
    }

    #[test]
    fn save_and_restore_state() {
        let mut st = PlayerState::default();
        st.inv.slots.0[2] = Some(ItemStack::new(item_by_key("stick").unwrap(), 9));
        st.crafted.insert("planks".into());
        st.spawn = Some([1, 2, 3]);
        let back = PlayerState::from_save(st.to_save());
        assert_eq!(back.inv, st.inv);
        assert_eq!(back.crafted, st.crafted);
        assert_eq!(back.spawn, st.spawn);
    }
}

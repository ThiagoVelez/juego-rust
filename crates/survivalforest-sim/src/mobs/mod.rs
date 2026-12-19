//! Criaturas: estado, física por especie, deambular y eventos para el cliente.
//! Todo es determinista con la semilla: el cliente solo dibuja lo que hay en `Mobs::list`.

pub mod ai;
pub mod body;
pub mod combat;
pub mod path;
pub mod spawn;

use crate::fire::Fires;
use crate::inventory::ItemStack;
use crate::physics::Aabb;
use crate::rng::SimRng;
use crate::weather::Sky;
use glam::DVec3;
use serde::{Deserialize, Serialize};
use survivalforest_core::BlockPos;
use survivalforest_core::item::ItemId;
use survivalforest_core::mob::{MobDef, MobKind, mob_kind};
use survivalforest_core::mode::GameMode;
use survivalforest_world::ChunkAccess;

pub type MobId = u32;

/// Lo que está haciendo; el cliente lo usa para animar.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MobState {
    #[default]
    Idle,
    Wander,
    Flee,
    Follow,
    Mate,
    Chase,
    Attack,
    Eat,
}

/// Memoria de la IA. No se guarda: al cargar, la criatura vuelve a decidir.
#[derive(Clone, Debug, Default)]
pub struct AiMemory {
    /// Segundos hasta la próxima decisión de deambular.
    pub timer: f32,
    /// Dirección horizontal (unitaria o cero) al deambular.
    pub dir: DVec3,
    /// Altura sobre el suelo que buscan las voladoras.
    pub fly_h: f32,
    /// Segundos hasta el próximo sonido.
    pub call_t: f32,
    pub path: Vec<BlockPos>,
    pub path_t: f32,
    pub target: Option<u32>,
    pub attack_cd: f32,
    pub flee_from: Option<DVec3>,
    pub flee_t: f32,
    pub mate: Option<MobId>,
    /// Trepadoras: pegada a una pared, subiendo.
    pub climbing: bool,
    /// Voladoras: altura a la que ir en lugar de la de crucero.
    pub fly_to: Option<f64>,
    /// Empuje de un golpe (velocidad horizontal que se apaga sola).
    pub knock: DVec3,
    /// Segundos hasta la próxima quemadura mientras está en el fuego.
    pub burn_t: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mob {
    pub id: MobId,
    pub kind: MobKind,
    pub pos: DVec3,
    pub vel: DVec3,
    pub yaw: f32,
    pub health: f32,
    /// Segundos de vida; negativo mientras es cría.
    pub age: f32,
    pub state: MobState,
    #[serde(skip)]
    pub ai: AiMemory,
    pub love: f32,
    pub breed_cd: f32,
    pub angry_at: Option<u32>,
    pub hurt_t: f32,
    pub dying: f32,
    pub on_ground: bool,
}

impl Mob {
    pub fn def(&self) -> &'static MobDef {
        mob_kind(self.kind)
    }
    pub fn baby(&self) -> bool {
        self.age < 0.0
    }
    fn scale(&self) -> f64 {
        if self.baby() { 0.5 } else { 1.0 }
    }
    /// Ancho de la caja: el lado mayor del cuerpo, sin pasar de 0,95 para caber por un hueco.
    pub fn width(&self) -> f64 {
        let s = self.def().size;
        (s[0].max(s[2]) as f64 * self.scale()).min(0.95)
    }
    pub fn height(&self) -> f64 {
        self.def().size[1] as f64 * self.scale()
    }
    pub fn aabb(&self) -> Aabb {
        Aabb::sized(self.pos, self.width(), self.height())
    }
    pub fn eye(&self) -> DVec3 {
        self.pos + DVec3::Y * (self.def().eye as f64 * self.scale())
    }
}

/// Un jugador tal como lo ven las criaturas.
#[derive(Clone, Debug)]
pub struct PlayerView {
    pub id: u32,
    pub feet: DVec3,
    pub mode: GameMode,
    pub held: Option<ItemId>,
    pub alive: bool,
}

/// Lo que una criatura necesita saber del mundo en un tick.
pub struct TickCtx<'a, W: ChunkAccess> {
    pub w: &'a W,
    pub players: &'a [PlayerView],
    /// 0 = día pleno, 1 = noche cerrada.
    pub night: f32,
    pub sky: Sky,
    pub dt: f32,
    pub light_at: &'a dyn Fn(BlockPos) -> u8,
    /// Clave del bioma en (x, z).
    pub biome_at: &'a dyn Fn(i32, i32) -> &'static str,
    pub fires: &'a Fires,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SoundWhat {
    Call,
    Hurt,
    Death,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MobEvent {
    Hurt {
        id: MobId,
        pos: DVec3,
    },
    Died {
        id: MobId,
        kind: MobKind,
        pos: DVec3,
        drops: Vec<ItemStack>,
        xp: f32,
    },
    AttackPlayer {
        player: u32,
        damage: f32,
        from: DVec3,
    },
    Sound {
        kind: MobKind,
        pos: DVec3,
        what: SoundWhat,
    },
    Born {
        id: MobId,
    },
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Mobs {
    pub list: Vec<Mob>,
    next_id: MobId,
    rng: SimRng,
    /// Segundos desde la última ronda de aparición.
    #[serde(default)]
    spawn_t: f32,
}

impl Mobs {
    pub fn new(seed: u64) -> Self {
        Mobs {
            list: Vec::new(),
            next_id: 1,
            rng: SimRng::new(seed ^ 0x0B5E_55ED),
            spawn_t: 0.0,
        }
    }

    pub fn spawn(&mut self, kind: MobKind, pos: DVec3, baby: bool) -> MobId {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let def = mob_kind(kind);
        let age = if baby {
            -survivalforest_core::tuning::tuning().grow_secs
        } else {
            0.0
        };
        let ai = AiMemory {
            fly_h: self.rng.range(3.0, 8.0),
            call_t: def.call_every * self.rng.range(0.3, 1.5),
            timer: self.rng.range(0.5, 3.0),
            ..Default::default()
        };
        self.list.push(Mob {
            id,
            kind,
            pos,
            vel: DVec3::ZERO,
            yaw: self.rng.range(0.0, std::f32::consts::TAU),
            health: def.health,
            age,
            state: MobState::Idle,
            ai,
            love: 0.0,
            breed_cd: 0.0,
            angry_at: None,
            hurt_t: 0.0,
            dying: 0.0,
            on_ground: false,
        });
        id
    }

    /// Añade criaturas leídas del disco con ids nuevos (los guardados pueden repetirse).
    pub fn adopt(&mut self, list: Vec<Mob>) {
        for mut m in list {
            m.id = self.next_id.max(1);
            self.next_id = m.id + 1;
            self.list.push(m);
        }
    }

    pub fn get(&self, id: MobId) -> Option<&Mob> {
        self.list.iter().find(|m| m.id == id)
    }

    pub fn get_mut(&mut self, id: MobId) -> Option<&mut Mob> {
        self.list.iter_mut().find(|m| m.id == id)
    }

    /// Avanza un tick: decide, mueve y devuelve lo que pasó.
    pub fn tick<W: ChunkAccess>(&mut self, c: &TickCtx<W>) -> Vec<MobEvent> {
        let mut events = Vec::new();
        let dt = c.dt;
        self.spawn_t += dt;
        if self.spawn_t >= 1.0 {
            self.spawn_t = 0.0;
            self.spawn_tick(c);
            self.despawn_far(c.players);
        }
        for i in 0..self.list.len() {
            let loaded =
                c.w.column(body::block_of(self.list[i].pos).chunk())
                    .is_some();
            if !loaded {
                continue;
            }
            if self.fades(i, c.night, c.sky) {
                let m = &mut self.list[i];
                m.dying = 1.0;
                events.push(MobEvent::Died {
                    id: m.id,
                    kind: m.kind,
                    pos: m.pos,
                    drops: Vec::new(),
                    xp: 0.0,
                });
                continue;
            }
            let wish = self.think(i, c, &mut events);
            let m = &mut self.list[i];
            let wish = wish + m.ai.knock;
            m.ai.knock *= (1.0 - 8.0 * dt as f64).max(0.0);
            body::step(c.w, m, wish, dt as f64);
            if c.fires.burning_at(&m.aabb()) {
                m.ai.burn_t -= dt;
                if m.ai.burn_t <= 0.0 {
                    m.ai.burn_t = 1.0;
                    let dmg = survivalforest_core::tuning::tuning().fire_damage_per_sec;
                    events.extend(self.hurt_index(i, dmg));
                }
            } else {
                m.ai.burn_t = 0.0;
            }
            let m = &mut self.list[i];
            if m.dying >= 1.0 {
                continue;
            }
            m.age += dt;
            m.hurt_t = (m.hurt_t - dt).max(0.0);
            m.breed_cd = (m.breed_cd - dt).max(0.0);
            m.ai.call_t -= dt;
            let every = m.def().call_every;
            if every > 0.0 && m.ai.call_t <= 0.0 {
                m.ai.call_t = every * self.rng.range(0.6, 1.4);
                events.push(MobEvent::Sound {
                    kind: m.kind,
                    pos: m.pos,
                    what: SoundWhat::Call,
                });
            }
        }
        self.list.retain(|m| m.dying < 1.0);
        events
    }

    /// Las criaturas voladoras hostiles (fantasmas) se desvanecen de día, salvo en tormenta.
    fn fades(&self, i: usize, night: f32, sky: Sky) -> bool {
        let d = self.list[i].def();
        d.category == survivalforest_core::mob::Category::Hostile
            && d.movement == survivalforest_core::mob::Movement::Fly
            && night < 0.25
            && sky != Sky::Storm
    }

    /// Deambular: a ratos quieta, a ratos caminando hacia un rumbo al azar.
    pub(super) fn wander(&mut self, i: usize, dt: f32) -> DVec3 {
        let m = &mut self.list[i];
        m.ai.timer -= dt;
        if m.ai.timer <= 0.0 {
            if m.state != MobState::Wander && self.rng.chance(0.6) {
                let a = self.rng.range(0.0, std::f32::consts::TAU) as f64;
                m.ai.dir = DVec3::new(a.sin(), 0.0, a.cos());
                m.state = MobState::Wander;
                m.ai.timer = self.rng.range(2.0, 5.0);
            } else {
                m.ai.dir = DVec3::ZERO;
                m.state = MobState::Idle;
                m.ai.timer = self.rng.range(2.0, 6.0);
            }
        }
        m.ai.dir * m.def().speed as f64
    }
}

#[cfg(test)]
mod ai_tests;
#[cfg(test)]
mod combat_tests;
#[cfg(test)]
mod spawn_tests;
#[cfg(test)]
mod tests;

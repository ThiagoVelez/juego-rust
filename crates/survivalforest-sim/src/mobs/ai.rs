//! IA de las criaturas: huir, seguir comida, criar, perseguir, atacar y enfadarse.

use super::body::block_of;
use super::path::find_path;
use super::{MobEvent, MobId, MobState, Mobs, PlayerView, TickCtx};
use glam::DVec3;
use survivalforest_core::item::{ItemId, item};
use survivalforest_core::mob::{Category, MobKind, Movement};
use survivalforest_core::mode::GameMode;
use survivalforest_core::tuning::tuning;
use survivalforest_world::ChunkAccess;

const MAX_NODES: usize = 400;
const LOVE_SECS: f32 = 30.0;
const FLEE_SECS: f32 = 5.0;
const MATE_RADIUS: f64 = 10.0;

fn hdist(a: DVec3, b: DVec3) -> f64 {
    DVec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

fn toward(from: DVec3, to: DVec3) -> DVec3 {
    let d = DVec3::new(to.x - from.x, 0.0, to.z - from.z);
    if d.length_squared() < 1e-6 {
        DVec3::ZERO
    } else {
        d.normalize()
    }
}

/// Un jugador al que se puede atacar: vivo y en supervivencia.
fn attackable(p: &PlayerView) -> bool {
    p.alive && p.mode == GameMode::Survival
}

impl Mobs {
    /// Asusta a la criatura: huye de `from` unos segundos.
    pub fn scare(&mut self, id: MobId, from: DVec3) {
        if let Some(m) = self.get_mut(id) {
            m.ai.flee_from = Some(from);
            m.ai.flee_t = FLEE_SECS;
        }
    }

    /// Le da de comer `item`. Devuelve true si lo comió (quien llama gasta uno).
    /// Un adulto sin enfriamiento entra en celo; una cría crece un poco.
    pub fn feed(&mut self, id: MobId, it: ItemId) -> bool {
        let Some(m) = self.get_mut(id) else {
            return false;
        };
        let def = m.def();
        if !def.food.iter().any(|f| *f == item(it).key) {
            return false;
        }
        if m.baby() {
            m.age = (m.age + tuning().grow_secs * 0.1).min(0.0);
            return true;
        }
        if !def.breeds || m.breed_cd > 0.0 || m.love > 0.0 {
            return false;
        }
        m.love = LOVE_SECS;
        true
    }

    /// Enfada contra `player` a todas las criaturas de `kind` a menos de `radius` de `at`.
    pub fn anger_group(&mut self, at: DVec3, kind: MobKind, player: u32, radius: f64) {
        for m in &mut self.list {
            if m.kind == kind && m.pos.distance(at) <= radius {
                m.angry_at = Some(player);
            }
        }
    }

    /// Decide qué quiere hacer la criatura `i` y devuelve la velocidad horizontal deseada.
    pub(super) fn think<W: ChunkAccess>(
        &mut self,
        i: usize,
        c: &TickCtx<W>,
        ev: &mut Vec<MobEvent>,
    ) -> DVec3 {
        let dt = c.dt;
        let m = &mut self.list[i];
        let def = m.def();
        m.ai.attack_cd = (m.ai.attack_cd - dt).max(0.0);
        m.ai.flee_t = (m.ai.flee_t - dt).max(0.0);
        m.love = (m.love - dt).max(0.0);
        m.ai.fly_to = None;

        // Objetivo: hostiles al jugador más cercano que vean; neutrales a quien las enfadó.
        let pos = m.pos;
        let target = match def.category {
            Category::Hostile => {
                let sight = if def.key == "espanto" {
                    def.sight * 0.5
                } else {
                    def.sight
                } as f64;
                c.players
                    .iter()
                    .filter(|p| attackable(p) && p.feet.distance(pos) <= sight)
                    .min_by(|a, b| a.feet.distance(pos).total_cmp(&b.feet.distance(pos)))
            }
            Category::Neutral => {
                if m.angry_at.is_none() && def.key == "jaguar" && c.night > 0.5 {
                    m.angry_at = c
                        .players
                        .iter()
                        .find(|p| attackable(p) && p.feet.distance(pos) < 3.0)
                        .map(|p| p.id);
                }
                let sight = def.sight as f64 * 2.0;
                c.players.iter().find(|p| {
                    Some(p.id) == m.angry_at && attackable(p) && p.feet.distance(pos) <= sight
                })
            }
            Category::Passive => None,
        };

        if let (Some(p), Some(atk)) = (target, def.attack.as_ref()) {
            let center = pos + DVec3::Y * (m.height() * 0.5);
            let pc = p.feet + DVec3::Y * 0.9;
            let reach = atk.reach as f64 + m.width() * 0.5;
            m.ai.target = Some(p.id);
            if center.distance(pc) <= reach {
                m.state = MobState::Attack;
                if m.ai.attack_cd <= 0.0 {
                    m.ai.attack_cd = atk.cooldown;
                    ev.push(MobEvent::AttackPlayer {
                        player: p.id,
                        damage: atk.damage,
                        from: pos,
                    });
                }
                if def.movement == Movement::Fly {
                    m.ai.fly_to = Some(p.feet.y + 0.6);
                }
                return DVec3::ZERO;
            }
            m.state = MobState::Chase;
            if def.movement == Movement::Fly {
                m.ai.fly_to = Some(p.feet.y + 0.6);
            }
            let dir = self.steer(i, c, p.feet);
            return dir * self.list[i].def().run_speed as f64;
        }
        m.ai.target = None;

        if m.ai.flee_t > 0.0 {
            m.state = MobState::Flee;
            let from = m.ai.flee_from.unwrap_or(pos);
            let mut away = toward(from, pos);
            if away == DVec3::ZERO {
                away = DVec3::new(m.yaw.sin() as f64, 0.0, m.yaw.cos() as f64);
            }
            return away * def.run_speed as f64;
        }

        if m.love > 0.0 && !m.baby() && def.breeds {
            let kind = m.kind;
            let partner = self
                .list
                .iter()
                .enumerate()
                .filter(|(j, o)| {
                    *j != i
                        && o.kind == kind
                        && o.love > 0.0
                        && !o.baby()
                        && o.pos.distance(pos) <= MATE_RADIUS
                })
                .min_by(|a, b| a.1.pos.distance(pos).total_cmp(&b.1.pos.distance(pos)))
                .map(|(j, o)| (j, o.pos));
            if let Some((j, ppos)) = partner {
                if hdist(pos, ppos) < 1.5 {
                    let cd = tuning().breed_cooldown;
                    for k in [i, j] {
                        self.list[k].love = 0.0;
                        self.list[k].breed_cd = cd;
                        self.list[k].state = MobState::Idle;
                    }
                    let id = self.spawn(kind, (pos + ppos) * 0.5, true);
                    ev.push(MobEvent::Born { id });
                    return DVec3::ZERO;
                }
                self.list[i].state = MobState::Mate;
                return toward(pos, ppos) * def.speed as f64;
            }
        }

        if def.category != Category::Hostile && !def.food.is_empty() {
            let sight = def.sight as f64;
            let lure = c
                .players
                .iter()
                .filter(|p| {
                    p.alive
                        && p.held
                            .is_some_and(|h| def.food.iter().any(|f| *f == item(h).key))
                        && p.feet.distance(pos) <= sight
                })
                .min_by(|a, b| a.feet.distance(pos).total_cmp(&b.feet.distance(pos)))
                .map(|p| p.feet);
            if let Some(feet) = lure {
                self.list[i].state = MobState::Follow;
                if hdist(pos, feet) <= 2.5 {
                    let m = &mut self.list[i];
                    let d = toward(pos, feet);
                    if d != DVec3::ZERO {
                        m.yaw = d.x.atan2(d.z) as f32;
                    }
                    return DVec3::ZERO;
                }
                let dir = self.steer(i, c, feet);
                return dir * def.speed as f64 * 1.2;
            }
        }

        if def.key == "espanto" {
            self.list[i].state = MobState::Idle;
            return DVec3::ZERO;
        }
        self.wander(i, dt)
    }

    /// Rumbo hacia `goal`: por el camino A* (recalculado como mucho cada segundo) o en línea
    /// recta si no hay camino o la criatura no anda.
    fn steer<W: ChunkAccess>(&mut self, i: usize, c: &TickCtx<W>, goal: DVec3) -> DVec3 {
        let m = &mut self.list[i];
        let walks = matches!(m.def().movement, Movement::Walk | Movement::Climb);
        if !walks {
            return toward(m.pos, goal);
        }
        m.ai.path_t -= c.dt;
        if m.ai.path_t <= 0.0 {
            m.ai.path_t = 1.0;
            let h = m.height().ceil() as i32;
            m.ai.path =
                find_path(c.w, block_of(m.pos), block_of(goal), h, MAX_NODES).unwrap_or_default();
        }
        while let Some(next) = m.ai.path.first() {
            let center = DVec3::new(next.x as f64 + 0.5, next.y as f64, next.z as f64 + 0.5);
            if hdist(m.pos, center) < 0.45 {
                m.ai.path.remove(0);
            } else {
                return toward(m.pos, center);
            }
        }
        toward(m.pos, goal)
    }
}

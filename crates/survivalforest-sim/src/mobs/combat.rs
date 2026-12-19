//! Golpear criaturas, empuje, muerte con botín, daño por fuego y rayos.

use super::{MobEvent, MobId, Mobs, SoundWhat};
use crate::inventory::{Inventory, ItemStack};
use glam::DVec3;
use survivalforest_core::item::{ToolClass, item, item_by_key};
use survivalforest_core::mob::Category;
use survivalforest_core::tuning::tuning;

/// Radio en que un rayo hiere a las criaturas.
const STRIKE_RADIUS: f64 = 3.0;
/// Radio en que las abejas acuden al golpe de una de ellas.
const SWARM_RADIUS: f64 = 12.0;

/// Distancia por el rayo hasta la caja, o `None` si no la toca dentro de `reach`.
fn ray_box(eye: DVec3, dir: DVec3, reach: f64, min: DVec3, max: DVec3) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, reach);
    for a in 0..3 {
        if dir[a].abs() < 1e-12 {
            if eye[a] < min[a] || eye[a] > max[a] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / dir[a];
        let (mut n, mut f) = ((min[a] - eye[a]) * inv, (max[a] - eye[a]) * inv);
        if n > f {
            std::mem::swap(&mut n, &mut f);
        }
        t0 = t0.max(n);
        t1 = t1.min(f);
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

/// Con qué se queda el golpe: la criatura solo si está más cerca que el bloque mirado.
pub fn pick_target(mob_hit: Option<(MobId, f64)>, block_hit_dist: Option<f64>) -> Option<MobId> {
    let (id, d) = mob_hit?;
    match block_hit_dist {
        Some(b) if b <= d => None,
        _ => Some(id),
    }
}

/// Gasta el arma de la casilla `slot` al golpear: el machete 1, otras herramientas 2.
pub fn attack_wear(inv: &mut Inventory, slot: usize) {
    let held = &mut inv.slots.0[slot];
    let Some(s) = held else { return };
    let Some(t) = item(s.item).tool.as_ref() else {
        return;
    };
    s.wear += if t.class == ToolClass::Machete { 1 } else { 2 };
    if s.wear >= t.durability {
        *held = None;
    }
}

impl Mobs {
    /// La criatura más cercana que toca el rayo, con su distancia.
    pub fn raycast(&self, eye: DVec3, dir: DVec3, reach: f64) -> Option<(MobId, f64)> {
        let dir = dir.normalize_or_zero();
        self.list
            .iter()
            .filter(|m| m.dying < 1.0)
            .filter_map(|m| {
                let b = m.aabb();
                ray_box(eye, dir, reach, b.min, b.max).map(|d| (m.id, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Resta vida a la criatura `i` sin mirar la invulnerabilidad. Si muere la marca y suelta
    /// su botín.
    pub(super) fn hurt_index(&mut self, i: usize, amount: f32) -> Vec<MobEvent> {
        let m = &mut self.list[i];
        if m.dying >= 1.0 {
            return Vec::new();
        }
        m.health -= amount;
        m.hurt_t = tuning().mob_invuln;
        let mut ev = vec![MobEvent::Hurt {
            id: m.id,
            pos: m.pos,
        }];
        if m.health > 0.0 {
            ev.push(MobEvent::Sound {
                kind: m.kind,
                pos: m.pos,
                what: SoundWhat::Hurt,
            });
            return ev;
        }
        m.dying = 1.0;
        let (id, kind, pos, baby) = (m.id, m.kind, m.pos, m.baby());
        let def = m.def();
        let mut drops = Vec::new();
        let mut xp = 0.0;
        if !baby {
            xp = def.xp;
            for d in &def.drops {
                if !self.rng.chance(d.chance) {
                    continue;
                }
                let n = self.rng.range_i(d.min as i32, d.max as i32);
                if let (Some(it), true) = (item_by_key(&d.item), n > 0) {
                    drops.push(ItemStack::new(it, n as u16));
                }
            }
        }
        ev.push(MobEvent::Sound {
            kind,
            pos,
            what: SoundWhat::Death,
        });
        ev.push(MobEvent::Died {
            id,
            kind,
            pos,
            drops,
            xp,
        });
        ev
    }

    /// Un jugador golpea a la criatura `id` desde `from` con `damage`. No hace nada mientras
    /// dura su invulnerabilidad. Empuja, asusta a las pacíficas y enfada a las neutrales.
    pub fn hit(&mut self, id: MobId, damage: f32, from: DVec3, player: u32) -> Vec<MobEvent> {
        let Some(i) = self.list.iter().position(|m| m.id == id) else {
            return Vec::new();
        };
        if self.list[i].hurt_t > 0.0 || self.list[i].dying >= 1.0 {
            return Vec::new();
        }
        let ev = self.hurt_index(i, damage);
        let m = &mut self.list[i];
        let away = DVec3::new(m.pos.x - from.x, 0.0, m.pos.z - from.z).normalize_or_zero();
        m.ai.knock = away * tuning().knockback * 20.0;
        if m.on_ground {
            m.vel.y = 5.0;
        }
        let (kind, pos, cat, key) = (m.kind, m.pos, m.def().category, m.def().key.as_str());
        match cat {
            Category::Passive => self.scare(id, from),
            Category::Neutral if key == "bees" => self.anger_group(pos, kind, player, SWARM_RADIUS),
            Category::Neutral => self.list[i].angry_at = Some(player),
            Category::Hostile => {}
        }
        self.list.retain(|m| m.dying < 1.0);
        ev
    }

    /// Un rayo cae en `at`: hiere a las criaturas cercanas.
    pub fn strike(&mut self, at: DVec3) -> Vec<MobEvent> {
        let dmg = tuning().lightning_damage;
        let mut ev = Vec::new();
        for i in 0..self.list.len() {
            if self.list[i].pos.distance(at) <= STRIKE_RADIUS {
                ev.extend(self.hurt_index(i, dmg));
            }
        }
        self.list.retain(|m| m.dying < 1.0);
        ev
    }
}

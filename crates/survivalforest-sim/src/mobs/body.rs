//! Física de las criaturas según cómo se mueven (andar, volar, nadar, trepar).

use super::Mob;
use crate::physics::{GRAVITY, JUMP_SPEED, move_and_collide};
use glam::DVec3;
use survivalforest_core::BlockPos;
use survivalforest_core::block::WATER;
use survivalforest_core::mob::Movement;
use survivalforest_world::ChunkAccess;

const MAX_FALL: f64 = 40.0;

/// Bloque que contiene el punto `p`.
pub fn block_of(p: DVec3) -> BlockPos {
    BlockPos::new(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
}

fn water(w: &impl ChunkAccess, p: DVec3) -> bool {
    w.block_at(block_of(p)) == Some(WATER)
}

/// Altura del suelo (primer bloque libre) bajo `p`, si su columna está cargada.
fn ground_y(w: &impl ChunkAccess, p: DVec3) -> Option<f64> {
    let b = block_of(p);
    let c = w.column(b.chunk())?;
    let l = b.local();
    Some(c.height(l.x, l.z) as f64 + 1.0)
}

/// Mueve la criatura `dt` segundos queriendo ir a `wish` (velocidad horizontal).
/// Si su chunk no está cargado no hace nada.
pub fn step(w: &impl ChunkAccess, m: &mut Mob, wish: DVec3, dt: f64) {
    if w.column(block_of(m.pos).chunk()).is_none() {
        return;
    }
    let movement = m.def().movement;
    let speed = m.def().speed as f64;
    let mut v = DVec3::new(wish.x, m.vel.y, wish.z);
    let in_water = water(w, m.pos + DVec3::Y * 0.1);
    match movement {
        Movement::Fly => {
            let target =
                m.ai.fly_to
                    .unwrap_or_else(|| ground_y(w, m.pos).unwrap_or(m.pos.y) + m.ai.fly_h as f64);
            v.y = ((target - m.pos.y) * 1.5).clamp(-speed.max(1.0), speed.max(1.0));
        }
        Movement::Swim if in_water => {
            // Flota: sube mientras el agua le cubra más de la mitad del cuerpo.
            let deep = water(w, m.pos + DVec3::Y * (m.height() * 0.5));
            v.y = if deep {
                2.0
            } else {
                (v.y - GRAVITY * 0.2 * dt).max(-1.0)
            };
        }
        Movement::Climb if m.ai.climbing => v.y = speed.max(1.0),
        _ => {
            v.y = (v.y - GRAVITY * dt).max(-MAX_FALL);
            if in_water {
                v.y = v.y.max(-2.0);
            }
        }
    }
    let motion = v * dt;
    let (b, done, on_ground) = move_and_collide(w, m.aabb(), motion);
    let blocked_h = (done.x - motion.x).abs() > 1e-5 || (done.z - motion.z).abs() > 1e-5;
    m.pos = b.feet();
    m.on_ground = on_ground;
    if on_ground || (done.y - motion.y).abs() > 1e-5 {
        v.y = 0.0;
    }
    let pushing = blocked_h && wish.length_squared() > 1e-6;
    m.ai.climbing = movement == Movement::Climb && pushing;
    if pushing {
        match movement {
            Movement::Climb => v.y = speed.max(1.0),
            Movement::Walk | Movement::Swim if on_ground || in_water => v.y = JUMP_SPEED,
            _ => {}
        }
    }
    m.vel = v;
    if wish.length_squared() > 1e-6 {
        m.yaw = wish.x.atan2(wish.z) as f32;
    }
}

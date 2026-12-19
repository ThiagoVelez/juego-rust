//! Aparición de criaturas por bioma, luz, hora y clima, y desaparición de hostiles lejanas.

use super::{Mobs, PlayerView, TickCtx};
use crate::physics::is_solid;
use crate::weather::Sky;
use glam::DVec3;
use survivalforest_core::BlockPos;
use survivalforest_core::block::{WATER, by_key};
use survivalforest_core::mob::{Category, MobDef, Movement, When, mob_kinds};
use survivalforest_core::mode::GameMode;
use survivalforest_core::tuning::tuning;
use survivalforest_world::ChunkAccess;

/// Intentos por jugador y categoría en cada llamada.
const TRIES: usize = 4;
/// Por debajo de esta profundidad bajo la superficie cuenta como cueva.
const UNDERGROUND: i32 = 6;

fn hostile(d: &MobDef) -> bool {
    d.category == Category::Hostile
}

fn hdist(a: DVec3, b: DVec3) -> f64 {
    DVec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// Lugar donde cabe de pie una criatura de `h` bloques: suelo sólido y aire encima.
fn fits(w: &impl ChunkAccess, p: BlockPos, h: i32, swim: bool) -> bool {
    let below = BlockPos::new(p.x, p.y - 1, p.z);
    let ground_ok = if swim {
        w.block_at(p) == Some(WATER)
    } else {
        is_solid(w, below) && w.block_at(p).is_some_and(|b| b != WATER)
    };
    ground_ok && (0..h).all(|d| !is_solid(w, BlockPos::new(p.x, p.y + d, p.z)))
}

/// Celda de la superficie en (x, z): sobre el bloque opaco más alto, o sobre el agua para
/// las nadadoras.
fn surface(w: &impl ChunkAccess, x: i32, z: i32, swim: bool) -> Option<BlockPos> {
    let b = BlockPos::new(x, 0, z);
    let c = w.column(b.chunk())?;
    let l = b.local();
    let mut p = BlockPos::new(x, c.height(l.x, l.z) + 1, z);
    if swim {
        if w.block_at(p) != Some(WATER) {
            return None;
        }
        while w.block_at(BlockPos::new(x, p.y + 1, z)) == Some(WATER) {
            p.y += 1;
        }
    }
    Some(p)
}

/// Una celda de cueva en (x, z), al menos `UNDERGROUND` bloques bajo la superficie.
fn cave(w: &impl ChunkAccess, x: i32, z: i32, h: i32, start: i32) -> Option<BlockPos> {
    let top = surface(w, x, z, false)?.y - UNDERGROUND;
    (top.min(start)..=top).rev().step_by(1).find_map(|y| {
        let p = BlockPos::new(x, y, z);
        fits(w, p, h, false).then_some(p)
    })
}

fn near_block(w: &impl ChunkAccess, p: BlockPos, key: &str) -> bool {
    let Some(b) = by_key(key) else {
        return false;
    };
    (-4..=4).any(|dx| {
        (-3..=3).any(|dy| {
            (-4..=4).any(|dz| w.block_at(BlockPos::new(p.x + dx, p.y + dy, p.z + dz)) == Some(b))
        })
    })
}

impl Mobs {
    /// Intenta crear criaturas alrededor de cada jugador vivo. Devuelve cuántas creó.
    pub fn spawn_tick<W: ChunkAccess>(&mut self, c: &TickCtx<W>) -> usize {
        let t = tuning();
        let dark_time = c.night >= 0.5 || c.sky == Sky::Storm;
        let mut made = 0;
        for p in c.players.iter().filter(|p| p.alive) {
            for want_hostile in [false, true] {
                if want_hostile && p.mode == GameMode::Creative {
                    continue;
                }
                let cap = if want_hostile {
                    t.mob_cap_hostile
                } else {
                    t.mob_cap_passive
                };
                for _ in 0..TRIES {
                    let near = self
                        .list
                        .iter()
                        .filter(|m| {
                            hostile(m.def()) == want_hostile
                                && hdist(m.pos, p.feet) <= t.mob_despawn
                        })
                        .count();
                    if near >= cap {
                        break;
                    }
                    made += self.try_spawn(c, p, want_hostile, dark_time, cap - near);
                }
            }
        }
        made
    }

    fn try_spawn<W: ChunkAccess>(
        &mut self,
        c: &TickCtx<W>,
        p: &PlayerView,
        want_hostile: bool,
        dark_time: bool,
        room: usize,
    ) -> usize {
        let t = tuning();
        let a = self.rng.range(0.0, std::f32::consts::TAU) as f64;
        let d = self
            .rng
            .range(t.mob_spawn_min as f32, t.mob_spawn_max as f32) as f64;
        let x = (p.feet.x + a.sin() * d).floor() as i32;
        let z = (p.feet.z + a.cos() * d).floor() as i32;
        let biome = (c.biome_at)(x, z);
        let underground = self.rng.chance(0.5);
        let start = self.rng.range_i(-40, 120);

        // Especies posibles aquí, con su peso.
        let mut options: Vec<(&MobDef, BlockPos)> = Vec::new();
        for def in mob_kinds() {
            if hostile(def) != want_hostile || def.spawn.underground != underground {
                continue;
            }
            if !def.spawn.biomes.is_empty() && !def.spawn.biomes.iter().any(|b| b == biome) {
                continue;
            }
            let time_ok = match def.spawn.when {
                When::Day => !dark_time,
                When::Night => dark_time,
                When::Always => true,
            };
            if !time_ok {
                continue;
            }
            let h = def.size[1].ceil() as i32;
            let swim = def.movement == Movement::Swim;
            let cell = if underground {
                cave(c.w, x, z, h, start)
            } else {
                surface(c.w, x, z, swim).filter(|s| fits(c.w, *s, h, swim))
            };
            let Some(cell) = cell else { continue };
            if def
                .spawn
                .max_light
                .is_some_and(|max| (c.light_at)(cell) > max)
            {
                continue;
            }
            if def
                .spawn
                .near_block
                .as_deref()
                .is_some_and(|k| !near_block(c.w, cell, k))
            {
                continue;
            }
            options.push((def, cell));
        }
        let total: f32 = options.iter().map(|(d, _)| d.spawn.weight).sum();
        if options.is_empty() || total <= 0.0 {
            return 0;
        }
        let mut pick = self.rng.range(0.0, total);
        let (def, cell) = *options
            .iter()
            .find(|(d, _)| {
                pick -= d.spawn.weight;
                pick <= 0.0
            })
            .unwrap_or(&options[0]);

        let (lo, hi) = def.spawn.group;
        let n = (self.rng.range_i(lo as i32, hi.max(lo) as i32) as usize)
            .min(room)
            .max(1);
        let h = def.size[1].ceil() as i32;
        let swim = def.movement == Movement::Swim;
        let mut made = 0;
        for k in 0..n {
            let (ox, oz) = if k == 0 {
                (0, 0)
            } else {
                (self.rng.range_i(-2, 2), self.rng.range_i(-2, 2))
            };
            let q = BlockPos::new(cell.x + ox, cell.y, cell.z + oz);
            let ok = k == 0 || fits(c.w, q, h, swim);
            let pos = DVec3::new(q.x as f64 + 0.5, q.y as f64, q.z as f64 + 0.5);
            let too_close = c
                .players
                .iter()
                .any(|o| hdist(o.feet, pos) < tuning().mob_spawn_min - 2.0);
            if ok && !too_close {
                self.spawn(def.kind, pos, false);
                made += 1;
            }
        }
        made
    }

    /// Quita las hostiles que están lejos de todos los jugadores; las demás se quedan.
    pub fn despawn_far(&mut self, players: &[PlayerView]) {
        let far = tuning().mob_despawn;
        self.list
            .retain(|m| !hostile(m.def()) || players.iter().any(|p| hdist(p.feet, m.pos) <= far));
    }
}

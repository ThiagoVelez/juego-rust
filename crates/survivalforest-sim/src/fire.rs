//! Fuego: un bloque que arde unos segundos, se propaga a bloques inflamables vecinos, quema
//! lo que hay dentro y se apaga solo o con la lluvia (si tiene cielo abierto encima).
//! Las ediciones de bloques las devuelve; quien llama las aplica (y recalcula luz y mallas).

use crate::Aabb;
use crate::rng::SimRng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use survivalforest_core::block::{AIR, FIRE};
use survivalforest_core::item::block_rules;
use survivalforest_core::tuning::tuning;
use survivalforest_core::{BlockId, BlockPos};
use survivalforest_world::ChunkAccess;

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// Fuegos encendidos y los segundos que les quedan. Se guarda con el mundo.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Fires {
    burning: Vec<(BlockPos, f32)>,
    rng: SimRng,
}

fn flammable(w: &impl ChunkAccess, p: BlockPos) -> bool {
    w.block_at(p).is_some_and(|b| block_rules(b).flammable)
}

fn open_sky(w: &impl ChunkAccess, p: BlockPos) -> bool {
    match w.column(p.chunk()) {
        Some(c) => {
            let l = p.local();
            p.y > c.height(l.x, l.z)
        }
        None => false,
    }
}

impl Fires {
    pub fn new(seed: u64) -> Self {
        Fires {
            burning: Vec::new(),
            rng: SimRng::new(seed ^ 0xF12E),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.burning.is_empty()
    }

    pub fn positions(&self) -> impl Iterator<Item = BlockPos> + '_ {
        self.burning.iter().map(|(p, _)| *p)
    }

    fn burnout(&mut self) -> f32 {
        let r = tuning().fire_burnout_secs;
        self.rng.range(r[0], r[1])
    }

    /// Prende fuego en `p` si es aire y tiene algo inflamable al lado o debajo.
    pub fn ignite(&mut self, w: &impl ChunkAccess, p: BlockPos) -> Option<(BlockPos, BlockId)> {
        if w.block_at(p) != Some(AIR) {
            return None;
        }
        let fuel = NEIGHBORS
            .iter()
            .any(|(dx, dy, dz)| flammable(w, BlockPos::new(p.x + dx, p.y + dy, p.z + dz)));
        if !fuel {
            return None;
        }
        let t = self.burnout();
        self.burning.push((p, t));
        Some((p, FIRE))
    }

    /// Avanza `dt` segundos y devuelve las ediciones: fuego nuevo donde se propaga y aire
    /// donde se apaga.
    pub fn tick(
        &mut self,
        w: &impl ChunkAccess,
        raining: bool,
        dt: f32,
    ) -> Vec<(BlockPos, BlockId)> {
        let mut edits = Vec::new();
        let spread = tuning().fire_spread_chance;
        let rain_cap = tuning().rain_extinguish_secs;
        let mut i = 0;
        let mut born: Vec<BlockPos> = Vec::new();
        while i < self.burning.len() {
            let (p, mut left) = self.burning[i];
            if w.block_at(p) != Some(FIRE) {
                // Alguien lo quitó o su chunk no está cargado: se olvida.
                if w.column(p.chunk()).is_some() {
                    self.burning.swap_remove(i);
                    continue;
                }
                i += 1;
                continue;
            }
            left -= dt;
            if raining && open_sky(w, p) {
                left = left.min(rain_cap);
            }
            if left <= 0.0 {
                edits.push((p, AIR));
                self.burning.swap_remove(i);
                continue;
            }
            self.burning[i].1 = left;
            for (dx, dy, dz) in NEIGHBORS {
                let q = BlockPos::new(p.x + dx, p.y + dy, p.z + dz);
                if flammable(w, q) && !born.contains(&q) && self.rng.chance(spread) {
                    born.push(q);
                }
            }
            i += 1;
        }
        for q in born {
            let t = self.burnout();
            self.burning.push((q, t));
            edits.push((q, FIRE));
        }
        edits
    }

    /// ¿La caja toca algún fuego?
    pub fn burning_at(&self, aabb: &Aabb) -> bool {
        self.burning.iter().any(|(p, _)| aabb.intersects_block(*p))
    }

    #[cfg(test)]
    pub(crate) fn burn_forever_for_tests(&mut self) {
        for f in &mut self.burning {
            f.1 = 1e9;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testworld::{apply, flat, get, put};
    use glam::DVec3;
    use survivalforest_core::block::{AIR, FIRE, LOG, STONE};

    fn run(f: &mut Fires, w: &mut crate::testworld::TestWorld, raining: bool, secs: f32) {
        let mut t = 0.0;
        while t < secs {
            let e = f.tick(w, raining, 0.05);
            apply(w, &e);
            t += 0.05;
        }
    }

    #[test]
    fn cannot_ignite_without_fuel() {
        let w = flat(1, 60, STONE);
        let mut f = Fires::new(1);
        assert_eq!(f.ignite(&w, BlockPos::new(0, 61, 0)), None);
    }

    #[test]
    fn ignite_next_to_wood() {
        let mut w = flat(1, 60, STONE);
        put(&mut w, 1, 61, 0, LOG);
        let mut f = Fires::new(1);
        assert_eq!(
            f.ignite(&w, BlockPos::new(0, 61, 0)),
            Some((BlockPos::new(0, 61, 0), FIRE))
        );
        assert!(
            f.ignite(&w, BlockPos::new(1, 61, 0)).is_none(),
            "no prende dentro de un bloque"
        );
    }

    #[test]
    fn fire_burns_out() {
        let mut w = flat(1, 60, STONE);
        put(&mut w, 1, 61, 0, LOG);
        let mut f = Fires::new(2);
        let e = f.ignite(&w, BlockPos::new(0, 61, 0)).unwrap();
        apply(&mut w, &[e]);
        put(&mut w, 1, 61, 0, STONE); // se quita la leña: solo queda el fuego
        run(&mut f, &mut w, false, 21.0);
        assert_eq!(get(&w, 0, 61, 0), AIR);
        assert!(f.is_empty());
    }

    #[test]
    fn fire_spreads_only_to_flammable() {
        let mut w = flat(1, 60, STONE);
        for x in 1..6 {
            put(&mut w, x, 61, 0, LOG);
        }
        put(&mut w, 0, 61, 1, STONE);
        let mut f = Fires::new(3);
        let e = f.ignite(&w, BlockPos::new(0, 61, 0)).unwrap();
        apply(&mut w, &[e]);
        run(&mut f, &mut w, false, 120.0);
        assert_eq!(get(&w, 0, 61, 1), STONE, "la piedra no arde");
        let burned = (1..6).filter(|x| get(&w, *x, 61, 0) != LOG).count();
        assert!(burned >= 2, "el tronco arde: {burned}");
        assert_eq!(get(&w, 0, 60, 0), STONE);
    }

    #[test]
    fn rain_extinguishes_open_sky_only() {
        let mut w = flat(1, 60, STONE);
        put(&mut w, 1, 61, 0, LOG);
        put(&mut w, 6, 61, 0, LOG);
        put(&mut w, 5, 63, 0, STONE); // techo encima del segundo fuego
        let mut f = Fires::new(4);
        let a = f.ignite(&w, BlockPos::new(0, 61, 0)).unwrap();
        let b = f.ignite(&w, BlockPos::new(5, 61, 0)).unwrap();
        apply(&mut w, &[a, b]);
        f.burn_forever_for_tests();
        run(&mut f, &mut w, true, 3.2);
        assert_eq!(get(&w, 0, 61, 0), AIR, "al aire libre se apaga");
        assert_eq!(get(&w, 5, 61, 0), FIRE, "bajo techo sigue");
    }

    #[test]
    fn burning_at_detects_overlap() {
        let mut w = flat(1, 60, STONE);
        put(&mut w, 1, 61, 0, LOG);
        let mut f = Fires::new(5);
        let e = f.ignite(&w, BlockPos::new(0, 61, 0)).unwrap();
        apply(&mut w, &[e]);
        assert!(f.burning_at(&crate::Aabb::player(DVec3::new(0.5, 61.0, 0.5))));
        assert!(!f.burning_at(&crate::Aabb::player(DVec3::new(3.5, 61.0, 0.5))));
    }
}

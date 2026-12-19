//! Vegetación: árboles de copa redonda, guaduales, cafetales, frailejones y plantas de comida
//! (plataneras, arbustos de mora y guayabos).

use super::carve::Rng;
use super::climate::mix;
use super::{Biome, SEA_LEVEL, WorldGen};
use crate::ChunkColumn;
use survivalforest_core::block::{
    AIR, BAMBOO, BEEHIVE, BLACKBERRY_BUSH, COFFEE_BUSH, FRAILEJON, GRASS, GUAVA_LEAVES, LEAVES,
    LOG, PLATANERA,
};
use survivalforest_core::{BlockId, LocalPos, MIN_Y};

fn put(col: &mut ChunkColumn, x: i32, y: i32, z: i32, b: BlockId, only_air: bool) {
    if !(0..16).contains(&x) || !(0..16).contains(&z) || y <= MIN_Y || y >= 320 {
        return;
    }
    let p = LocalPos::new(x as u8, (y - MIN_Y) as u16, z as u8);
    if !only_air || col.get(p) == AIR {
        col.set_raw(p, b);
    }
}

/// Árbol de copa redonda. Devuelve la altura del tronco.
fn tree(col: &mut ChunkColumn, x: i32, y: i32, z: i32, rng: &mut Rng) -> i32 {
    let th = rng.range(4, 7);
    for t in 1..=th {
        put(col, x, y + t, z, LOG, false);
    }
    for dy in (th - 2)..=(th + 2) {
        let r: f64 = if dy > th + 1 {
            1.2
        } else if dy > th {
            2.3
        } else {
            2.9
        };
        for dz in -3i32..=3 {
            for dx in -3i32..=3 {
                if ((dx * dx + dz * dz) as f64) <= r * r {
                    put(col, x + dx, y + dy, z + dz, LEAVES, true);
                }
            }
        }
    }
    th
}

/// Guayabo: tronco corto y copa pequeña de hojas de guayabo.
fn guava_tree(col: &mut ChunkColumn, x: i32, y: i32, z: i32) {
    for t in 1..=3 {
        put(col, x, y + t, z, LOG, false);
    }
    for dy in 3..=5 {
        let r: i32 = if dy == 5 { 1 } else { 2 };
        for dz in -r..=r {
            for dx in -r..=r {
                if dx * dx + dz * dz <= r * r + 1 {
                    put(col, x + dx, y + dy, z + dz, GUAVA_LEAVES, true);
                }
            }
        }
    }
}

/// Plantas de comida (etapa 2), con su propia semilla para no cambiar el resto del bosque.
fn food_plant(col: &mut ChunkColumn, wg: &WorldGen, lx: i32, lz: i32, h: i32, biome: Biome) {
    let o = col.pos.origin();
    let (wx, wz) = (o.x + lx, o.z + lz);
    let mut rng = Rng::new(mix(
        wg.seed ^ 0xF00D_5EED,
        ((wx as i64 as u64) << 32) ^ (wz as i64 as u64 & 0xFFFF_FFFF),
    ));
    let inside = (2..14).contains(&lx) && (2..14).contains(&lz);
    match biome {
        Biome::Rainforest | Biome::Coast | Biome::Mangrove if rng.chance(0.012) => {
            put(col, lx, h + 1, lz, PLATANERA, true);
            put(col, lx, h + 2, lz, PLATANERA, true);
        }
        Biome::CoffeeMountain if h <= SEA_LEVEL + 20 && rng.chance(0.008) => {
            put(col, lx, h + 1, lz, PLATANERA, true);
            put(col, lx, h + 2, lz, PLATANERA, true);
        }
        Biome::Paramo | Biome::CloudForest if rng.chance(0.02) => {
            put(col, lx, h + 1, lz, BLACKBERRY_BUSH, true)
        }
        Biome::Savanna | Biome::BambooValley if inside && rng.chance(0.006) => {
            guava_tree(col, lx, h, lz)
        }
        _ => {}
    }
}

pub fn decorate(col: &mut ChunkColumn, wg: &WorldGen) {
    let o = col.pos.origin();
    for lz in 0..16i32 {
        for lx in 0..16i32 {
            let (wx, wz) = (o.x + lx, o.z + lz);
            let h = col.height(lx as u8, lz as u8);
            if h <= SEA_LEVEL {
                continue;
            }
            let ground = LocalPos::new(lx as u8, (h - MIN_Y) as u16, lz as u8);
            if col.get(ground) != GRASS {
                continue;
            }
            let mut rng = Rng::new(mix(
                wg.seed ^ 0x7EE5,
                ((wx as i64 as u64) << 32) ^ (wz as i64 as u64 & 0xFFFF_FFFF),
            ));
            let biome = wg.biome_at(wx, wz);
            let inside = (3..13).contains(&lx) && (3..13).contains(&lz);
            let tree_p = match biome {
                Biome::Rainforest | Biome::CloudForest => 0.035,
                Biome::Mangrove => 0.02,
                Biome::CoffeeMountain => 0.006,
                Biome::BambooValley => 0.004,
                Biome::Savanna => 0.002,
                _ => 0.0,
            };
            if inside && rng.chance(tree_p) {
                let th = tree(col, lx, h, lz, &mut rng);
                if matches!(biome, Biome::Rainforest | Biome::CoffeeMountain) && th >= 5 {
                    // Colmena colgada junto al tronco, bajo la copa (semilla propia).
                    let mut bee = Rng::new(mix(
                        wg.seed ^ 0xBEE5,
                        ((wx as i64 as u64) << 32) ^ (wz as i64 as u64 & 0xFFFF_FFFF),
                    ));
                    if bee.chance(0.25) {
                        put(col, lx + 1, h + th - 3, lz, BEEHIVE, false);
                    }
                }
                continue;
            }
            match biome {
                Biome::CoffeeMountain if wx.rem_euclid(4) == 0 && rng.chance(0.55) => {
                    put(col, lx, h + 1, lz, COFFEE_BUSH, true);
                    if rng.chance(0.4) {
                        put(col, lx, h + 2, lz, COFFEE_BUSH, true);
                    }
                }
                Biome::BambooValley | Biome::Rainforest
                    if rng.chance(if biome == Biome::BambooValley {
                        0.05
                    } else {
                        0.006
                    }) =>
                {
                    let gh = rng.range(5, 11);
                    for t in 1..=gh {
                        put(col, lx, h + t, lz, BAMBOO, true);
                    }
                    put(col, lx, h + gh + 1, lz, LEAVES, true);
                }
                Biome::Paramo if rng.chance(0.03) => {
                    put(col, lx, h + 1, lz, FRAILEJON, true);
                    if rng.chance(0.5) {
                        put(col, lx, h + 2, lz, FRAILEJON, true);
                    }
                }
                _ => food_plant(col, wg, lx, lz, h, biome),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Biome, WorldGen};
    use survivalforest_core::block::COFFEE_BUSH;
    use survivalforest_core::{BlockPos, LocalPos};

    #[test]
    fn coffee_rows_in_coffee_mountain() {
        let g = WorldGen::new(42);
        let mut at = None;
        'o: for i in -40..40 {
            for j in -40..40 {
                let (x, z) = (i * 48 + 8, j * 48 + 8);
                if g.biome_at(x, z) == Biome::CoffeeMountain
                    && g.biome_at(x + 7, z + 7) == Biome::CoffeeMountain
                {
                    at = Some(BlockPos::new(x, 0, z));
                    break 'o;
                }
            }
        }
        let c = g.generate(at.expect("hay montaña cafetera").chunk());
        let mut n = 0;
        for ly in 0..384u16 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    n += (c.get(LocalPos::new(x, ly, z)) == COFFEE_BUSH) as usize;
                }
            }
        }
        assert!(n >= 4, "solo {n} cafetos");
    }
}

#[cfg(test)]
mod food_tests {
    use crate::{Biome, WorldGen};
    use survivalforest_core::block::{BLACKBERRY_BUSH, GUAVA_LEAVES, PLATANERA};
    use survivalforest_core::{BlockId, BlockPos, LocalPos};

    /// Cuenta un bloque en los chunks (hasta `max`) cuyo centro está en el bioma pedido.
    fn count_in(seed: u64, biomes: &[Biome], b: BlockId, max: usize) -> usize {
        let g = WorldGen::new(seed);
        let mut n = 0;
        let mut chunks = 0;
        for i in -60..60 {
            for j in -60..60 {
                let (x, z) = (i * 32 + 8, j * 32 + 8);
                if !biomes.contains(&g.biome_at(x, z)) {
                    continue;
                }
                let c = g.generate(BlockPos::new(x, 0, z).chunk());
                for ly in 0..384u16 {
                    for lz in 0..16u8 {
                        for lx in 0..16u8 {
                            n += (c.get(LocalPos::new(lx, ly, lz)) == b) as usize;
                        }
                    }
                }
                chunks += 1;
                if chunks >= max {
                    return n;
                }
            }
        }
        n
    }

    #[test]
    fn platanera_in_rainforest() {
        assert!(count_in(7, &[Biome::Rainforest], PLATANERA, 6) > 0);
    }

    #[test]
    fn blackberry_in_paramo() {
        assert!(count_in(7, &[Biome::Paramo, Biome::CloudForest], BLACKBERRY_BUSH, 6) > 0);
    }

    #[test]
    fn guava_in_savanna() {
        assert!(count_in(7, &[Biome::Savanna, Biome::BambooValley], GUAVA_LEAVES, 12) > 0);
    }

    #[test]
    fn plants_deterministic() {
        assert_eq!(
            count_in(11, &[Biome::Rainforest], PLATANERA, 3),
            count_in(11, &[Biome::Rainforest], PLATANERA, 3)
        );
    }

    #[test]
    fn beehives_hang_from_trees() {
        use survivalforest_core::block::{BEEHIVE, LEAVES, LOG};
        let wg = WorldGen::new(21);
        let mut found = 0;
        for cz in -12..12 {
            for cx in -12..12 {
                let col = wg.generate(survivalforest_core::ChunkPos::new(cx, cz));
                let o = col.pos.origin();
                for z in 0..16 {
                    for x in 0..16 {
                        for y in 60..200 {
                            let p = BlockPos::new(o.x + x, y, o.z + z);
                            if col.get(p.local()) != BEEHIVE {
                                continue;
                            }
                            found += 1;
                            let near = |dx: i32, dy: i32, dz: i32| {
                                let q = BlockPos::new(p.x + dx, p.y + dy, p.z + dz);
                                q.chunk() == col.pos && [LOG, LEAVES].contains(&col.get(q.local()))
                            };
                            assert!(
                                near(-1, 0, 0)
                                    || near(1, 0, 0)
                                    || near(0, 0, -1)
                                    || near(0, 0, 1)
                                    || near(0, 1, 0),
                                "colmena suelta en {p:?}"
                            );
                        }
                    }
                }
            }
        }
        assert!(found > 0);
    }
}

//! Veredas: grupos de 3 a 6 casas encaladas con techo de teja, unidas por caminos de grava.
//! Cada celda de `CELL` bloques puede tener una. Cada casa cabe en un solo chunk, así que el
//! resultado no depende del orden en que se generen los chunks.

use super::carve::Rng;
use super::climate::mix;
use super::{Biome, SEA_LEVEL, WorldGen};
use crate::ChunkColumn;
use glam::IVec2;
use survivalforest_core::block::{
    AIR, CHEST, COBBLE, GLASS, GRAVEL, LEAVES, LOG, PLANKS, ROOF_TILE, TORCH, WATER, WHITEWASH,
};
use survivalforest_core::{BlockId, BlockPos, ChunkPos};

pub const CELL: i32 = 384;

/// Biomas donde puede haber vereda.
pub const ALLOWED: [Biome; 3] = [Biome::CoffeeMountain, Biome::Savanna, Biome::BambooValley];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct House {
    /// Esquina noroeste del suelo de la casa.
    pub origin: BlockPos,
    /// Ancho (x) y largo (z) por fuera.
    pub size: (u8, u8),
    pub chest: Option<BlockPos>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VillagePlan {
    pub houses: Vec<House>,
    /// Tramos rectos de camino (x, z) de extremo a extremo.
    pub paths: Vec<(IVec2, IVec2)>,
}

/// Probabilidad de que una celda tenga vereda (si el bioma lo permite).
const CHANCE: f64 = 0.45;
/// Chunks por lado de una celda.
const CELL_CHUNKS: i32 = CELL / 16;

fn cell_rng(wg: &WorldGen, cell: (i32, i32)) -> Rng {
    Rng::new(mix(
        wg.seed ^ 0x5EED_7111,
        ((cell.0 as i64 as u64) << 32) ^ (cell.1 as i64 as u64 & 0xFFFF_FFFF),
    ))
}

/// Plan de la vereda de la celda `cell`, si tiene. Solo depende de la semilla y la celda.
pub fn plan(wg: &WorldGen, cell: (i32, i32)) -> Option<VillagePlan> {
    let mut rng = cell_rng(wg, cell);
    if !rng.chance(CHANCE) {
        return None;
    }
    // Chunk central con margen para que la vereda (5×5 chunks) no salga de la celda.
    let cc = (
        cell.0 * CELL_CHUNKS + rng.range(3, CELL_CHUNKS - 3),
        cell.1 * CELL_CHUNKS + rng.range(3, CELL_CHUNKS - 3),
    );
    let center = (cc.0 * 16 + 8, cc.1 * 16 + 8);
    if !ALLOWED.contains(&wg.biome_at(center.0, center.1))
        || wg.surface_height(center.0, center.1) <= SEA_LEVEL + 1
    {
        return None;
    }
    let want = rng.range(3, 7) as usize;
    let mut chunks: Vec<(i32, i32)> = (-2..=2)
        .flat_map(|dz| (-2..=2).map(move |dx| (cc.0 + dx, cc.1 + dz)))
        .filter(|c| *c != cc)
        .collect();
    for i in (1..chunks.len()).rev() {
        let j = rng.range(0, i as i32 + 1) as usize;
        chunks.swap(i, j);
    }
    let mut houses = Vec::new();
    for (chx, chz) in chunks {
        if houses.len() == want {
            break;
        }
        let ox = chx * 16 + rng.range(3, 6);
        let oz = chz * 16 + rng.range(3, 6);
        let size = (rng.range(5, 8) as u8, rng.range(5, 8) as u8);
        let (mx, mz) = (ox + size.0 as i32 / 2, oz + size.1 as i32 / 2);
        let y = wg.surface_height(mx, mz);
        if y <= SEA_LEVEL || !ALLOWED.contains(&wg.biome_at(mx, mz)) {
            continue;
        }
        houses.push(House {
            origin: BlockPos::new(ox, y, oz),
            size,
            chest: None,
        });
    }
    if houses.len() < 3 {
        return None;
    }
    let k = rng.range(0, houses.len() as i32) as usize;
    let o = houses[k].origin;
    houses[k].chest = Some(BlockPos::new(o.x + 1, o.y + 1, o.z + 1));
    // Caminos en L desde la puerta (lado sur) de cada casa hasta el centro.
    let paths = houses
        .iter()
        .flat_map(|h| {
            let door = IVec2::new(
                h.origin.x + h.size.0 as i32 / 2,
                h.origin.z + h.size.1 as i32,
            );
            let corner = IVec2::new(center.0, door.y);
            [(door, corner), (corner, IVec2::new(center.0, center.1))]
        })
        .collect();
    Some(VillagePlan { houses, paths })
}

fn set(col: &mut ChunkColumn, x: i32, y: i32, z: i32, b: BlockId) {
    let p = BlockPos::new(x, y, z);
    if p.chunk() == col.pos && p.in_height() {
        col.set_raw(p.local(), b);
    }
}

fn get(col: &ChunkColumn, x: i32, y: i32, z: i32) -> BlockId {
    let p = BlockPos::new(x, y, z);
    if p.chunk() == col.pos && p.in_height() {
        col.get(p.local())
    } else {
        AIR
    }
}

/// Camino: grava sobre el terreno natural y sin plantas encima.
fn path_at(col: &mut ChunkColumn, wg: &WorldGen, x: i32, z: i32) {
    let y = wg.surface_height(x, z);
    if y <= SEA_LEVEL {
        return;
    }
    let b = get(col, x, y, z);
    if b == WATER || b == LOG || b == LEAVES || !b.def().solid {
        return;
    }
    set(col, x, y, z, GRAVEL);
    for dy in 1..=2 {
        let up = get(col, x, y + dy, z);
        if up != AIR && up != LOG && !up.def().solid {
            set(col, x, y + dy, z, AIR);
        }
    }
}

fn house(col: &mut ChunkColumn, h: &House) {
    let (ox, y0, oz) = (h.origin.x, h.origin.y, h.origin.z);
    let (sx, sz) = (h.size.0 as i32, h.size.1 as i32);
    for z in oz - 1..=oz + sz {
        for x in ox - 1..=ox + sx {
            let inside = (ox..ox + sx).contains(&x) && (oz..oz + sz).contains(&z);
            let wall = inside && (x == ox || x == ox + sx - 1 || z == oz || z == oz + sz - 1);
            if inside {
                // Cimientos hasta el suelo.
                for y in (y0 - 8..y0).rev() {
                    if get(col, x, y, z).def().solid {
                        break;
                    }
                    set(col, x, y, z, COBBLE);
                }
                set(col, x, y0, z, PLANKS);
                for y in y0 + 1..=y0 + 3 {
                    set(col, x, y, z, if wall { WHITEWASH } else { AIR });
                }
            }
            set(col, x, y0 + 4, z, ROOF_TILE);
            for y in y0 + 5..=y0 + 7 {
                set(col, x, y, z, AIR);
            }
        }
    }
    // Puerta al sur con su paso libre, ventanas al este y al oeste, antorcha y baúl.
    let dx = ox + sx / 2;
    for y in y0 + 1..=y0 + 2 {
        set(col, dx, y, oz + sz - 1, AIR);
        set(col, dx, y, oz + sz, AIR);
    }
    set(col, ox, y0 + 2, oz + sz / 2, GLASS);
    set(col, ox + sx - 1, y0 + 2, oz + sz / 2, GLASS);
    set(col, ox + sx - 2, y0 + 1, oz + 1, TORCH);
    if let Some(c) = h.chest {
        set(col, c.x, c.y, c.z, CHEST);
    }
}

/// Construye en `col` la parte de la vereda que le toca: caminos y luego casas.
pub fn build(col: &mut ChunkColumn, wg: &WorldGen) {
    let Some(v) = plan(wg, cell_of(col.pos)) else {
        return;
    };
    let o = col.pos.origin();
    let inside = |x: i32, z: i32| (o.x..o.x + 16).contains(&x) && (o.z..o.z + 16).contains(&z);
    for (a, b) in &v.paths {
        let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
        let (z0, z1) = (a.y.min(b.y), a.y.max(b.y));
        for z in z0..=z1 {
            for x in x0..=x1 {
                if inside(x, z) {
                    path_at(col, wg, x, z);
                }
            }
        }
    }
    let here = col.pos;
    for h in v.houses.iter().filter(|h| h.origin.chunk() == here) {
        house(col, h);
    }
}

/// Celda a la que pertenece un chunk.
pub fn cell_of(c: ChunkPos) -> (i32, i32) {
    let o = c.origin();
    (o.x.div_euclid(CELL), o.z.div_euclid(CELL))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Primeras celdas con vereda para una semilla.
    fn cells_with_village(wg: &WorldGen, n: usize) -> Vec<((i32, i32), VillagePlan)> {
        let mut out = Vec::new();
        'a: for r in 0i32..40 {
            for cx in -r..=r {
                for cz in -r..=r {
                    if cx.abs() != r && cz.abs() != r {
                        continue;
                    }
                    if let Some(p) = plan(wg, (cx, cz)) {
                        out.push(((cx, cz), p));
                        if out.len() >= n {
                            break 'a;
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn village_plan_is_deterministic() {
        let (a, b) = (WorldGen::new(11), WorldGen::new(11));
        let v = cells_with_village(&a, 3);
        assert_eq!(v.len(), 3);
        for (cell, p) in v {
            assert_eq!(plan(&b, cell), Some(p));
        }
    }

    #[test]
    fn every_house_fits_in_one_chunk() {
        let wg = WorldGen::new(12);
        for (_, p) in cells_with_village(&wg, 5) {
            for h in &p.houses {
                let far = BlockPos::new(
                    h.origin.x + h.size.0 as i32,
                    h.origin.y,
                    h.origin.z + h.size.1 as i32,
                );
                let lo = BlockPos::new(h.origin.x - 1, h.origin.y, h.origin.z - 1);
                assert_eq!(lo.chunk(), far.chunk(), "{h:?}");
            }
        }
    }

    #[test]
    fn chunk_order_does_not_matter() {
        let wg = WorldGen::new(13);
        let (_, p) = cells_with_village(&wg, 1).remove(0);
        let c = p.houses[0].origin.chunk();
        let mut chunks = Vec::new();
        for dz in -2..=2 {
            for dx in -2..=2 {
                chunks.push(ChunkPos::new(c.x + dx, c.z + dz));
            }
        }
        let fwd: Vec<_> = chunks.iter().map(|c| wg.generate(*c)).collect();
        let back: Vec<_> = chunks.iter().rev().map(|c| wg.generate(*c)).collect();
        for (a, b) in fwd.iter().zip(back.iter().rev()) {
            assert!(a == b);
        }
    }

    #[test]
    fn villages_only_in_allowed_biomes() {
        let wg = WorldGen::new(14);
        for (_, p) in cells_with_village(&wg, 6) {
            let h = &p.houses[0];
            let b = wg.biome_at(h.origin.x, h.origin.z);
            assert!(ALLOWED.contains(&b), "{b:?}");
        }
    }

    #[test]
    fn three_to_six_houses_and_one_chest() {
        let wg = WorldGen::new(15);
        for (_, p) in cells_with_village(&wg, 6) {
            assert!((3..=6).contains(&p.houses.len()));
            assert_eq!(p.houses.iter().filter(|h| h.chest.is_some()).count(), 1);
            let h = p.houses.iter().find(|h| h.chest.is_some()).unwrap();
            let cp = h.chest.unwrap();
            assert!(wg.is_village_chest(cp));
            let col = wg.generate(cp.chunk());
            assert_eq!(col.get(cp.local()), CHEST);
        }
    }
}

//! Mundos pequeños para las pruebas de la simulación.

use std::collections::HashMap;
use survivalforest_core::{BlockId, BlockPos, ChunkPos};
use survivalforest_world::{ChunkAccess, ChunkColumn};

pub type TestWorld = HashMap<ChunkPos, ChunkColumn>;

/// Suelo de `floor` en y=`y` (lo pisable empieza en `y + 1`) en (2r+1)² chunks alrededor del origen.
pub fn flat(r: i32, y: i32, floor: BlockId) -> TestWorld {
    let mut m = HashMap::new();
    for cx in -r..=r {
        for cz in -r..=r {
            let mut c = ChunkColumn::new(ChunkPos::new(cx, cz));
            for x in 0..16 {
                for z in 0..16 {
                    c.set(BlockPos::new(cx * 16 + x, y, cz * 16 + z).local(), floor);
                }
            }
            c.rebuild_heightmap();
            m.insert(c.pos, c);
        }
    }
    m
}

pub fn put(m: &mut TestWorld, x: i32, y: i32, z: i32, b: BlockId) {
    let p = BlockPos::new(x, y, z);
    let c = m.column_mut(p.chunk()).expect("chunk cargado");
    c.set(p.local(), b);
    c.rebuild_heightmap();
}

pub fn get(m: &TestWorld, x: i32, y: i32, z: i32) -> BlockId {
    m.block_at(BlockPos::new(x, y, z)).expect("chunk cargado")
}

/// Aplica ediciones `(posición, bloque)` como haría el cliente.
pub fn apply(m: &mut TestWorld, edits: &[(BlockPos, BlockId)]) {
    for (p, b) in edits {
        put(m, p.x, p.y, p.z, *b);
    }
}

/// Llena la capa `y` de todos los chunks con `b` (más rápido que `put` uno a uno).
pub fn layer(m: &mut TestWorld, y: i32, b: BlockId) {
    for c in m.values_mut() {
        let (cx, cz) = (c.pos.x, c.pos.z);
        for x in 0..16 {
            for z in 0..16 {
                c.set(BlockPos::new(cx * 16 + x, y, cz * 16 + z).local(), b);
            }
        }
        c.rebuild_heightmap();
    }
}

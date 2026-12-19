//! Búsqueda de caminos A* sobre bloques para las criaturas que andan.

use crate::physics::is_solid;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use survivalforest_core::BlockPos;
use survivalforest_world::ChunkAccess;

fn free(w: &impl ChunkAccess, x: i32, y: i32, z: i32, h: i32) -> bool {
    (0..h).all(|d| !is_solid(w, BlockPos::new(x, y + d, z)))
}

/// Celda donde puede estar de pie: suelo sólido debajo y `h` bloques libres.
fn standable(w: &impl ChunkAccess, p: BlockPos, h: i32) -> bool {
    is_solid(w, BlockPos::new(p.x, p.y - 1, p.z)) && free(w, p.x, p.y, p.z, h)
}

fn neighbors(w: &impl ChunkAccess, c: BlockPos, h: i32) -> Vec<BlockPos> {
    let mut out = Vec::with_capacity(4);
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let (x, z) = (c.x + dx, c.z + dz);
        // Subir un bloque: hace falta hueco sobre la cabeza antes de saltar.
        let up = BlockPos::new(x, c.y + 1, z);
        if free(w, c.x, c.y + h, c.z, 1) && standable(w, up, h) {
            out.push(up);
            continue;
        }
        if !free(w, x, c.y, z, h) {
            continue;
        }
        // Mismo nivel o bajar hasta tres.
        for dy in 0..=3 {
            let p = BlockPos::new(x, c.y - dy, z);
            if standable(w, p, h) {
                out.push(p);
                break;
            }
            if is_solid(w, BlockPos::new(x, c.y - dy - 1, z)) {
                break;
            }
        }
    }
    out
}

fn dist(a: BlockPos, b: BlockPos) -> i32 {
    (a.x - b.x).abs() + (a.y - b.y).abs() + (a.z - b.z).abs()
}

/// Camino de `from` a `to` (celdas de los pies, sin incluir `from`) para una criatura de
/// `height` bloques de alto. `None` si no lo halla tras expandir `max_nodes` celdas.
pub fn find_path(
    w: &impl ChunkAccess,
    from: BlockPos,
    to: BlockPos,
    height: i32,
    max_nodes: usize,
) -> Option<Vec<BlockPos>> {
    let h = height.max(1);
    let mut open = BinaryHeap::new();
    let mut came: HashMap<BlockPos, BlockPos> = HashMap::new();
    let mut cost: HashMap<BlockPos, i32> = HashMap::new();
    cost.insert(from, 0);
    // El montón guarda (f, índice) y las celdas van en `nodes`, porque BlockPos no es Ord.
    let mut nodes = vec![from];
    open.push(Reverse((dist(from, to), 0usize)));
    let mut expanded = 0;
    while let Some(Reverse((_, idx))) = open.pop() {
        let c = nodes[idx];
        if c == to {
            let mut path = vec![c];
            let mut cur = c;
            while let Some(&p) = came.get(&cur) {
                if p == from {
                    break;
                }
                path.push(p);
                cur = p;
            }
            path.reverse();
            return Some(path);
        }
        expanded += 1;
        if expanded > max_nodes {
            return None;
        }
        let g = cost[&c];
        for n in neighbors(w, c, h) {
            let ng = g + 1 + (n.y - c.y).abs();
            if cost.get(&n).is_none_or(|&old| ng < old) {
                cost.insert(n, ng);
                came.insert(n, c);
                nodes.push(n);
                open.push(Reverse((ng + dist(n, to), nodes.len() - 1)));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testworld::{flat, put};
    use survivalforest_core::block::STONE;

    #[test]
    fn path_around_wall() {
        let mut w = flat(1, 60, STONE);
        for z in -5..=5 {
            for y in 61..=62 {
                put(&mut w, 3, y, z, STONE);
            }
        }
        let (a, b) = (BlockPos::new(0, 61, 0), BlockPos::new(6, 61, 0));
        let p = find_path(&w, a, b, 2, 400).expect("camino");
        assert_eq!(*p.last().unwrap(), b);
        assert!(p.iter().all(|c| standable(&w, *c, 2)));
        assert!(p.iter().all(|c| c.x != 3 || c.z.abs() > 5));
        for pair in p.windows(2) {
            assert!(dist(pair[0], pair[1]) <= 4);
        }
    }

    #[test]
    fn path_gives_up_after_max_nodes() {
        let mut w = flat(1, 60, STONE);
        for x in 4..=8 {
            for z in -2..=2 {
                for y in 61..=64 {
                    if x == 4 || x == 8 || z == -2 || z == 2 {
                        put(&mut w, x, y, z, STONE);
                    }
                }
            }
        }
        for x in 4..=8 {
            for z in -2..=2 {
                put(&mut w, x, 65, z, STONE);
            }
        }
        assert!(find_path(&w, BlockPos::new(0, 61, 0), BlockPos::new(6, 61, 0), 2, 400).is_none());
    }
}

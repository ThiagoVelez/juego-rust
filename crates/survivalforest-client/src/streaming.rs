//! Carga y descarga de chunks alrededor del jugador, en tareas asíncronas.

use crate::render::{BlockMaterials, build_mesh};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use survivalforest_core::{BlockId, BlockPos, CHUNK, ChunkPos};
use survivalforest_world::{
    ChunkAccess, ChunkColumn, ChunkMeshes, RegionStore, WorldGen, WorldMeta, decode_chunk,
    light_column, light_seam, mesh_column, relight_around,
};

/// Chunks en espiral desde el centro, del más cercano al más lejano.
pub fn spiral(center: ChunkPos, r: i32) -> Vec<ChunkPos> {
    let mut v = Vec::with_capacity(((2 * r + 1) * (2 * r + 1)) as usize);
    for dz in -r..=r {
        for dx in -r..=r {
            v.push(ChunkPos::new(center.x + dx, center.z + dz));
        }
    }
    v.sort_by_key(|p| (center.dist2(*p), p.z, p.x));
    v
}

/// Chunks cargados que quedan fuera del radio `keep` (en Chebyshev) y hay que descargar.
pub fn to_unload(
    loaded: impl Iterator<Item = ChunkPos>,
    center: ChunkPos,
    keep: i32,
) -> Vec<ChunkPos> {
    loaded
        .filter(|p| (p.x - center.x).abs() > keep || (p.z - center.z).abs() > keep)
        .collect()
}

/// Posición de render (f32) de un bloque relativa al origen flotante.
pub fn to_render(p: BlockPos, origin: ChunkPos) -> Vec3 {
    let o = origin.origin();
    Vec3::new((p.x - o.x) as f32, p.y as f32, (p.z - o.z) as f32)
}

/// Mundo cargado.
#[derive(Resource)]
pub struct World {
    pub gen_: Arc<WorldGen>,
    pub columns: HashMap<ChunkPos, ChunkColumn>,
    pub store: RegionStore,
    pub meta: WorldMeta,
    pub dir: PathBuf,
    /// Cambios de bloques desde la última vez que se vaciaron (los reenvía el anfitrión LAN).
    pub edits: Vec<(BlockPos, BlockId)>,
    /// Si es false, `set_block` no apunta nada en `edits`.
    pub log_edits: bool,
    /// Mundo de una partida LAN ajena: las columnas vienen del anfitrión y no se guarda nada.
    pub remote: bool,
    /// (Remoto) ediciones de columnas pedidas y aún no recibidas.
    pub pending: survivalforest_sim::lan::PendingEdits,
    /// (Remoto) columnas a pedir al anfitrión.
    pub want: Vec<ChunkPos>,
    /// (Remoto) columnas recibidas: bytes, o None para generarla con la semilla.
    pub incoming: Vec<(ChunkPos, Option<Vec<u8>>)>,
}

impl ChunkAccess for World {
    fn column(&self, p: ChunkPos) -> Option<&ChunkColumn> {
        self.columns.get(&p)
    }
    fn column_mut(&mut self, p: ChunkPos) -> Option<&mut ChunkColumn> {
        self.columns.get_mut(&p)
    }
}

impl World {
    /// Bytes de una columna con cambios respecto a lo generado, para enviarla por la red.
    /// En memoria y modificada: se codifica. Si no, la guardada en disco. Si tampoco hay,
    /// None («genérala tú»).
    pub fn encoded(&mut self, p: ChunkPos) -> Option<Vec<u8>> {
        if let Some(c) = self.columns.get(&p)
            && c.dirty
        {
            return survivalforest_world::encode_chunk(c).ok();
        }
        self.store.load_raw(p)
    }

    /// Guarda en disco todos los chunks modificados (en remoto, nada).
    pub fn save_all(&mut self) {
        if self.remote {
            return;
        }
        for c in self.columns.values_mut() {
            if c.dirty {
                if let Err(e) = self.store.save(c) {
                    warn!("No se pudo guardar el chunk: {e}");
                }
                c.dirty = false;
            }
        }
        if let Err(e) = self.store.flush() {
            warn!("No se pudo escribir el mundo: {e}");
        }
    }
}

#[derive(Resource)]
pub struct ViewDistance(pub u32);

/// Otros centros alrededor de los que mantener columnas cargadas, sin mallarlas
/// (los jugadores remotos de una partida LAN).
#[derive(Resource, Default)]
pub struct ExtraFoci(pub Vec<ChunkPos>);

/// Radio en chunks que se mantiene cargado alrededor de cada jugador remoto.
pub const REMOTE_RADIUS: i32 = 4;

/// ¿Queda `p` fuera de todos los centros extra (con margen)?
pub fn far_from_all(p: ChunkPos, foci: &[ChunkPos], keep: i32) -> bool {
    foci.iter()
        .all(|c| (p.x - c.x).abs() > keep || (p.z - c.z).abs() > keep)
}

#[derive(Resource, Default)]
pub struct FloatingOrigin(pub ChunkPos);

/// Pide volver a mallar un chunk.
#[derive(Message, Clone, Copy)]
pub struct RemeshRequest(pub ChunkPos);

/// Posición del jugador en el mundo (f64), la usan la transmisión y la cámara.
#[derive(Resource, Default, Clone, Copy)]
pub struct Focus(pub bevy::math::DVec3);

#[derive(Component)]
pub struct ChunkMesh(pub ChunkPos);

#[derive(Resource, Default)]
pub struct Streaming {
    gen_tasks: HashMap<ChunkPos, Task<ChunkColumn>>,
    mesh_tasks: HashMap<ChunkPos, (u64, Task<ChunkMeshes>)>,
    needs_mesh: HashSet<ChunkPos>,
    entities: HashMap<ChunkPos, Vec<Entity>>,
    /// Versión del último mallado pedido por chunk (descarta resultados viejos).
    version: HashMap<ChunkPos, u64>,
    pub meshed: usize,
}

impl Streaming {
    pub fn is_meshed(&self, p: ChunkPos) -> bool {
        self.entities.contains_key(&p)
    }
}

const MAX_TASKS: usize = 8;
/// Columnas pedidas al anfitrión a la vez, como mucho.
const MAX_WAITING: usize = 48;

/// Cambia un bloque: actualiza la luz y pide el remallado del chunk y de los vecinos tocados.
pub fn set_block(
    world: &mut World,
    pos: BlockPos,
    id: BlockId,
    remesh: &mut MessageWriter<RemeshRequest>,
) -> bool {
    if !pos.in_height() {
        return false;
    }
    let Some(col) = world.columns.get_mut(&pos.chunk()) else {
        return false;
    };
    col.set(pos.local(), id);
    if world.log_edits {
        world.edits.push((pos, id));
    }
    relight_around(world, pos);
    for c in remesh_targets(pos) {
        remesh.write(RemeshRequest(c));
    }
    true
}

/// Chunks a remallar tras editar `pos`: el suyo y sus 8 vecinos (bordes y luz).
pub fn remesh_targets(pos: BlockPos) -> Vec<ChunkPos> {
    let c = pos.chunk();
    let l = pos.local();
    let mut v = vec![c];
    if l.x == 0 {
        v.push(ChunkPos::new(c.x - 1, c.z));
    }
    if l.x as i32 == CHUNK - 1 {
        v.push(ChunkPos::new(c.x + 1, c.z));
    }
    if l.z == 0 {
        v.push(ChunkPos::new(c.x, c.z - 1));
    }
    if l.z as i32 == CHUNK - 1 {
        v.push(ChunkPos::new(c.x, c.z + 1));
    }
    // La luz puede cambiar hasta 14 bloques alrededor: los 8 vecinos, diagonales incluidas.
    for dz in -1..=1 {
        for dx in -1..=1 {
            let n = ChunkPos::new(c.x + dx, c.z + dz);
            if !v.contains(&n) {
                v.push(n);
            }
        }
    }
    v
}

pub fn chunk_transform(p: ChunkPos, origin: ChunkPos) -> Transform {
    Transform::from_translation(to_render(p.origin(), origin).with_y(0.0))
}

#[allow(clippy::too_many_arguments)]
pub fn stream_chunks(
    mut commands: Commands,
    mut world: ResMut<World>,
    mut st: ResMut<Streaming>,
    vd: Res<ViewDistance>,
    focus: Res<Focus>,
    origin: Res<FloatingOrigin>,
    mut remesh: MessageReader<RemeshRequest>,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<BlockMaterials>,
    extra: Option<Res<ExtraFoci>>,
) {
    let center = BlockPos::new(focus.0.x.floor() as i32, 0, focus.0.z.floor() as i32).chunk();
    let vd = vd.0 as i32;
    let pool = AsyncComputeTaskPool::get();
    let foci: Vec<ChunkPos> = extra.map(|e| e.0.clone()).unwrap_or_default();

    // 1. Cargar o generar lo que falta (radio vd + 1 para tener vecinos al mallar), y un
    //    radio de 4 alrededor de cada jugador remoto (sin mallar).
    //    Del disco solo se leen los bytes aquí; decodificar, generar e iluminar va en tareas.
    let mut wanted = spiral(center, vd + 1);
    for f in &foci {
        wanted.extend(spiral(*f, REMOTE_RADIUS));
    }
    if world.remote {
        // Se piden al anfitrión (las más cercanas primero, con un tope de pedidas a la vez).
        for p in &wanted {
            if world.pending.waiting_count() >= MAX_WAITING {
                break;
            }
            if world.columns.contains_key(p)
                || st.gen_tasks.contains_key(p)
                || world.pending.is_waiting(*p)
            {
                continue;
            }
            world.pending.requested(*p);
            world.want.push(*p);
        }
        // Las que llegaron se decodifican (o generan) en tareas.
        let mut later = Vec::new();
        for (p, bytes) in std::mem::take(&mut world.incoming) {
            if !world.pending.is_waiting(p) || world.columns.contains_key(&p) {
                continue;
            }
            if st.gen_tasks.len() >= MAX_TASKS || st.gen_tasks.contains_key(&p) {
                later.push((p, bytes));
                continue;
            }
            let g = world.gen_.clone();
            st.gen_tasks.insert(
                p,
                pool.spawn(async move {
                    let mut c = bytes
                        .and_then(|r| decode_chunk(p, &r))
                        .unwrap_or_else(|| g.generate(p));
                    light_column(&mut c);
                    c
                }),
            );
        }
        world.incoming = later;
        wanted.clear();
    }
    for p in wanted {
        if st.gen_tasks.len() >= MAX_TASKS {
            break;
        }
        if world.columns.contains_key(&p) || st.gen_tasks.contains_key(&p) {
            continue;
        }
        let raw = world.store.load_raw(p);
        let g = world.gen_.clone();
        st.gen_tasks.insert(
            p,
            pool.spawn(async move {
                let mut c = raw
                    .and_then(|r| decode_chunk(p, &r))
                    .unwrap_or_else(|| g.generate(p));
                light_column(&mut c);
                c
            }),
        );
    }
    let done: Vec<(ChunkPos, ChunkColumn)> = st
        .gen_tasks
        .iter_mut()
        .filter_map(|(p, t)| check_ready(t).map(|c| (*p, c)))
        .collect();
    for (p, c) in done {
        st.gen_tasks.remove(&p);
        world.columns.insert(p, c);
        // Ediciones que llegaron mientras la columna viajaba.
        for (at, b) in world.pending.take(p) {
            if let Some(col) = world.columns.get_mut(&p) {
                col.set(at.local(), b);
            }
            relight_around(&mut *world, at);
        }
        // Une la luz con los vecinos ya cargados y vuelve a mallar los que cambien.
        for n in light_seam(&mut *world, p) {
            if n == p || st.entities.contains_key(&n) || st.mesh_tasks.contains_key(&n) {
                st.needs_mesh.insert(n);
            }
        }
    }

    // 2. Remallados pedidos (ediciones).
    for RemeshRequest(p) in remesh.read() {
        if world.columns.contains_key(p) {
            st.needs_mesh.insert(*p);
        }
    }

    // 3. Mallar lo que tiene sus 4 vecinos, dentro de la distancia de visión.
    let mut want: Vec<ChunkPos> = st
        .needs_mesh
        .iter()
        .copied()
        .filter(|p| (p.x - center.x).abs() <= vd && (p.z - center.z).abs() <= vd)
        .filter(|p| p.neighbors().iter().all(|n| world.columns.contains_key(n)))
        .collect();
    want.sort_by_key(|p| center.dist2(*p));
    for p in want {
        if st.mesh_tasks.len() >= MAX_TASKS {
            break;
        }
        st.needs_mesh.remove(&p);
        let col = world.columns[&p].clone();
        let nb: Vec<ChunkColumn> = p
            .neighbors()
            .iter()
            .map(|n| world.columns[n].clone())
            .collect();
        let ver = st.version.entry(p).or_insert(0);
        *ver += 1;
        let v = *ver;
        let task = pool.spawn(async move {
            let n: [Option<&ChunkColumn>; 4] =
                [Some(&nb[0]), Some(&nb[1]), Some(&nb[2]), Some(&nb[3])];
            mesh_column(&col, n)
        });
        st.mesh_tasks.insert(p, (v, task));
    }
    let ready: Vec<(ChunkPos, u64, ChunkMeshes)> = st
        .mesh_tasks
        .iter_mut()
        .filter_map(|(p, (v, t))| check_ready(t).map(|m| (*p, *v, m)))
        .collect();
    for (p, v, m) in ready {
        st.mesh_tasks.remove(&p);
        if st.version.get(&p) != Some(&v) || !world.columns.contains_key(&p) {
            continue;
        }
        if let Some(old) = st.entities.remove(&p) {
            for e in old {
                commands.entity(e).despawn();
            }
        }
        let mut ents = Vec::new();
        let tf = chunk_transform(p, origin.0);
        for (data, mat) in [
            (&m.opaque, &mats.opaque),
            (&m.cutout, &mats.cutout),
            (&m.water, &mats.water),
        ] {
            if data.is_empty() {
                continue;
            }
            let e = commands
                .spawn((
                    Mesh3d(meshes.add(build_mesh(data))),
                    MeshMaterial3d(mat.clone()),
                    tf,
                    ChunkMesh(p),
                ))
                .id();
            ents.push(e);
        }
        st.entities.insert(p, ents);
        st.meshed += 1;
    }

    // 4. Descargar (y guardar) lo lejano.
    let gone = to_unload(world.columns.keys().copied(), center, vd + 3);
    for p in gone
        .into_iter()
        .filter(|p| far_from_all(*p, &foci, REMOTE_RADIUS + 2))
    {
        if let Some(c) = world.columns.remove(&p)
            && c.dirty
            && !world.remote
        {
            let _ = world.store.save(&c);
        }
        st.needs_mesh.remove(&p);
        if let Some(es) = st.entities.remove(&p) {
            for e in es {
                commands.entity(e).despawn();
            }
        }
    }
}

/// Mueve el origen flotante cuando el jugador se aleja más de 2 chunks.
pub fn rebase_origin(
    focus: Res<Focus>,
    mut origin: ResMut<FloatingOrigin>,
    mut q: Query<(&ChunkMesh, &mut Transform)>,
) {
    let c = BlockPos::new(focus.0.x.floor() as i32, 0, focus.0.z.floor() as i32).chunk();
    if (c.x - origin.0.x).abs() > 2 || (c.z - origin.0.z).abs() > 2 {
        origin.0 = c;
        for (cm, mut t) in &mut q {
            *t = chunk_transform(cm.0, c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spiral_order_nearest_first() {
        let c = ChunkPos::new(10, -4);
        let s = spiral(c, 3);
        assert_eq!(s[0], c);
        assert_eq!(s.len(), 49);
        let set: std::collections::HashSet<_> = s.iter().collect();
        assert_eq!(set.len(), 49);
        for w in s.windows(2) {
            assert!(c.dist2(w[0]) <= c.dist2(w[1]));
        }
    }

    #[test]
    fn unload_set_beyond_margin() {
        let loaded = [
            ChunkPos::new(0, 0),
            ChunkPos::new(4, -4),
            ChunkPos::new(5, 0),
            ChunkPos::new(-7, 7),
        ];
        let mut out = to_unload(loaded.iter().copied(), ChunkPos::new(0, 0), 4);
        out.sort();
        assert_eq!(out, vec![ChunkPos::new(-7, 7), ChunkPos::new(5, 0)]);
    }

    #[test]
    fn remote_foci_keep_columns() {
        let foci = [ChunkPos::new(100, 0)];
        assert!(!far_from_all(ChunkPos::new(104, 2), &foci, 6));
        assert!(far_from_all(ChunkPos::new(107, 0), &foci, 6));
        assert!(
            far_from_all(ChunkPos::new(0, 0), &[], 6),
            "sin remotos, todo está lejos"
        );
    }

    #[test]
    fn floating_origin_rebase() {
        let origin = ChunkPos::new(1_874_937, 0);
        let v = to_render(BlockPos::new(29_999_000, 70, 5), origin);
        assert!(v.x.abs() < 64.0, "{v:?}");
        assert_eq!(v.y, 70.0);
    }

    #[test]
    fn edge_edit_requests_neighbor_remesh() {
        let t = remesh_targets(BlockPos::new(16, 70, 5));
        assert!(t.contains(&ChunkPos::new(1, 0)));
        assert!(t.contains(&ChunkPos::new(0, 0)), "vecino oeste");
        let t = remesh_targets(BlockPos::new(-1, 70, -16));
        assert!(t.contains(&ChunkPos::new(-1, -1)));
        assert!(t.contains(&ChunkPos::new(0, -1)), "vecino este");
        assert!(t.contains(&ChunkPos::new(-1, -2)), "vecino norte");
    }

    #[test]
    fn edit_near_corner_remeshes_diagonals() {
        let t = remesh_targets(BlockPos::new(15, 70, 15));
        for d in [
            ChunkPos::new(1, 1),
            ChunkPos::new(-1, -1),
            ChunkPos::new(1, -1),
            ChunkPos::new(-1, 1),
        ] {
            assert!(t.contains(&d), "falta la diagonal {d:?}");
        }
        assert_eq!(t.len(), 9);
    }
}

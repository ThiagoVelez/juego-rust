//! Fondo del menú: un trozo de mundo de verdad con sus criaturas, visto con una cámara que
//! gira despacio y que cada pocos segundos pasa a otro bioma.

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use std::collections::HashMap;
use std::sync::Arc;
use survivalforest_core::block::{AIR, BlockId, GUAVA_LEAVES, LEAVES, WATER};
use survivalforest_core::mob::{Category, MobKind, Movement, When, mob_kinds};
use survivalforest_core::{BlockPos, ChunkPos};
use survivalforest_sim::mobs::MobState;
use survivalforest_world::{
    Biome, ChunkAccess, ChunkColumn, ChunkMeshes, WorldGen, light_column, mesh_column,
};

/// Semilla fija del fondo del menú (la misma que la prueba de humo).
pub const MENU_SEED: u64 = 20_261_112;

/// Biomas que se enseñan, en orden (el océano abierto no tiene nada que ver).
pub const SHOW: [Biome; 10] = [
    Biome::CoffeeMountain,
    Biome::Rainforest,
    Biome::Savanna,
    Biome::Paramo,
    Biome::BambooValley,
    Biome::CloudForest,
    Biome::Coast,
    Biome::Mangrove,
    Biome::SnowPeak,
    Biome::RedDesert,
];

/// Segundos que se ve cada bioma.
pub const SCENE_SECS: f32 = 16.0;
/// Segundos del fundido entre biomas.
const FADE_SECS: f32 = 0.9;
/// Columnas generadas alrededor del centro (radio en chunks) y columnas malladas.
const GEN_R: i32 = 9;
const MESH_R: i32 = 8;
/// Radio de la órbita de la cámara (bloques) y vueltas por segundo.
const ORBIT_R: f32 = 30.0;
const ORBIT_SPEED: f32 = 0.035;
/// Distancia de visión para la niebla del menú: tapa el borde del trozo de mundo.
pub const MENU_FOG_VD: u32 = 6;
/// Hora del fondo: media mañana (0,25 es mediodía).
pub const MENU_TICKS: u64 = 3_600;

/// Un lugar por bioma de `order` (en ese orden), buscando en anillos alrededor de (0, 0)
/// cada `step` bloques hasta `radius`. El punto y cuatro vecinos a 24 bloques son del bioma,
/// para que lo que se ve alrededor sea de verdad ese bioma.
pub fn find_spots(g: &WorldGen, order: &[Biome], step: i32, radius: i32) -> Vec<(Biome, IVec2)> {
    let mut found: Vec<Option<IVec2>> = vec![None; order.len()];
    let rings = radius / step;
    'rings: for r in 0..=rings {
        for i in -r..=r {
            for j in -r..=r {
                if i.abs() != r && j.abs() != r {
                    continue;
                }
                let p = IVec2::new(i * step, j * step);
                let b = g.biome_at(p.x, p.y);
                let Some(k) = order.iter().position(|o| *o == b) else {
                    continue;
                };
                if found[k].is_some() {
                    continue;
                }
                let around = [(24, 0), (-24, 0), (0, 24), (0, -24)]
                    .iter()
                    .all(|(dx, dz)| g.biome_at(p.x + dx, p.y + dz) == b);
                if around {
                    found[k] = Some(p);
                    if found.iter().all(Option::is_some) {
                        break 'rings;
                    }
                }
            }
        }
    }
    order
        .iter()
        .zip(found)
        .filter_map(|(b, p)| p.map(|p| (*b, p)))
        .collect()
}

/// Criaturas que se ven en el fondo de un bioma: las que viven ahí y no son hostiles ni
/// solo de noche (el fondo es de día).
pub fn menu_kinds(b: Biome) -> Vec<MobKind> {
    mob_kinds()
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.category != Category::Hostile
                && d.spawn.when != When::Night
                && d.spawn.biomes.iter().any(|x| x == b.key())
        })
        .map(|(i, _)| MobKind(i as u16))
        .collect()
}

/// Cámara en órbita: a `radius` del centro, a la altura `y`, mirando al centro.
pub fn orbit(center: Vec3, radius: f32, y: f32, t: f32) -> Transform {
    let a = t * ORBIT_SPEED * std::f32::consts::TAU;
    let pos = Vec3::new(center.x + a.cos() * radius, y, center.z + a.sin() * radius);
    Transform::from_translation(pos).looking_at(center, Vec3::Y)
}

/// Un bioma listo para enseñar (lo prepara una tarea aparte).
pub struct Scene {
    biome: Biome,
    center: IVec2,
    meshes: Vec<(ChunkPos, ChunkMeshes)>,
    /// Altura de la cámara y del punto al que mira.
    cam_y: f32,
    look_y: f32,
    /// Altura del suelo por bloque (x, z) cerca del centro, para las criaturas.
    ground: HashMap<IVec2, f32>,
    /// Lugares secos y de agua donde poner criaturas (mundo).
    dry: Vec<Vec3>,
    wet: Vec<Vec3>,
}

/// Columnas sueltas con acceso de bloques (para unir la luz entre ellas).
struct Cols(HashMap<ChunkPos, ChunkColumn>);

impl ChunkAccess for Cols {
    fn column(&self, p: ChunkPos) -> Option<&ChunkColumn> {
        self.0.get(&p)
    }
    fn column_mut(&mut self, p: ChunkPos) -> Option<&mut ChunkColumn> {
        self.0.get_mut(&p)
    }
}

fn block(cols: &Cols, x: i32, y: i32, z: i32) -> Option<BlockId> {
    cols.block_at(BlockPos::new(x, y, z))
}

/// Genera, ilumina y malla el trozo de mundo de un lugar (en varios hilos).
fn build_scene(g: &WorldGen, biome: Biome, center: IVec2) -> Scene {
    let c = BlockPos::new(center.x, 0, center.y).chunk();
    let all: Vec<ChunkPos> = (-GEN_R..=GEN_R)
        .flat_map(|dz| (-GEN_R..=GEN_R).map(move |dx| ChunkPos::new(c.x + dx, c.z + dz)))
        .collect();
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 6))
        .unwrap_or(2);
    let gen_part = |part: &[ChunkPos]| -> Vec<(ChunkPos, ChunkColumn)> {
        part.iter()
            .map(|p| {
                let mut col = g.generate(*p);
                light_column(&mut col);
                (*p, col)
            })
            .collect()
    };
    let chunk = all.len().div_ceil(threads);
    let cols = Cols(
        std::thread::scope(|s| {
            let hs: Vec<_> = all
                .chunks(chunk)
                .map(|part| s.spawn(move || gen_part(part)))
                .collect();
            hs.into_iter()
                .flat_map(|h| h.join().unwrap_or_default())
                .collect::<Vec<_>>()
        })
        .into_iter()
        .collect(),
    );
    // Sin unir la luz entre columnas (`light_seam`): desde fuera apenas se nota y costaba
    // diez veces más que generar el trozo entero.
    let inner: Vec<ChunkPos> = all
        .iter()
        .copied()
        .filter(|p| (p.x - c.x).abs() <= MESH_R && (p.z - c.z).abs() <= MESH_R)
        .collect();
    let cols_ref = &cols;
    let mesh_part = |part: &[ChunkPos]| -> Vec<(ChunkPos, ChunkMeshes)> {
        part.iter()
            .filter_map(|p| {
                let col = cols_ref.0.get(p)?;
                let n = p.neighbors().map(|n| cols_ref.0.get(&n));
                Some((*p, mesh_column(col, n)))
            })
            .collect()
    };
    let chunk = inner.len().div_ceil(threads);
    let meshes = std::thread::scope(|s| {
        let hs: Vec<_> = inner
            .chunks(chunk)
            .map(|part| s.spawn(move || mesh_part(part)))
            .collect();
        hs.into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect::<Vec<_>>()
    });
    // Suelo: el bloque más alto que no sea hoja ni planta, con aire encima.
    let surface = |x: i32, z: i32| -> Option<(i32, bool)> {
        let p = BlockPos::new(x, 0, z);
        let col = cols.0.get(&p.chunk())?;
        let top = col.height((x & 15) as u8, (z & 15) as u8);
        // Agua encima del suelo: se busca su superficie.
        let mut y = top + 1;
        let mut wet = false;
        while block(&cols, x, y, z) == Some(WATER) {
            wet = true;
            y += 1;
        }
        Some((y, wet))
    };
    let mut ground = HashMap::new();
    let (mut dry, mut wet) = (Vec::new(), Vec::new());
    for dz in -34..=34 {
        for dx in -34..=34 {
            let (x, z) = (center.x + dx, center.y + dz);
            let Some((y, is_wet)) = surface(x, z) else {
                continue;
            };
            ground.insert(IVec2::new(x, z), y as f32);
            if dx * dx + dz * dz > 22 * 22 || dx % 2 != 0 || dz % 2 != 0 {
                continue;
            }
            let free = |dy: i32| matches!(block(&cols, x, y + dy, z), Some(b) if b == AIR);
            let below = block(&cols, x, y - 1, z);
            let p = Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5);
            if is_wet {
                wet.push(p);
            } else if free(0) && free(1) && !matches!(below, Some(LEAVES) | Some(GUAVA_LEAVES)) {
                dry.push(p);
            }
        }
    }
    let h_center = surface(center.x, center.y).map(|s| s.0).unwrap_or(70) as f32;
    // La cámara pasa por encima de todo lo que hay en su anillo, copas de árbol y guaduas
    // incluidas (las hojas no cuentan en el mapa de alturas, por eso se busca a mano).
    let canopy = |x: i32, z: i32| -> Option<f32> {
        let (y0, _) = surface(x, z)?;
        let top = (y0..y0 + 40)
            .rev()
            .find(|y| matches!(block(&cols, x, *y, z), Some(b) if b != AIR))
            .unwrap_or(y0);
        Some(top as f32 + 1.0)
    };
    let mut ring_max = h_center;
    for k in 0..40 {
        let a = k as f32 / 40.0 * std::f32::consts::TAU;
        for r in [ORBIT_R - 6.0, ORBIT_R - 3.0, ORBIT_R, ORBIT_R + 3.0] {
            let (x, z) = (
                center.x + (a.cos() * r).round() as i32,
                center.y + (a.sin() * r).round() as i32,
            );
            if let Some(y) = canopy(x, z) {
                ring_max = ring_max.max(y);
            }
        }
    }
    Scene {
        biome,
        center,
        meshes,
        cam_y: (ring_max + 3.0).max(h_center + 9.0),
        look_y: h_center + 3.0,
        ground,
        dry,
        wet,
    }
}

/// Estado del fondo: lugares, bioma actual y el siguiente que se está preparando.
#[derive(Resource)]
pub struct Panorama {
    gen_: Arc<WorldGen>,
    spots: Vec<(Biome, IVec2)>,
    next: usize,
    task: Option<Task<Scene>>,
    ready: Option<Scene>,
    shown: Option<Shown>,
}

struct Shown {
    center: Vec3,
    cam_y: f32,
    since: f32,
    ground: HashMap<IVec2, f32>,
}

/// Todo lo que forma parte del fondo (se borra al cambiar de bioma o salir del menú).
#[derive(Component)]
pub struct PanoramaPart;

/// Criatura del fondo: pasea en círculo alrededor de su sitio.
#[derive(Component)]
pub struct Walker {
    kind: MobKind,
    home: Vec3,
    radius: f32,
    speed: f32,
    phase: f32,
    fly: bool,
}

#[derive(Component)]
pub struct Fade;

#[derive(Component)]
pub struct BiomeLabel;

/// Distancia de visión que usa la niebla mientras se ve el fondo (o `None`).
#[derive(Resource, Default)]
pub struct FogOverride(pub Option<u32>);

/// Al entrar al menú: de día, niebla corta y el primer bioma en preparación.
pub fn enter_menu(
    mut commands: Commands,
    mut gt: ResMut<crate::sky::GameTime>,
    mut fog: ResMut<FogOverride>,
    pano: Option<ResMut<Panorama>>,
) {
    gt.time.ticks = MENU_TICKS;
    fog.0 = Some(MENU_FOG_VD);
    commands.spawn((
        Fade,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(Color::BLACK),
        GlobalZIndex(-20),
        Pickable::IGNORE,
    ));
    commands.spawn((
        BiomeLabel,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
        TextShadow::default(),
        Node {
            position_type: PositionType::Absolute,
            left: px(18),
            bottom: px(14),
            ..default()
        },
        GlobalZIndex(-10),
        Pickable::IGNORE,
    ));
    match pano {
        Some(mut p) => {
            p.shown = None;
            p.ready = None;
        }
        None => {
            let g = Arc::new(WorldGen::new(MENU_SEED));
            let spots = find_spots(&g, &SHOW, 192, 6144);
            commands.insert_resource(Panorama {
                gen_: g,
                spots,
                next: 0,
                task: None,
                ready: None,
                shown: None,
            });
        }
    }
}

/// Al salir del menú se quita el fondo y la niebla vuelve a la normal.
pub fn exit_menu(
    mut commands: Commands,
    mut fog: ResMut<FogOverride>,
    q: Query<Entity, Or<(With<PanoramaPart>, With<Fade>, With<BiomeLabel>)>>,
    pano: Option<ResMut<Panorama>>,
) {
    fog.0 = None;
    for e in &q {
        commands.entity(e).despawn();
    }
    if let Some(mut p) = pano {
        p.shown = None;
    }
}

/// Prepara el siguiente bioma, lo cambia cuando toca (con fundido) y mueve la cámara.
#[allow(clippy::too_many_arguments)]
pub fn run_panorama(
    mut commands: Commands,
    time: Res<Time>,
    pano: Option<ResMut<Panorama>>,
    mut origin: ResMut<crate::streaming::FloatingOrigin>,
    mats: Res<crate::render::BlockMaterials>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: Local<crate::mobs_view::MobAssets>,
    parts: Query<Entity, With<PanoramaPart>>,
    mut ui: (
        Query<&mut BackgroundColor, With<Fade>>,
        Query<&mut Text, With<BiomeLabel>>,
    ),
    mut cam: Query<&mut Transform, With<crate::session::MenuCamera>>,
) {
    let Some(mut p) = pano else { return };
    if p.spots.is_empty() {
        return;
    }
    let now = time.elapsed_secs();
    // 1. Preparar el siguiente en segundo plano.
    if p.task.is_none() && p.ready.is_none() {
        let (b, at) = p.spots[p.next % p.spots.len()];
        p.next += 1;
        let g = p.gen_.clone();
        p.task = Some(AsyncComputeTaskPool::get().spawn(async move { build_scene(&g, b, at) }));
    }
    if let Some(t) = p.task.as_mut()
        && let Some(scene) = check_ready(t)
    {
        p.task = None;
        p.ready = Some(scene);
    }
    // 2. Cambiar de bioma: al principio en cuanto haya uno, luego cada SCENE_SECS.
    let age = p.shown.as_ref().map(|s| now - s.since);
    let due = age.is_none_or(|a| a >= SCENE_SECS);
    if due && let Some(scene) = p.ready.take() {
        for e in &parts {
            commands.entity(e).despawn();
        }
        let c = BlockPos::new(scene.center.x, 0, scene.center.y).chunk();
        origin.0 = c;
        let o = c.origin();
        let to_render = |w: Vec3| Vec3::new(w.x - o.x as f32, w.y, w.z - o.z as f32);
        for (cp, m) in &scene.meshes {
            let tf = crate::streaming::chunk_transform(*cp, c);
            for (data, mat) in [
                (&m.opaque, &mats.opaque),
                (&m.cutout, &mats.cutout),
                (&m.water, &mats.water),
            ] {
                if data.is_empty() {
                    continue;
                }
                commands.spawn((
                    Mesh3d(meshes.add(crate::render::build_mesh(data))),
                    MeshMaterial3d(mat.clone()),
                    tf,
                    PanoramaPart,
                ));
            }
        }
        // Criaturas: hasta 7, repartidas entre las del bioma.
        let kinds = menu_kinds(scene.biome);
        let mut rng = (scene.center.x as u32).wrapping_mul(2_654_435_761) ^ scene.center.y as u32;
        let mut rand = move || {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            (rng % 10_000) as f32 / 10_000.0
        };
        if !kinds.is_empty() {
            for i in 0..7usize {
                let kind = kinds[i % kinds.len()];
                let def = &mob_kinds()[kind.0 as usize];
                let swim = def.movement == Movement::Swim;
                let fly = def.movement == Movement::Fly;
                let pool = if swim && !scene.wet.is_empty() {
                    &scene.wet
                } else {
                    &scene.dry
                };
                if pool.is_empty() {
                    continue;
                }
                let mut home = pool[(rand() * pool.len() as f32) as usize % pool.len()];
                if fly {
                    home.y += 5.0 + rand() * 4.0;
                }
                let at = Transform::from_translation(to_render(home));
                let e = crate::mobs_view::spawn_mob(
                    &mut commands,
                    &mut assets,
                    &mut meshes,
                    &mut materials,
                    10_000 + i as u32,
                    kind,
                    at,
                );
                commands.entity(e).insert((
                    PanoramaPart,
                    Walker {
                        kind,
                        home: to_render(home),
                        radius: 1.5 + rand() * 2.5,
                        speed: def.speed.max(0.6) * (0.5 + rand() * 0.4),
                        phase: rand() * std::f32::consts::TAU,
                        fly,
                    },
                ));
            }
        }
        if let Ok(mut t) = ui.1.single_mut() {
            t.0 = scene.biome.name_es().to_string();
        }
        let ground = scene
            .ground
            .iter()
            .map(|(k, v)| (IVec2::new(k.x - o.x, k.y - o.z), *v))
            .collect();
        p.shown = Some(Shown {
            center: Vec3::new(
                scene.center.x as f32 + 0.5 - o.x as f32,
                scene.look_y,
                scene.center.y as f32 + 0.5 - o.z as f32,
            ),
            cam_y: scene.cam_y,
            since: now,
            ground,
        });
    }
    // 3. Fundido: sale de negro al empezar y vuelve a negro antes del cambio (si el
    // siguiente ya está listo).
    let alpha = match p.shown.as_ref() {
        // Mientras se prepara el primero se ve el cielo solo.
        None => 0.0,
        Some(s) => {
            let a = now - s.since;
            let fade_in = 1.0 - (a / FADE_SECS).clamp(0.0, 1.0);
            let fade_out = if p.ready.is_some() {
                ((a - (SCENE_SECS - FADE_SECS)) / FADE_SECS).clamp(0.0, 1.0)
            } else {
                0.0
            };
            fade_in.max(fade_out)
        }
    };
    if let Ok(mut bg) = ui.0.single_mut() {
        bg.0 = Color::srgba(0.0, 0.0, 0.0, alpha);
    }
    if let Some(s) = p.shown.as_ref() {
        for mut t in &mut cam {
            *t = orbit(s.center, ORBIT_R, s.cam_y, now - s.since + 4.0);
        }
    }
}

/// Las criaturas del fondo pasean en círculo, pegadas al suelo, moviendo patas y alas.
pub fn walk_panorama(
    time: Res<Time>,
    pano: Option<Res<Panorama>>,
    mut walkers: Query<(&Walker, &crate::mobs_view::MobVisual, &mut Transform), Without<ChildOf>>,
    mut parts: Query<&mut Transform, With<ChildOf>>,
) {
    let Some(shown) = pano.as_ref().and_then(|p| p.shown.as_ref()) else {
        return;
    };
    let t = time.elapsed_secs();
    for (w, vis, mut tf) in &mut walkers {
        let ang = w.phase + t * w.speed / w.radius;
        let mut pos = w.home + Vec3::new(ang.cos(), 0.0, ang.sin()) * w.radius;
        if !w.fly
            && let Some(y) = shown
                .ground
                .get(&IVec2::new(pos.x.floor() as i32, pos.z.floor() as i32))
        {
            pos.y = *y;
        }
        // Dirección de la marcha (tangente); la criatura mira a +z.
        let dir = Vec3::new(-ang.sin(), 0.0, ang.cos());
        tf.translation = pos;
        tf.rotation = Quat::from_rotation_y(dir.x.atan2(dir.z));
        let def = &mob_kinds()[w.kind.0 as usize];
        let poses = crate::mobs_view::pose(def, MobState::Wander, w.speed, t + w.phase, 0.0, 0.0);
        for (e, pose) in vis.parts().iter().zip(poses) {
            if let Ok(mut pt) = parts.get_mut(*e) {
                *pt = pose;
            }
        }
    }
}

/// Las figuras del fondo solo corren en el menú (y hay cámara de menú).
pub fn in_menu(s: Res<State<crate::session::AppState>>) -> bool {
    *s.get() == crate::session::AppState::Menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_are_inside_their_biome() {
        let g = WorldGen::new(MENU_SEED);
        let spots = find_spots(&g, &SHOW, 192, 6144);
        assert!(spots.len() >= 6, "solo se hallaron {} biomas", spots.len());
        for (b, p) in &spots {
            assert_eq!(g.biome_at(p.x, p.y), *b);
            for (dx, dz) in [(24, 0), (-24, 0), (0, 24), (0, -24)] {
                assert_eq!(g.biome_at(p.x + dx, p.y + dz), *b, "{b:?} no rodea a {p}");
            }
        }
        // Sin repetidos y en el orden pedido.
        let order: Vec<usize> = spots
            .iter()
            .map(|(b, _)| SHOW.iter().position(|s| s == b).unwrap())
            .collect();
        assert!(order.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn menu_creatures_are_never_hostile_and_live_there() {
        for b in SHOW {
            for k in menu_kinds(b) {
                let d = &mob_kinds()[k.0 as usize];
                assert_ne!(d.category, Category::Hostile, "{}", d.key);
                assert_ne!(d.spawn.when, When::Night, "{}", d.key);
                assert!(
                    d.spawn.biomes.iter().any(|x| x == b.key()),
                    "{} en {b:?}",
                    d.key
                );
            }
        }
        assert!(!menu_kinds(Biome::CoffeeMountain).is_empty());
        assert!(menu_kinds(Biome::RedDesert).is_empty());
    }

    #[test]
    fn orbit_keeps_distance_and_looks_at_center() {
        let c = Vec3::new(10.0, 70.0, -5.0);
        for t in [0.0, 3.0, 17.5] {
            let tf = orbit(c, 30.0, 90.0, t);
            let flat = Vec2::new(tf.translation.x - c.x, tf.translation.z - c.z);
            assert!((flat.length() - 30.0).abs() < 1e-3);
            assert!((tf.translation.y - 90.0).abs() < 1e-3);
            // Mira hacia el centro.
            let to_c = (c - tf.translation).normalize();
            assert!(tf.forward().dot(to_c) > 0.99);
        }
        assert_ne!(
            orbit(c, 30.0, 90.0, 0.0).translation,
            orbit(c, 30.0, 90.0, 5.0).translation
        );
    }
}

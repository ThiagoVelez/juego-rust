//! Clima en pantalla: gotas y copos alrededor de la cámara, rayos, cielo oscuro y niebla.

use crate::player::{Player, WorldPos};
use crate::streaming::{FloatingOrigin, World};
use crate::survival::WorldExtras;
use bevy::math::DVec3;
use bevy::prelude::*;
use survivalforest_core::BlockPos;
use survivalforest_sim::weather::{Precip, precipitation};
use survivalforest_world::ChunkAccess;

/// Gotas o copos que se reciclan alrededor de la cámara.
const PARTICLES: usize = 1500;
const RADIUS: f32 = 24.0;
/// Segundos que se ve un rayo y que dura el destello del cielo.
const BOLT_SECS: f32 = 0.35;
const FLASH_SECS: f32 = 0.2;

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Niebla de montaña (0..1): siempre en el bosque de niebla, a menudo en el páramo, y en
/// cualquier bioma alto al amanecer. `day_fraction` 0 = salida del sol.
pub fn mountain_fog(biome_key: &str, y: f64, day_fraction: f32) -> f32 {
    let base = match biome_key {
        "cloud_forest" => 0.7,
        "paramo" => 0.35,
        _ => 0.0,
    };
    // Cercanía al amanecer: 1 a la salida del sol, 0 a partir de ~2 h de juego.
    let d = day_fraction.rem_euclid(1.0);
    let from_dawn = d.min(1.0 - d);
    let dawn = 1.0 - smoothstep(0.0, 0.09, from_dawn);
    let high = smoothstep(130.0, 180.0, y as f32);
    let dawn_fog = high * dawn * 0.85;
    let paramo_dawn = if biome_key == "paramo" {
        dawn * 0.4
    } else {
        0.0
    };
    (base + paramo_dawn).max(dawn_fog).clamp(0.0, 1.0)
}

/// Lo que el clima cambia en el cielo y la niebla; lo lee `sky::apply_time`.
#[derive(Resource, Default, Clone, Copy)]
pub struct WeatherLook {
    /// 0..1: cuánto se acerca la niebla.
    pub fog: f32,
    /// 0..1: cuánto se oscurece el cielo.
    pub dark: f32,
    /// 0..1: destello de un rayo.
    pub flash: f32,
}

#[derive(Component)]
pub struct Particle {
    pos: Vec3,
    seed: f32,
}

#[derive(Component)]
pub struct Bolt(f32);

#[derive(Resource)]
pub struct WeatherAssets {
    rain: Handle<Mesh>,
    snow: Handle<Mesh>,
    rain_mat: Handle<StandardMaterial>,
    snow_mat: Handle<StandardMaterial>,
    bolt_mat: Handle<StandardMaterial>,
    segment: Handle<Mesh>,
}

fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

pub fn spawn_weather(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let a = WeatherAssets {
        rain: meshes.add(Cuboid::new(0.03, 0.55, 0.03)),
        snow: meshes.add(Cuboid::new(0.09, 0.09, 0.09)),
        rain_mat: materials.add(StandardMaterial {
            base_color: Color::srgba(0.7, 0.78, 0.9, 0.55),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
        snow_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.96, 0.97, 1.0),
            unlit: true,
            ..default()
        }),
        bolt_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.92, 0.95, 1.0),
            emissive: LinearRgba::rgb(8.0, 8.5, 10.0),
            unlit: true,
            ..default()
        }),
        segment: meshes.add(Cuboid::new(0.18, 1.0, 0.18)),
    };
    for i in 0..PARTICLES {
        commands.spawn((
            Particle {
                pos: Vec3::ZERO,
                seed: hash(i as u32),
            },
            Mesh3d(a.rain.clone()),
            MeshMaterial3d(a.rain_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    commands.insert_resource(a);
    commands.insert_resource(WeatherLook::default());
}

pub fn despawn_weather(mut commands: Commands, q: Query<Entity, Or<(With<Particle>, With<Bolt>)>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Un rayo: segmentos quebrados desde el punto de impacto hacia arriba.
fn spawn_bolt(commands: &mut Commands, a: &WeatherAssets, at: Vec3, seed: u32) {
    let root = commands
        .spawn((
            Bolt(0.0),
            Transform::from_translation(at),
            Visibility::default(),
        ))
        .id();
    let mut p = Vec3::ZERO;
    for i in 0..14u32 {
        let next = Vec3::new(
            p.x + (hash(seed ^ (i * 7 + 1)) - 0.5) * 5.0,
            p.y + 4.0 + hash(seed ^ (i * 7 + 2)) * 3.0,
            p.z + (hash(seed ^ (i * 7 + 3)) - 0.5) * 5.0,
        );
        let d = next - p;
        let mid = (p + next) / 2.0;
        commands.spawn((
            Mesh3d(a.segment.clone()),
            MeshMaterial3d(a.bolt_mat.clone()),
            Transform::from_translation(mid)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize()))
                .with_scale(Vec3::new(1.0, d.length(), 1.0)),
            ChildOf(root),
        ));
        p = next;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_weather(
    mut commands: Commands,
    time: Res<Time>,
    gt: Res<crate::sky::GameTime>,
    ex: Res<WorldExtras>,
    world: Res<World>,
    origin: Res<FloatingOrigin>,
    assets: Option<Res<WeatherAssets>>,
    mut look: ResMut<WeatherLook>,
    me: Single<&WorldPos, With<Player>>,
    cam: Query<&GlobalTransform, With<Camera3d>>,
    mut parts: Query<
        (
            &mut Particle,
            &mut Transform,
            &mut Visibility,
            &mut Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<Bolt>,
    >,
    mut bolts: Query<(Entity, &mut Bolt)>,
    mut last: Local<Option<DVec3>>,
) {
    let Some(a) = assets else { return };
    let dt = time.delta_secs();
    let o = origin.0.origin();
    let feet = me.pos;
    let biome = world
        .gen_
        .biome_at(feet.x.floor() as i32, feet.z.floor() as i32);
    let w = &ex.weather;

    // Niebla, oscuridad y destello.
    let fog = mountain_fog(biome.key(), feet.y, gt.time.day_fraction()).max(w.rain * 0.35);
    look.fog = fog;
    look.dark = w.darkness();
    look.flash = match ex.last_strike {
        Some((_, age)) if age < FLASH_SECS => 1.0 - age / FLASH_SECS,
        _ => 0.0,
    };

    // Rayos.
    if let Some((pos, age)) = ex.last_strike
        && *last != Some(pos)
        && age < BOLT_SECS
    {
        *last = Some(pos);
        let at = Vec3::new(
            (pos.x - o.x as f64) as f32,
            pos.y as f32,
            (pos.z - o.z as f64) as f32,
        );
        spawn_bolt(
            &mut commands,
            &a,
            at,
            (pos.x as i32 as u32).wrapping_mul(31) ^ pos.z as i32 as u32,
        );
    }
    for (e, mut b) in &mut bolts {
        b.0 += dt;
        if b.0 > BOLT_SECS {
            commands.entity(e).despawn();
        }
    }

    // Gotas y copos.
    let Some(cam) = cam.iter().next() else { return };
    let c = cam.translation();
    let kind = precipitation(biome, feet.y as i32);
    let active = if kind == Precip::None {
        0
    } else {
        (w.rain * PARTICLES as f32) as usize
    };
    let snow = kind == Precip::Snow;
    let fall = if snow { 2.2 } else { 16.0 };
    let t = time.elapsed_secs();
    for (i, (mut p, mut tf, mut vis, mut mesh, mut mat)) in parts.iter_mut().enumerate() {
        if i >= active {
            *vis = Visibility::Hidden;
            continue;
        }
        let want = if snow { &a.snow } else { &a.rain };
        if mesh.0 != *want {
            mesh.0 = want.clone();
            mat.0 = if snow {
                a.snow_mat.clone()
            } else {
                a.rain_mat.clone()
            };
        }
        p.pos.y -= fall * dt;
        if snow {
            p.pos.x += (t * 1.3 + p.seed * 40.0).sin() * 0.4 * dt;
        }
        let rel = p.pos - c;
        let out = rel.y < -12.0 || Vec2::new(rel.x, rel.z).length() > RADIUS;
        // Bajo techo (o dentro del terreno) no hay lluvia.
        let wx = (p.pos.x as f64 + o.x as f64).floor() as i32;
        let wz = (p.pos.z as f64 + o.z as f64).floor() as i32;
        let roof = world
            .column(BlockPos::new(wx, 0, wz).chunk())
            .map(|col| {
                let l = BlockPos::new(wx, 0, wz).local();
                col.height(l.x, l.z) as f32
            })
            .unwrap_or(f32::MAX);
        if out || p.pos.y < roof + 1.0 {
            let ang = hash((i as u32) ^ (t * 60.0) as u32) * std::f32::consts::TAU;
            let r = RADIUS * hash((i as u32).wrapping_mul(3) ^ (t * 37.0) as u32).sqrt();
            p.pos = c + Vec3::new(ang.cos() * r, 6.0 + p.seed * 14.0, ang.sin() * r);
        }
        let hidden = p.pos.y < roof + 1.0;
        *vis = if hidden {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        tf.translation = p.pos;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_forest_always_foggy() {
        for f in [0.0, 0.25, 0.5, 0.75] {
            assert!(mountain_fog("cloud_forest", 80.0, f) > 0.5);
        }
    }

    #[test]
    fn high_mountain_at_dawn_is_foggy() {
        assert!(mountain_fog("coffee_mountain", 200.0, 0.01) > 0.5);
        assert!(mountain_fog("coffee_mountain", 200.0, 0.25) < 0.2);
        assert!(mountain_fog("coffee_mountain", 70.0, 0.01) < 0.2);
    }

    #[test]
    fn desert_noon_clear() {
        assert_eq!(mountain_fog("red_desert", 70.0, 0.25), 0.0);
    }
}

//! Dibuja las criaturas: una caja por parte del cuerpo con los colores de sus datos, rasgos
//! (ojos, manchas, anteojos, pico) como cajas finas encima y animación procedural.

use crate::player::{Player, WorldPos};
use crate::streaming::FloatingOrigin;
use crate::survival::WorldExtras;
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;
use survivalforest_core::mob::{BodyPart, Joint, MarkKind, MobDef, MobKind, Movement, mob_kind};
use survivalforest_sim::mobs::{MobId, MobState};

/// Más allá de esta distancia las criaturas no se animan.
const ANIM_RANGE: f64 = 48.0;
/// Segundos que dura la caída al morir.
const DEATH_SECS: f32 = 0.6;

/// Postura de cada parte del cuerpo (en el espacio de la criatura: pies en el origen,
/// mirando a +z) para el estado, la velocidad, el tiempo, el daño y la muerte (0..1).
pub fn pose(
    def: &MobDef,
    state: MobState,
    speed: f32,
    t: f32,
    hurt: f32,
    dying: f32,
) -> Vec<Transform> {
    let _ = hurt;
    let moving = (speed / def.speed.max(0.1)).clamp(0.0, 1.5);
    let w = 5.0 + speed * 2.5;
    let swing = (t * w).sin() * 0.55 * moving;
    let bob = if moving > 0.05 {
        (t * w).sin().abs() * 0.03
    } else {
        0.0
    };
    let flying = def.movement == Movement::Fly;
    let tumble = Quat::from_rotation_z(dying.clamp(0.0, 1.0) * FRAC_PI_2);
    def.body
        .iter()
        .map(|p| {
            let o = Vec3::from_array(p.offset) + Vec3::Y * bob;
            let s = Vec3::from_array(p.size);
            let (rot, pivot) = joint(p, state, swing, t, flying, s);
            // Gira alrededor del pivote (por ejemplo la cadera para las patas).
            let center = o + pivot + rot * -pivot;
            Transform {
                translation: tumble * center,
                rotation: tumble * rot,
                scale: Vec3::ONE,
            }
        })
        .collect()
}

/// Giro de una articulación y su pivote respecto al centro de la parte.
fn joint(p: &BodyPart, state: MobState, swing: f32, t: f32, flying: bool, s: Vec3) -> (Quat, Vec3) {
    let top = Vec3::Y * (s.y / 2.0);
    match p.joint {
        Joint::Fixed => (Quat::IDENTITY, Vec3::ZERO),
        Joint::LegFront => (Quat::from_rotation_x(swing), top),
        Joint::LegBack => (Quat::from_rotation_x(-swing), top),
        Joint::Head => {
            let nod = if state == MobState::Eat {
                0.5
            } else {
                (t * 1.3).sin() * 0.08
            };
            (Quat::from_rotation_x(nod), -Vec3::Z * (s.z / 2.0))
        }
        Joint::Wing => {
            let side = if p.offset[0] < 0.0 { -1.0 } else { 1.0 };
            let a = if flying {
                (t * 14.0).sin() * 0.9
            } else {
                (t * 2.0).sin() * 0.05
            };
            (
                Quat::from_rotation_z(-side * a),
                Vec3::X * (-side * s.x / 2.0) + top,
            )
        }
        Joint::Tail => (
            Quat::from_rotation_y((t * 3.0).sin() * 0.3),
            Vec3::Z * (s.z / 2.0),
        ),
    }
}

#[derive(Component)]
pub struct MobVisual {
    id: MobId,
    kind: MobKind,
    parts: Vec<Entity>,
    mats: Vec<Handle<StandardMaterial>>,
}

impl MobVisual {
    /// Las partes del cuerpo, en el orden de `MobDef::body`.
    pub(crate) fn parts(&self) -> &[Entity] {
        &self.parts
    }
}

/// Criatura que ya no está en la simulación: cae de lado y desaparece.
#[derive(Component)]
pub struct MobDying(f32);

#[derive(Default)]
pub struct MobAssets {
    meshes: HashMap<(MobKind, usize), Handle<Mesh>>,
    mats: HashMap<(MobKind, usize), Handle<StandardMaterial>>,
    hurt: Option<Handle<StandardMaterial>>,
    ents: HashMap<MobId, Entity>,
}

fn color(c: [u8; 3]) -> Color {
    Color::srgb_u8(c[0], c[1], c[2])
}

/// Cajas finas de los rasgos sobre una parte de tamaño `s`: (centro, tamaño).
fn mark_boxes(kind: MarkKind, s: Vec3) -> Vec<(Vec3, Vec3)> {
    let front = s.z / 2.0 + 0.006;
    let e = s.x.min(s.y) * 0.18;
    match kind {
        MarkKind::Eyes | MarkKind::GlowEyes => [-1.0, 1.0]
            .iter()
            .map(|sx| {
                (
                    Vec3::new(sx * s.x * 0.25, s.y * 0.15, front),
                    Vec3::new(e, e, 0.02),
                )
            })
            .collect(),
        MarkKind::Glasses => [-1.0, 1.0]
            .iter()
            .map(|sx| {
                (
                    Vec3::new(sx * s.x * 0.25, s.y * 0.15, front - 0.004),
                    Vec3::new(e * 1.9, e * 1.9, 0.02),
                )
            })
            .collect(),
        MarkKind::Beak => vec![(
            Vec3::new(0.0, -s.y * 0.1, s.z / 2.0 + s.z * 0.18),
            Vec3::new(s.x * 0.3, s.y * 0.22, s.z * 0.36),
        )],
        MarkKind::Spots => [(-0.25, -0.2), (0.2, 0.15), (-0.05, 0.3)]
            .iter()
            .map(|(x, z)| {
                (
                    Vec3::new(x * s.x, s.y / 2.0 + 0.006, z * s.z),
                    Vec3::new(s.x * 0.28, 0.02, s.z * 0.22),
                )
            })
            .collect(),
        MarkKind::Stripes => [-0.3, 0.0, 0.3]
            .iter()
            .map(|z| {
                (
                    Vec3::new(0.0, 0.0, z * s.z),
                    Vec3::new(s.x + 0.012, s.y + 0.012, s.z * 0.08),
                )
            })
            .collect(),
    }
}

pub(crate) fn spawn_mob(
    commands: &mut Commands,
    assets: &mut MobAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    id: MobId,
    kind: MobKind,
    at: Transform,
) -> Entity {
    let def = mob_kind(kind);
    let root = commands.spawn((at, Visibility::default())).id();
    let mut parts = Vec::new();
    let mut mats = Vec::new();
    for (i, p) in def.body.iter().enumerate() {
        let mesh = assets
            .meshes
            .entry((kind, i))
            .or_insert_with(|| meshes.add(Cuboid::from_size(Vec3::from_array(p.size))))
            .clone();
        let mat = assets
            .mats
            .entry((kind, i))
            .or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: color(p.color),
                    perceptual_roughness: 0.9,
                    ..default()
                })
            })
            .clone();
        let e = commands
            .spawn((
                Mesh3d(mesh),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(Vec3::from_array(p.offset)),
                ChildOf(root),
            ))
            .id();
        for m in def.marks.iter().filter(|m| m.part == p.name) {
            let glow = m.kind == MarkKind::GlowEyes;
            let mm = materials.add(StandardMaterial {
                base_color: color(m.color),
                emissive: if glow {
                    color(m.color).to_linear() * 3.0
                } else {
                    LinearRgba::BLACK
                },
                unlit: glow,
                perceptual_roughness: 0.8,
                ..default()
            });
            for (c, s) in mark_boxes(m.kind, Vec3::from_array(p.size)) {
                commands.spawn((
                    Mesh3d(meshes.add(Cuboid::from_size(s))),
                    MeshMaterial3d(mm.clone()),
                    Transform::from_translation(c),
                    ChildOf(e),
                ));
            }
        }
        parts.push(e);
        mats.push(mat);
    }
    commands.entity(root).insert(MobVisual {
        id,
        kind,
        parts,
        mats,
    });
    root
}

#[allow(clippy::too_many_arguments)]
pub fn sync_mobs(
    mut commands: Commands,
    time: Res<Time>,
    ex: Res<WorldExtras>,
    origin: Res<FloatingOrigin>,
    me: Single<&WorldPos, With<Player>>,
    mut assets: Local<MobAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut roots: Query<(Entity, &MobVisual, &mut Transform, Option<&mut MobDying>), Without<ChildOf>>,
    mut parts: Query<(&mut Transform, &mut MeshMaterial3d<StandardMaterial>), With<ChildOf>>,
) {
    let hurt = assets
        .hurt
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.9, 0.25, 0.2),
                ..default()
            })
        })
        .clone();
    let o = origin.0.origin();
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let mut alive = HashSet::new();
    for m in &ex.mobs.list {
        alive.insert(m.id);
        let target = Vec3::new(
            (m.pos.x - o.x as f64) as f32,
            m.pos.y as f32,
            (m.pos.z - o.z as f64) as f32,
        );
        let scale = if m.baby() { 0.5 } else { 1.0 };
        let rot = Quat::from_rotation_y(m.yaw);
        let ent = match assets.ents.get(&m.id) {
            Some(e) if roots.contains(*e) => *e,
            _ => {
                let at = Transform::from_translation(target)
                    .with_rotation(rot)
                    .with_scale(Vec3::splat(scale));
                let e = spawn_mob(
                    &mut commands,
                    &mut assets,
                    &mut meshes,
                    &mut materials,
                    m.id,
                    m.kind,
                    at,
                );
                assets.ents.insert(m.id, e);
                continue;
            }
        };
        let Ok((_, vis, mut tf, _)) = roots.get_mut(ent) else {
            continue;
        };
        // Suaviza entre los ticks de 20 Hz.
        let k = (dt * 15.0).min(1.0);
        tf.translation = tf.translation.lerp(target, k);
        tf.rotation = tf.rotation.slerp(rot, k);
        tf.scale = Vec3::splat(scale);
        if m.pos.distance(me.pos) > ANIM_RANGE {
            continue;
        }
        let speed = Vec2::new(m.vel.x as f32, m.vel.z as f32).length();
        let def = mob_kind(m.kind);
        let poses = pose(def, m.state, speed, now + m.id as f32 * 0.37, m.hurt_t, 0.0);
        for ((e, p), base) in vis.parts.iter().zip(poses).zip(&vis.mats) {
            if let Ok((mut t, mut mat)) = parts.get_mut(*e) {
                *t = p;
                let want = if m.hurt_t > 0.0 { &hurt } else { base };
                if mat.0 != *want {
                    mat.0 = want.clone();
                }
            }
        }
    }
    // Las que ya no están: caen de lado y desaparecen.
    for (e, vis, _, dying) in &mut roots {
        if alive.contains(&vis.id) {
            continue;
        }
        let t = match dying {
            Some(mut d) => {
                d.0 += dt;
                d.0
            }
            None => {
                commands.entity(e).insert(MobDying(0.0));
                assets.ents.remove(&vis.id);
                0.0
            }
        };
        if t > DEATH_SECS + 0.4 {
            commands.entity(e).despawn();
            continue;
        }
        let poses = pose(
            mob_kind(vis.kind),
            MobState::Idle,
            0.0,
            now,
            0.0,
            t / DEATH_SECS,
        );
        for (part, p) in vis.parts.iter().zip(poses) {
            if let Ok((mut tf, mut mat)) = parts.get_mut(*part) {
                *tf = p;
                if mat.0 != hurt {
                    mat.0 = hurt.clone();
                }
            }
        }
    }
}

/// Al salir del mundo se quitan todas.
pub fn despawn_mobs(mut commands: Commands, q: Query<Entity, With<MobVisual>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use survivalforest_core::mob::mob_by_key;

    fn cow() -> &'static MobDef {
        mob_kind(mob_by_key("paramo_cow").unwrap())
    }

    fn part(def: &MobDef, name: &str) -> usize {
        def.body.iter().position(|p| p.name == name).unwrap()
    }

    #[test]
    fn legs_still_when_standing() {
        let d = cow();
        let p = pose(d, MobState::Idle, 0.0, 1.3, 0.0, 0.0);
        for (i, bp) in d.body.iter().enumerate() {
            if matches!(bp.joint, Joint::LegFront | Joint::LegBack) {
                assert!(
                    p[i].rotation.angle_between(Quat::IDENTITY) < 1e-4,
                    "{}",
                    bp.name
                );
            }
        }
    }

    #[test]
    fn front_and_back_legs_in_counterphase() {
        let d = cow();
        let p = pose(d, MobState::Wander, d.speed, 0.4, 0.0, 0.0);
        let (front, back) = (p[part(d, "leg0")].rotation, p[part(d, "leg1")].rotation);
        let (ax_f, a_f) = front.to_axis_angle();
        let (ax_b, a_b) = back.to_axis_angle();
        assert!(a_f > 0.05 && a_b > 0.05);
        assert!((ax_f.x * a_f) * (ax_b.x * a_b) < 0.0, "contrafase");
    }

    #[test]
    fn dying_tumbles_ninety_degrees() {
        let d = cow();
        let p = pose(d, MobState::Idle, 0.0, 0.0, 0.0, 1.0);
        let body = p[part(d, "body")].rotation;
        assert!(body.angle_between(Quat::from_rotation_z(FRAC_PI_2)) < 1e-3);
    }

    #[test]
    fn one_pose_per_part_for_every_species() {
        for def in survivalforest_core::mob::mob_kinds() {
            assert_eq!(
                pose(def, MobState::Chase, def.run_speed, 2.0, 0.0, 0.3).len(),
                def.body.len()
            );
        }
    }
}

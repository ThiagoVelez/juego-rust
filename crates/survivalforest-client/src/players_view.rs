//! Otros jugadores de la partida LAN: figura de bloques con camisa de color, nombre encima y
//! un cubo en la mano con el color del objeto; además, la línea «Red» de F3 y los avisos.

use crate::net_host::{NetRole, Notices};
use crate::streaming::FloatingOrigin;
use bevy::math::DVec3;
use bevy::prelude::*;
use std::collections::HashMap;
use survivalforest_net::MAX_PLAYERS;

/// Los 8 colores de camisa.
pub const SHIRTS: [Color; 8] = [
    Color::srgb(0.80, 0.22, 0.20),
    Color::srgb(0.20, 0.45, 0.80),
    Color::srgb(0.25, 0.62, 0.30),
    Color::srgb(0.90, 0.70, 0.15),
    Color::srgb(0.55, 0.30, 0.70),
    Color::srgb(0.95, 0.50, 0.15),
    Color::srgb(0.15, 0.65, 0.65),
    Color::srgb(0.85, 0.40, 0.60),
];

/// Color de camisa de un nombre: siempre el mismo para el mismo nombre.
pub fn shirt_color(name: &str) -> Color {
    let h = name.to_lowercase().bytes().fold(0x811C_9DC5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    });
    SHIRTS[(h % SHIRTS.len() as u32) as usize]
}

/// Lo que dice la línea «Red» de F3.
#[derive(Clone, Debug, PartialEq)]
pub enum NetSummary {
    Offline,
    Host { players: usize },
    Remote { host: String },
}

pub fn summary(n: &NetRole) -> NetSummary {
    match n {
        NetRole::Offline => NetSummary::Offline,
        NetRole::Host(h) => NetSummary::Host {
            players: h.players(),
        },
        NetRole::Remote(r) => NetSummary::Remote {
            host: r.peer().ip().to_string(),
        },
    }
}

pub fn net_line(s: &NetSummary) -> String {
    match s {
        NetSummary::Offline => "Red: un jugador".to_string(),
        NetSummary::Host { players } => format!("Red: anfitrión ({players}/{MAX_PLAYERS})"),
        NetSummary::Remote { host } => format!("Red: cliente de {host}"),
    }
}

/// Otro jugador en este frame (posición ya interpolada).
#[derive(Clone, Debug)]
pub struct Other {
    pub id: u32,
    pub name: String,
    pub pos: DVec3,
    pub yaw: f32,
    pub held: Option<u16>,
    pub alive: bool,
}

/// Los demás jugadores, para las figuras, los nombres y el minimapa.
#[derive(Resource, Default)]
pub struct OtherPlayers(pub Vec<Other>);

pub fn collect_others(time: Res<Time<Real>>, net: Res<NetRole>, mut out: ResMut<OtherPlayers>) {
    let now = time.elapsed_secs_f64();
    out.0 = match &*net {
        NetRole::Offline => Vec::new(),
        NetRole::Host(h) => h
            .remotes
            .values()
            .map(|r| Other {
                id: r.id,
                name: r.name.clone(),
                pos: r.pos,
                yaw: r.yaw,
                held: r.held.map(|i| i.0),
                alive: r.alive,
            })
            .collect(),
        NetRole::Remote(r) => r
            .players
            .iter()
            .filter(|(id, _)| **id != r.player_id)
            .filter_map(|(id, f)| {
                Some(Other {
                    id: *id,
                    name: f.name.clone(),
                    pos: f.pos.sample(now)?,
                    yaw: f.yaw,
                    held: f.held,
                    alive: f.alive,
                })
            })
            .collect(),
    };
}

#[derive(Component)]
pub struct Figure {
    id: u32,
    last: Vec3,
    walk: f32,
    held: Option<u16>,
    /// Brazo izquierdo, derecho, pierna izquierda, derecha y cubo de la mano.
    parts: [Entity; 5],
}

#[derive(Component)]
pub struct NameTag(u32);

#[derive(Component)]
pub struct NoticeText;

/// Color medio del icono de un objeto (para el cubo de la mano).
fn item_color(id: u16) -> Color {
    let key = survivalforest_core::item::items()
        .get(id as usize)
        .map(|d| d.key.as_str())
        .unwrap_or("");
    let tile = crate::icons::item_icon(key);
    let (mut sum, mut n) = ([0u32; 3], 0u32);
    for px in tile.iter().flat_map(|t| t.chunks(4)) {
        if px.len() == 4 && px[3] > 0 {
            for k in 0..3 {
                sum[k] += px[k] as u32;
            }
            n += 1;
        }
    }
    if n == 0 {
        return Color::srgb(0.6, 0.5, 0.4);
    }
    Color::srgb_u8((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8)
}

/// Cajas de la figura: (centro, tamaño, pivote relativo al centro). Mira hacia -z.
const HEAD: (Vec3, Vec3) = (Vec3::new(0.0, 1.75, 0.0), Vec3::splat(0.5));
const BODY: (Vec3, Vec3) = (Vec3::new(0.0, 1.125, 0.0), Vec3::new(0.5, 0.75, 0.25));
const LIMB: Vec3 = Vec3::new(0.25, 0.75, 0.25);

fn spawn_figure(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    o: &Other,
    at: Vec3,
) -> Entity {
    let mat = |m: &mut Assets<StandardMaterial>, c: Color| {
        m.add(StandardMaterial {
            base_color: c,
            // Un poco de luz propia para que la camisa se distinga también a contraluz.
            emissive: c.to_linear() * 0.35,
            perceptual_roughness: 0.9,
            ..default()
        })
    };
    let skin = mat(mats, Color::srgb(0.85, 0.66, 0.50));
    let shirt = mat(mats, shirt_color(&o.name));
    let pants = mat(mats, Color::srgb(0.22, 0.25, 0.40));
    let dark = mat(mats, Color::srgb(0.1, 0.08, 0.06));
    let held = mat(
        mats,
        o.held.map(item_color).unwrap_or(Color::srgb(0.6, 0.5, 0.4)),
    );
    let cube = |m: &mut Assets<Mesh>, s: Vec3| m.add(Cuboid::new(s.x, s.y, s.z));
    let root = commands
        .spawn((Transform::from_translation(at), Visibility::Visible))
        .id();
    let child =
        |commands: &mut Commands, mesh: Handle<Mesh>, m: Handle<StandardMaterial>, t: Vec3| {
            let e = commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(m),
                    Transform::from_translation(t),
                ))
                .id();
            commands.entity(root).add_child(e);
            e
        };
    child(commands, cube(meshes, HEAD.1), skin.clone(), HEAD.0);
    child(commands, cube(meshes, BODY.1), shirt.clone(), BODY.0);
    // Ojos en la cara (-z).
    for x in [-0.12, 0.12] {
        child(
            commands,
            cube(meshes, Vec3::new(0.08, 0.08, 0.02)),
            dark.clone(),
            HEAD.0 + Vec3::new(x, 0.03, -0.26),
        );
    }
    let arm_l = child(commands, cube(meshes, LIMB), shirt.clone(), Vec3::ZERO);
    let arm_r = child(commands, cube(meshes, LIMB), shirt, Vec3::ZERO);
    let leg_l = child(commands, cube(meshes, LIMB), pants.clone(), Vec3::ZERO);
    let leg_r = child(commands, cube(meshes, LIMB), pants, Vec3::ZERO);
    let hand = child(commands, cube(meshes, Vec3::splat(0.2)), held, Vec3::ZERO);
    commands.entity(root).insert(Figure {
        id: o.id,
        last: at,
        walk: 0.0,
        held: o.held,
        parts: [arm_l, arm_r, leg_l, leg_r, hand],
    });
    root
}

/// Postura de una extremidad colgada de `pivot` y girada `a` en x: su transformación.
fn limb(pivot: Vec3, a: f32) -> Transform {
    let rot = Quat::from_rotation_x(a);
    Transform::from_translation(pivot + rot * Vec3::new(0.0, -LIMB.y / 2.0, 0.0)).with_rotation(rot)
}

/// Crea, mueve y anima las figuras de los demás jugadores y sus nombres.
#[allow(clippy::too_many_arguments)]
pub fn sync_players(
    mut commands: Commands,
    time: Res<Time>,
    others: Res<OtherPlayers>,
    origin: Res<FloatingOrigin>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut figs: Query<(Entity, &mut Figure, &mut Transform, &mut Visibility), Without<ChildOf>>,
    mut parts: Query<&mut Transform, With<ChildOf>>,
    mut tags: Query<(Entity, &NameTag, &mut Node, &mut Visibility), Without<Figure>>,
    cam: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
) {
    let o = origin.0.origin();
    let dt = time.delta_secs().max(1e-4);
    let mut have: HashMap<u32, Entity> = figs.iter().map(|(e, f, _, _)| (f.id, e)).collect();
    let cam = cam.iter().find(|(c, _)| c.is_active);
    let mut tag_of: HashMap<u32, Entity> = tags.iter().map(|(e, t, _, _)| (t.0, e)).collect();
    for p in &others.0 {
        let at = Vec3::new(
            (p.pos.x - o.x as f64) as f32,
            p.pos.y as f32,
            (p.pos.z - o.z as f64) as f32,
        );
        // Si cambió lo que lleva en la mano se vuelve a crear (cambia el color del cubo).
        let stale = have
            .get(&p.id)
            .and_then(|e| figs.get(*e).ok())
            .is_some_and(|(_, f, _, _)| f.held != p.held);
        if stale && let Some(e) = have.remove(&p.id) {
            commands.entity(e).despawn();
        }
        let Some(&e) = have.get(&p.id) else {
            spawn_figure(&mut commands, &mut meshes, &mut mats, p, at);
            continue;
        };
        have.remove(&p.id);
        let Ok((_, mut f, mut tf, mut vis)) = figs.get_mut(e) else {
            continue;
        };
        *vis = if p.alive {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        let speed = Vec2::new(at.x - f.last.x, at.z - f.last.z).length() / dt;
        f.last = at;
        let moving = (speed / 4.3).clamp(0.0, 1.2);
        f.walk += dt * (4.0 + speed * 2.0) * if moving > 0.05 { 1.0 } else { 0.0 };
        let swing = f.walk.sin() * 0.7 * moving;
        tf.translation = at;
        // El jugador mira hacia -z girado `yaw` (igual que su cámara).
        tf.rotation = Quat::from_rotation_y(p.yaw);
        let poses = [
            limb(Vec3::new(-0.375, 1.5, 0.0), swing),
            limb(Vec3::new(0.375, 1.5, 0.0), -swing - 0.25),
            limb(Vec3::new(-0.125, 0.75, 0.0), -swing),
            limb(Vec3::new(0.125, 0.75, 0.0), swing),
        ];
        for (k, pose) in poses.into_iter().enumerate() {
            if let Ok(mut t) = parts.get_mut(f.parts[k]) {
                *t = pose;
            }
        }
        // El cubo en la mano derecha, al final del brazo.
        let arm = limb(Vec3::new(0.375, 1.5, 0.0), -swing - 0.25);
        if let Ok(mut t) = parts.get_mut(f.parts[4]) {
            t.translation = arm.translation + arm.rotation * Vec3::new(0.0, -0.4, -0.15);
            t.rotation = arm.rotation;
            t.scale = Vec3::splat(if p.held.is_some() { 1.0 } else { 0.0 });
        }
        // Nombre encima de la cabeza.
        let tag = match tag_of.remove(&p.id) {
            Some(t) => t,
            None => {
                commands.spawn((
                    NameTag(p.id),
                    Text::new(p.name.clone()),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
                    Node {
                        position_type: PositionType::Absolute,
                        padding: UiRect::axes(px(6), px(2)),
                        ..default()
                    },
                    GlobalZIndex(5),
                    Visibility::Hidden,
                ));
                continue;
            }
        };
        if let Ok((_, _, mut node, mut v)) = tags.get_mut(tag) {
            let head = at + Vec3::Y * 2.35;
            match cam.and_then(|(c, g)| c.world_to_viewport(g, head).ok()) {
                Some(sp)
                    if p.alive
                        && cam.is_some_and(|(_, g)| g.translation().distance(head) < 64.0) =>
                {
                    node.left = px(sp.x - 4.0 * p.name.chars().count() as f32 - 6.0);
                    node.top = px(sp.y - 12.0);
                    *v = Visibility::Visible;
                }
                _ => *v = Visibility::Hidden,
            }
        }
    }
    for (_, e) in have {
        commands.entity(e).despawn();
    }
    for (_, e) in tag_of {
        commands.entity(e).despawn();
    }
}

/// Las figuras se ven jugando y en pausa.
pub fn in_world(s: Res<State<crate::AppState>>) -> bool {
    matches!(s.get(), crate::AppState::InGame | crate::AppState::Paused)
}

/// Avisos de entrada y salida arriba a la izquierda (unos 5 segundos).
pub fn show_notices(
    mut commands: Commands,
    notices: Res<Notices>,
    mut q: Query<&mut Text, With<NoticeText>>,
) {
    let text = notices
        .0
        .iter()
        .map(|(s, _)| s.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    match q.single_mut() {
        Ok(mut t) => {
            if t.0 != text {
                t.0 = text;
            }
        }
        Err(_) => {
            commands.spawn((
                NoticeText,
                Text::new(text),
                TextFont {
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.97, 0.85)),
                TextShadow::default(),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(14),
                    top: px(14),
                    ..default()
                },
                GlobalZIndex(6),
            ));
        }
    }
}

/// Al salir del mundo se quitan figuras, nombres y avisos.
pub fn despawn_players(
    mut commands: Commands,
    q: Query<Entity, Or<(With<Figure>, With<NameTag>, With<NoticeText>)>>,
    mut notices: ResMut<Notices>,
) {
    for e in &q {
        commands.entity(e).despawn();
    }
    notices.0.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shirt_color_stable() {
        assert_eq!(shirt_color("Ana"), shirt_color("Ana"));
        let all: std::collections::HashSet<String> = [
            "Ana",
            "Luis",
            "Marta",
            "Jugador123",
            "Pedro",
            "Sofía",
            "Tomás",
            "Eva",
            "Juan",
            "Rosa",
        ]
        .iter()
        .map(|n| format!("{:?}", shirt_color(n)))
        .collect();
        assert!(all.len() >= 3, "los nombres reparten colores");
        assert!(all.len() <= SHIRTS.len());
    }

    #[test]
    fn net_line_offline() {
        assert_eq!(net_line(&NetSummary::Offline), "Red: un jugador");
    }

    #[test]
    fn net_line_host() {
        assert_eq!(
            net_line(&NetSummary::Host { players: 3 }),
            "Red: anfitrión (3/10)"
        );
        assert_eq!(
            net_line(&NetSummary::Remote {
                host: "192.168.1.5".into()
            }),
            "Red: cliente de 192.168.1.5"
        );
    }
}

//! Panel «qué estoy mirando», arriba en el centro.

use crate::interact::Target;
use crate::player::{Mode, Player, WorldPos};
use crate::screens::{GameScreen, ScreenState};
use crate::settings::Settings;
use crate::streaming::World;
use crate::survival::{PlayerState, WorldExtras};
use bevy::math::DVec3;
use bevy::prelude::*;
use survivalforest_core::GameMode;
use survivalforest_sim::look::{LookInfo, describe_block, describe_mob};
use survivalforest_sim::mining::break_time;
use survivalforest_sim::mobs::combat::pick_target;
use survivalforest_sim::physics::EYE_HEIGHT;
use survivalforest_world::light::ChunkAccess;

const INK: Color = Color::srgb(1.0, 0.95, 0.86);
const RED: Color = Color::srgb(1.0, 0.45, 0.38);
const GREY: Color = Color::srgb(0.7, 0.7, 0.7);

#[derive(Component)]
pub struct LookRoot;
#[derive(Component)]
pub struct LookTitle;
#[derive(Component)]
pub struct LookLines;
#[derive(Component)]
pub struct LookBar;
#[derive(Component)]
pub struct LookOrigin;

fn text(size: f32, color: Color) -> impl Bundle {
    (
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

pub fn spawn_look(mut commands: Commands) {
    commands
        .spawn((
            LookRoot,
            Node {
                position_type: PositionType::Absolute,
                top: px(74),
                left: percent(50),
                margin: UiRect::left(px(-130)),
                width: px(260),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(2),
                padding: UiRect::axes(px(10), px(6)),
                border_radius: BorderRadius::all(px(8)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            Visibility::Hidden,
            GlobalZIndex(5),
        ))
        .with_children(|c| {
            c.spawn((LookTitle, text(17.0, INK)));
            c.spawn((LookLines, text(13.0, INK)));
            c.spawn((
                Node {
                    width: px(160),
                    height: px(6),
                    ..default()
                },
                BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.2)),
            ))
            .with_children(|b| {
                b.spawn((
                    LookBar,
                    Node {
                        width: percent(100),
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.85, 0.2, 0.2)),
                ));
            });
            c.spawn((LookOrigin, text(11.0, GREY)));
        });
}

pub fn despawn_look(mut commands: Commands, q: Query<Entity, With<LookRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Qué se mira ahora: la criatura si está más cerca que el bloque.
fn current(
    world: &World,
    target: &Target,
    st: &PlayerState,
    ex: &WorldExtras,
    mode: GameMode,
    p: &Player,
    wp: &WorldPos,
) -> Option<LookInfo> {
    let eye = wp.pos + DVec3::new(0.0, EYE_HEIGHT, 0.0);
    let look = Quat::from_euler(EulerRot::YXZ, p.yaw, p.pitch, 0.0) * Vec3::NEG_Z;
    let look = DVec3::new(look.x as f64, look.y as f64, look.z as f64);
    let reach = target.0.map(|h| h.dist).unwrap_or(0.0).max(5.0);
    if let Some(id) = pick_target(ex.mobs.raycast(eye, look, reach), target.0.map(|h| h.dist))
        && let Some(m) = ex.mobs.get(id)
    {
        return Some(describe_mob(m));
    }
    let hit = target.0?;
    let b = world.block_at(hit.block)?;
    let held = st.inv.held();
    let progress = match st.breaking {
        Some((pos, t)) if pos == hit.block => break_time(b, held, mode)
            .filter(|n| *n > 0.0)
            .map(|n| t / n),
        _ => None,
    };
    Some(describe_block(b, held, mode, progress))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_look(
    settings: Res<Settings>,
    world: Res<World>,
    target: Res<Target>,
    st: Res<PlayerState>,
    ex: Res<WorldExtras>,
    mode: Res<Mode>,
    ss: Res<ScreenState>,
    player: Single<(&Player, &WorldPos)>,
    mut root: Query<&mut Visibility, With<LookRoot>>,
    mut title: Query<&mut Text, (With<LookTitle>, Without<LookLines>, Without<LookOrigin>)>,
    mut lines: Query<
        (&mut Text, &mut TextColor),
        (With<LookLines>, Without<LookTitle>, Without<LookOrigin>),
    >,
    mut origin: Query<&mut Text, (With<LookOrigin>, Without<LookTitle>, Without<LookLines>)>,
    mut bar: Query<(&mut Node, &ChildOf), With<LookBar>>,
    mut bar_bg: Query<&mut Visibility, (Without<LookRoot>, Without<LookBar>)>,
) {
    let (p, wp) = *player;
    let info = (settings.info_panel && ss.screen == GameScreen::None && !st.dead)
        .then(|| current(&world, &target, &st, &ex, mode.0, p, wp))
        .flatten();
    let Ok(mut vis) = root.single_mut() else {
        return;
    };
    let Some(info) = info else {
        *vis = Visibility::Hidden;
        return;
    };
    *vis = Visibility::Inherited;
    if let Ok(mut t) = title.single_mut() {
        t.0 = info.title.clone();
    }
    if let Ok((mut t, mut c)) = lines.single_mut() {
        t.0 = info
            .lines
            .iter()
            .map(|(l, _)| l.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        c.0 = if info.lines.iter().any(|(_, red)| *red) {
            RED
        } else {
            INK
        };
    }
    if let Ok(mut t) = origin.single_mut() {
        t.0 = info.origin.to_string();
    }
    if let Ok((mut n, parent)) = bar.single_mut() {
        if let Ok(mut v) = bar_bg.get_mut(parent.parent()) {
            *v = if info.bar.is_some() {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        if let Some((a, m)) = info.bar {
            n.width = percent(100.0 * (a / m.max(0.001)).clamp(0.0, 1.0));
        }
    }
}

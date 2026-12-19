//! Brújula arriba al centro: muestra 120° alrededor de hacia dónde se mira, con los puntos
//! cardinales (N, NE, E, SE, S, SO, O, NO), marcas cada 15° y el rumbo en grados encima.
//! El norte es −Z (como en el mapa) y el este +X.

/// Grados visibles a cada lado del centro.
pub const HALF_SPAN: f32 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    /// −1 (borde izquierdo) .. 1 (borde derecho).
    pub offset: f32,
    pub label: String,
    /// Punto cardinal o intermedio (letra grande).
    pub cardinal: bool,
}

/// Rumbo en grados (0 = norte, 90 = este) a partir del giro del jugador.
pub fn heading_deg(yaw: f32) -> f32 {
    // Hacia delante es (−sen yaw, −cos yaw) en (x, z): el rumbo es −yaw.
    let h = (-yaw).to_degrees().rem_euclid(360.0);
    if h >= 360.0 { 0.0 } else { h }
}

fn name(deg: i32) -> Option<&'static str> {
    Some(match deg {
        0 => "N",
        45 => "NE",
        90 => "E",
        135 => "SE",
        180 => "S",
        225 => "SO",
        270 => "O",
        315 => "NO",
        _ => return None,
    })
}

/// Marcas visibles para un rumbo, de izquierda a derecha.
pub fn ticks(heading: f32) -> Vec<Tick> {
    let first = ((heading - HALF_SPAN) / 15.0).ceil() as i32;
    let last = ((heading + HALF_SPAN) / 15.0).floor() as i32;
    (first..=last)
        .map(|k| {
            let deg = (k * 15).rem_euclid(360);
            let offset = (k as f32 * 15.0 - heading) / HALF_SPAN;
            match name(deg) {
                Some(n) => Tick {
                    offset,
                    label: n.to_string(),
                    cardinal: true,
                },
                None => Tick {
                    offset,
                    label: deg.to_string(),
                    cardinal: false,
                },
            }
        })
        .collect()
}

/// Ancho de la barra en píxeles.
pub const BAR_W: f32 = 440.0;
const BAR_H: f32 = 40.0;
/// Ancho de la caja de cada marca.
pub const TICK_W: f32 = 40.0;
/// Marcas que se reutilizan (como mucho se ven nueve).
pub const POOL: usize = 10;
/// Margen a los lados para que las letras no toquen el borde.
const EDGE: f32 = 24.0;

/// Posición izquierda de la caja de una marca dentro de la barra.
pub fn tick_left(offset: f32) -> f32 {
    BAR_W / 2.0 + offset * (BAR_W / 2.0 - EDGE) - TICK_W / 2.0
}

use crate::player::Player;
use crate::settings::Settings;
use bevy::prelude::*;

/// Fondo de la barra: transparente (solo borde blanco y letras con sombra).
const FILL: Color = Color::NONE;
const WHITE: Color = Color::WHITE;

/// Sombra fina para que el texto blanco se lea sobre el cielo.
fn shadow() -> TextShadow {
    TextShadow {
        offset: Vec2::new(1.0, 1.0),
        color: Color::srgba(0.0, 0.0, 0.0, 0.8),
    }
}

#[derive(Component)]
pub struct CompassRoot;
#[derive(Component)]
pub struct CompassHeading;
#[derive(Component)]
pub struct CompassTick(pub usize);
#[derive(Component)]
pub struct CompassLine(pub usize);
#[derive(Component)]
pub struct CompassLabel(pub usize);

/// Crea la brújula como hija del HUD (se crea y se borra con él).
pub fn spawn(r: &mut ChildSpawnerCommands) {
    r.spawn((
        CompassRoot,
        Node {
            position_type: PositionType::Absolute,
            top: px(4),
            left: percent(50),
            margin: UiRect::left(px(-BAR_W / 2.0)),
            width: px(BAR_W),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        },
    ))
    .with_children(|c| {
        c.spawn((
            Node {
                min_width: px(44),
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(px(8), px(1)),
                border: UiRect::all(px(2)),
                border_radius: BorderRadius::all(px(6)),
                ..default()
            },
            BackgroundColor(FILL),
            BorderColor::all(WHITE),
        ))
        .with_children(|p| {
            p.spawn((
                CompassHeading,
                Text::new("0"),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(WHITE),
                shadow(),
            ));
        });
        // Flecha: una rayita blanca que apunta al centro de la barra.
        c.spawn((
            Node {
                width: px(3),
                height: px(6),
                ..default()
            },
            BackgroundColor(WHITE),
        ));
        c.spawn((
            Node {
                width: px(BAR_W),
                height: px(BAR_H),
                border: UiRect::all(px(3)),
                border_radius: BorderRadius::all(px(8)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(FILL),
            BorderColor::all(WHITE),
        ))
        .with_children(|bar| {
            for i in 0..POOL {
                bar.spawn((
                    CompassTick(i),
                    Visibility::Hidden,
                    Node {
                        position_type: PositionType::Absolute,
                        top: px(0),
                        left: px(0),
                        width: px(TICK_W),
                        height: percent(100),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: px(1),
                        ..default()
                    },
                ))
                .with_children(|t| {
                    t.spawn((
                        CompassLine(i),
                        Node {
                            width: px(2),
                            height: px(6),
                            ..default()
                        },
                        BackgroundColor(WHITE),
                    ));
                    t.spawn((
                        CompassLabel(i),
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(WHITE),
                        shadow(),
                    ));
                });
            }
        });
    });
}

/// Mueve las marcas según hacia dónde mira el jugador.
#[allow(clippy::type_complexity)]
pub fn update(
    player: Single<&Player>,
    settings: Option<Res<Settings>>,
    mut root: Query<&mut Visibility, (With<CompassRoot>, Without<CompassTick>)>,
    mut heading_text: Query<&mut Text, (With<CompassHeading>, Without<CompassLabel>)>,
    mut ticks_q: Query<(&CompassTick, &mut Node, &mut Visibility), Without<CompassRoot>>,
    mut lines: Query<(&CompassLine, &mut Node), Without<CompassTick>>,
    mut labels: Query<(&CompassLabel, &mut Text, &mut TextFont), Without<CompassHeading>>,
) {
    let on = settings.map(|s| s.compass).unwrap_or(true);
    for mut v in &mut root {
        v.set_if_neq(if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if !on {
        return;
    }
    let h = heading_deg(player.yaw);
    let shown = (h.round() as i32).rem_euclid(360).to_string();
    for mut t in &mut heading_text {
        if t.0 != shown {
            t.0 = shown.clone();
        }
    }
    let marks = ticks(h);
    for (CompassTick(i), mut node, mut vis) in &mut ticks_q {
        match marks.get(*i) {
            Some(m) => {
                node.left = px(tick_left(m.offset));
                vis.set_if_neq(Visibility::Inherited);
            }
            None => {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
    }
    for (CompassLine(i), mut node) in &mut lines {
        if let Some(m) = marks.get(*i) {
            let (w, hgt) = if m.cardinal { (3.0, 9.0) } else { (2.0, 6.0) };
            node.width = px(w);
            node.height = px(hgt);
        }
    }
    for (CompassLabel(i), mut text, mut font) in &mut labels {
        if let Some(m) = marks.get(*i) {
            if text.0 != m.label {
                text.0 = m.label.clone();
            }
            let size = if m.cardinal { 20.0 } else { 12.0 };
            if font.font_size != FontSize::Px(size) {
                font.font_size = FontSize::Px(size);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(h: f32) -> Vec<String> {
        ticks(h).into_iter().map(|t| t.label).collect()
    }

    #[test]
    fn ticks_stay_inside_the_bar() {
        assert_eq!(
            tick_left(0.0),
            BAR_W / 2.0 - TICK_W / 2.0,
            "el centro queda al medio"
        );
        assert!(tick_left(-1.0) >= 0.0);
        assert!(tick_left(1.0) + TICK_W <= BAR_W);
        assert!(tick_left(0.5) > tick_left(-0.5));
        assert!(ticks(359.0).len() <= POOL && ticks(7.5).len() <= POOL);
    }

    #[test]
    fn heading_matches_map_directions() {
        assert!(
            (heading_deg(0.0) - 0.0).abs() < 0.01,
            "yaw 0 mira al norte (−Z)"
        );
        assert!((heading_deg(-std::f32::consts::FRAC_PI_2) - 90.0).abs() < 0.01);
        assert!((heading_deg(std::f32::consts::FRAC_PI_2) - 270.0).abs() < 0.01);
        assert!((heading_deg(std::f32::consts::PI) - 180.0).abs() < 0.01);
        assert!((0.0..360.0).contains(&heading_deg(-7.0)));
    }

    #[test]
    fn heading_54_looks_like_the_reference() {
        assert_eq!(
            labels(54.0),
            ["N", "15", "30", "NE", "60", "75", "E", "105"]
        );
        let t = ticks(54.0);
        let ne = t.iter().find(|t| t.label == "NE").unwrap();
        assert!(ne.cardinal && (ne.offset - (-9.0 / HALF_SPAN)).abs() < 1e-4);
        assert!(!t.iter().find(|t| t.label == "60").unwrap().cardinal);
        assert!(t.iter().all(|t| (-1.0..=1.0).contains(&t.offset)));
    }

    #[test]
    fn wraps_around_north_with_spanish_letters() {
        assert_eq!(
            labels(0.0),
            ["300", "NO", "330", "345", "N", "15", "30", "NE", "60"]
        );
        assert!(labels(225.0).contains(&"SO".to_string()));
        assert!(labels(270.0).contains(&"O".to_string()));
        assert!(labels(180.0).contains(&"S".to_string()));
    }
}

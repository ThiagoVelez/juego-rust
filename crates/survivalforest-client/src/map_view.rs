//! Minimapa (arriba a la derecha), mapa grande con M y marcadores.

use crate::map_tiles::{MapCache, Palette, tile_colors};
use crate::player::{Player, WorldPos};
use crate::screens::{GameScreen, ScreenState};
use crate::sky::GameTime;
use crate::streaming::{RemeshRequest, World};
use crate::survival::PlayerState;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::RelativeCursorPosition;
use bevy::ui_widgets::{Activate, Button, observe};
use std::collections::HashSet;
use std::path::PathBuf;
use survivalforest_core::{BlockPos, ChunkPos};
use survivalforest_sim::markers::{self, MarkerColor, MarkerIcon, Markers, edge_clamp};

pub const MINI: u32 = 160;
pub const BIG: u32 = 512;
const BIG_SHOWN: f32 = 560.0;
const UNEXPLORED: [u8; 3] = [38, 38, 42];
const PANEL: Color = Color::srgba(0.33, 0.23, 0.14, 0.97);
const EDGE: Color = Color::srgb(0.2, 0.13, 0.08);
const CELL: Color = Color::srgb(0.47, 0.32, 0.21);
const INK: Color = Color::srgb(1.0, 0.95, 0.86);

pub fn zoom_levels() -> [f32; 4] {
    [0.5, 1.0, 2.0, 4.0]
}

/// Mundo (x, z) a píxel de una imagen de lado `size` centrada en `center`.
pub fn world_to_screen(center: Vec2, zoom: f32, size: f32, p: Vec2) -> Vec2 {
    (p - center) * zoom + Vec2::splat(size / 2.0)
}

pub fn screen_to_world(center: Vec2, zoom: f32, size: f32, s: Vec2) -> Vec2 {
    (s - Vec2::splat(size / 2.0)) / zoom + center
}

/// Dibujos de 9×9 de los iconos de marcador.
fn icon_bits(i: MarkerIcon) -> [&'static str; 9] {
    match i {
        MarkerIcon::Casa => [
            "....#....",
            "...#.#...",
            "..#...#..",
            ".#.....#.",
            "#########",
            ".#.....#.",
            ".#..#..#.",
            ".#..#..#.",
            ".#######.",
        ],
        MarkerIcon::Cueva => [
            ".........",
            "..#####..",
            ".#.....#.",
            "#.......#",
            "#..###..#",
            "#.#...#.#",
            "#.#...#.#",
            "#.#...#.#",
            "###...###",
        ],
        MarkerIcon::Estrella => [
            "....#....",
            "....#....",
            "...#.#...",
            "####.####",
            ".#.....#.",
            "..#...#..",
            ".#..#..#.",
            ".#.#.#.#.",
            "##.....##",
        ],
        MarkerIcon::Bandera => [
            ".#.......",
            ".######..",
            ".#.....#.",
            ".######..",
            ".#.......",
            ".#.......",
            ".#.......",
            ".#.......",
            "###......",
        ],
        MarkerIcon::Calavera => [
            "..#####..",
            ".#.....#.",
            "#.##.##.#",
            "#.##.##.#",
            "#.......#",
            ".#..#..#.",
            "..#...#..",
            "..#.#.#..",
            "...###...",
        ],
        MarkerIcon::Arbol => [
            "...###...",
            "..#...#..",
            ".#.....#.",
            ".#.....#.",
            "..#...#..",
            "...###...",
            "....#....",
            "....#....",
            "...###...",
        ],
        MarkerIcon::Pico => [
            ".#######.",
            "#...#...#",
            "....#....",
            "....#....",
            "....#....",
            "....#....",
            "....#....",
            "....#....",
            "....#....",
        ],
        MarkerIcon::Corazon => [
            ".##...##.",
            "#..#.#..#",
            "#...#...#",
            "#.......#",
            ".#.....#.",
            "..#...#..",
            "...#.#...",
            "....#....",
            ".........",
        ],
    }
}

fn put(data: &mut [u8], size: u32, x: i32, y: i32, c: [u8; 3]) {
    if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
        return;
    }
    let i = ((y as u32 * size + x as u32) * 4) as usize;
    data[i..i + 3].copy_from_slice(&c);
    data[i + 3] = 255;
}

/// Pinta un icono centrado en (cx, cy), con sombra negra para que se lea sobre el mapa.
fn draw_icon(
    data: &mut [u8],
    size: u32,
    cx: i32,
    cy: i32,
    icon: MarkerIcon,
    c: [u8; 3],
    scale: i32,
) {
    let bits = icon_bits(icon);
    for (dy, row) in bits.iter().enumerate() {
        for (dx, ch) in row.chars().enumerate() {
            if ch != '#' {
                continue;
            }
            for sy in 0..scale {
                for sx in 0..scale {
                    let x = cx + (dx as i32 - 4) * scale + sx;
                    let y = cy + (dy as i32 - 4) * scale + sy;
                    put(data, size, x + 1, y + 1, [0, 0, 0]);
                }
            }
        }
    }
    for (dy, row) in bits.iter().enumerate() {
        for (dx, ch) in row.chars().enumerate() {
            if ch != '#' {
                continue;
            }
            for sy in 0..scale {
                for sx in 0..scale {
                    let x = cx + (dx as i32 - 4) * scale + sx;
                    let y = cy + (dy as i32 - 4) * scale + sy;
                    put(data, size, x, y, c);
                }
            }
        }
    }
}

/// Puntos de los demás jugadores: un cuadrado de 5×5 con su color de camisa y borde negro.
pub fn draw_player_dots(
    data: &mut [u8],
    size: u32,
    center: Vec2,
    zoom: f32,
    dots: &[(Vec2, [u8; 3])],
) {
    for (p, c) in dots {
        let s = world_to_screen(center, zoom, size as f32, *p);
        let (cx, cy) = (s.x.round() as i32, s.y.round() as i32);
        for dy in -3i32..=3 {
            for dx in -3i32..=3 {
                let edge = dx.abs() == 3 || dy.abs() == 3;
                put(
                    data,
                    size,
                    cx + dx,
                    cy + dy,
                    if edge { [0, 0, 0] } else { *c },
                );
            }
        }
    }
}

/// Los demás jugadores vivos como puntos (posición en x, z y color de camisa).
fn player_dots(others: Option<&crate::players_view::OtherPlayers>) -> Vec<(Vec2, [u8; 3])> {
    others
        .iter()
        .flat_map(|o| o.0.iter())
        .filter(|o| o.alive)
        .map(|o| {
            let c = crate::players_view::shirt_color(&o.name).to_srgba();
            let u = |v: f32| (v * 255.0) as u8;
            (
                Vec2::new(o.pos.x as f32, o.pos.z as f32),
                [u(c.red), u(c.green), u(c.blue)],
            )
        })
        .collect()
}

/// Cambia cuando algún punto cambia de bloque (para no recomponer la imagen en cada frame).
fn dots_key(dots: &[(Vec2, [u8; 3])]) -> i64 {
    dots.iter().fold(0i64, |k, (p, _)| {
        k.wrapping_mul(31)
            .wrapping_add(p.x.floor() as i64 * 7919 + p.y.floor() as i64)
    })
}

/// El jugador vivo más cercano a `w` (mundo) a menos de `max_px` píxeles con ese zoom.
pub fn player_near(
    others: &[crate::players_view::Other],
    w: Vec2,
    px_per_block: f32,
    max_px: f32,
) -> Option<&str> {
    others
        .iter()
        .filter(|o| o.alive)
        .map(|o| {
            (
                o,
                (Vec2::new(o.pos.x as f32, o.pos.z as f32) - w).length() * px_per_block,
            )
        })
        .filter(|(_, d)| *d <= max_px)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(o, _)| o.name.as_str())
}

/// Flecha del jugador: triángulo blanco con borde negro que apunta hacia donde mira.
fn draw_arrow(data: &mut [u8], size: u32, c: Vec2, yaw: f32, r: f32) {
    let f = Vec2::new(-yaw.sin(), -yaw.cos());
    let side = Vec2::new(-f.y, f.x);
    let a = c + f * r;
    let b = c - f * r * 0.6 + side * r * 0.7;
    let d = c - f * r * 0.6 - side * r * 0.7;
    let inside = |p: Vec2, grow: f32| {
        let s = |p1: Vec2, p2: Vec2| (p.x - p2.x) * (p1.y - p2.y) - (p1.x - p2.x) * (p.y - p2.y);
        let (d1, d2, d3) = (s(a, b), s(b, d), s(d, a));
        let neg = d1 < -grow || d2 < -grow || d3 < -grow;
        let pos = d1 > grow || d2 > grow || d3 > grow;
        !(neg && pos)
    };
    let n = r.ceil() as i32 + 2;
    for y in -n..=n {
        for x in -n..=n {
            let p = c + Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            if inside(p, 0.0) {
                put(data, size, p.x as i32, p.y as i32, [255, 255, 255]);
            } else if inside(p, r * 1.6) {
                put(data, size, p.x as i32, p.y as i32, [10, 10, 10]);
            }
        }
    }
}

// ---------- Datos ----------

#[derive(Clone, Debug, PartialEq)]
pub struct MarkerEdit {
    pub id: Option<u32>,
    pub pos: [i32; 3],
    pub name: String,
    pub color: MarkerColor,
    pub icon: MarkerIcon,
}

/// Estado del mapa grande.
#[derive(Resource, Default)]
pub struct MapState {
    pub zoom_idx: usize,
    pub center: Vec2,
    pub editing: Option<MarkerEdit>,
    /// Cambia cuando hay que rehacer la ventanita de marcador.
    pub dialog_ver: u32,
    dragging: bool,
}

impl MapState {
    pub fn zoom(&self) -> f32 {
        zoom_levels()[self.zoom_idx.min(3)]
    }
    pub fn zoom_by(&mut self, steps: i32) {
        self.zoom_idx = (self.zoom_idx as i32 + steps).clamp(0, 3) as usize;
    }
}

/// Teselas, marcadores e imágenes del mapa de la partida abierta.
#[derive(Resource)]
pub struct MapData {
    pub cache: MapCache,
    pub markers: Markers,
    /// Carpeta donde se guardan `map.bin` y `markers.ron` (None: no se guarda).
    pub dir: Option<PathBuf>,
    pub mini: Handle<Image>,
    pub big: Handle<Image>,
    done: HashSet<ChunkPos>,
    pal: Palette,
    /// Sube cuando cambian teselas o marcadores.
    pub version: u32,
}

fn new_image(images: &mut Assets<Image>, side: u32) -> Handle<Image> {
    let mut img = Image::new_fill(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[30, 30, 34, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    img.sampler = ImageSampler::nearest();
    images.add(img)
}

impl MapData {
    pub fn open(dir: Option<PathBuf>, images: &mut Assets<Image>) -> MapData {
        let (cache, markers) = match &dir {
            Some(d) => (MapCache::load(d), markers::load(d)),
            None => (MapCache::default(), Markers::default()),
        };
        MapData {
            cache,
            markers,
            dir,
            mini: new_image(images, MINI),
            big: new_image(images, BIG),
            done: HashSet::new(),
            pal: Palette::from_tiles(&crate::textures::paint_tiles()),
            version: 1,
        }
    }

    pub fn save(&self) {
        let Some(d) = &self.dir else { return };
        if let Err(e) = self.cache.save(d) {
            warn!("No se pudo guardar el mapa: {e}");
        }
        if let Err(e) = markers::save(d, &self.markers) {
            warn!("No se pudieron guardar los marcadores: {e}");
        }
    }

    fn color_at(&self, bx: i32, bz: i32) -> [u8; 3] {
        let c = BlockPos::new(bx, 0, bz).chunk();
        match self.cache.tiles.get(&(c.x, c.z)) {
            Some(t) => {
                let i = (((bz & 15) * 16 + (bx & 15)) * 3) as usize;
                [t[i], t[i + 1], t[i + 2]]
            }
            None => UNEXPLORED,
        }
    }

    /// Pinta el mapa en `data` (lado `size`), con marcadores y la flecha del jugador.
    fn compose(
        &self,
        data: &mut [u8],
        size: u32,
        center: Vec2,
        zoom: f32,
        light: f32,
        me: (Vec2, f32),
        mini: bool,
    ) {
        let s = size as f32;
        for py in 0..size {
            for px in 0..size {
                let w =
                    screen_to_world(center, zoom, s, Vec2::new(px as f32 + 0.5, py as f32 + 0.5));
                let c = self.color_at(w.x.floor() as i32, w.y.floor() as i32);
                let c = c.map(|v| (v as f32 * light) as u8);
                let i = ((py * size + px) * 4) as usize;
                data[i..i + 3].copy_from_slice(&c);
                data[i + 3] = 255;
            }
        }
        let scale = if mini { 1 } else { 2 };
        for m in &self.markers.list {
            let p = world_to_screen(
                center,
                zoom,
                s,
                Vec2::new(m.x as f32 + 0.5, m.z as f32 + 0.5),
            );
            let p = if mini {
                let (rel, _) = edge_clamp(p - Vec2::splat(s / 2.0), s / 2.0 - 6.0);
                rel + Vec2::splat(s / 2.0)
            } else {
                p
            };
            draw_icon(
                data,
                size,
                p.x as i32,
                p.y as i32,
                m.icon,
                m.color.rgb(),
                scale,
            );
        }
        let at = world_to_screen(center, zoom, s, me.0);
        draw_arrow(data, size, at, me.1, if mini { 5.0 } else { 8.0 });
    }
}

// ---------- Sistemas ----------

#[derive(Component)]
pub struct MiniRoot;
#[derive(Component)]
pub struct MiniCoords;
#[derive(Component)]
pub struct MapRoot;
#[derive(Component)]
pub struct BigMapNode;
#[derive(Component)]
pub struct MapCursorText;
#[derive(Component)]
pub struct DialogRoot;

pub fn spawn_minimap(mut commands: Commands, md: Res<MapData>) {
    commands
        .spawn((
            MiniRoot,
            Node {
                position_type: PositionType::Absolute,
                top: px(10),
                right: px(10),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(2),
                ..default()
            },
            GlobalZIndex(4),
        ))
        .with_children(|c| {
            c.spawn((
                ImageNode::new(md.mini.clone()),
                Node {
                    width: px(MINI as f32),
                    height: px(MINI as f32),
                    border: UiRect::all(px(3)),
                    border_radius: BorderRadius::all(px(6)),
                    ..default()
                },
                BorderColor::all(EDGE),
            ));
            c.spawn((
                MiniCoords,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::WHITE),
                TextShadow::default(),
            ));
        });
}

pub fn despawn_minimap(
    mut commands: Commands,
    q: Query<Entity, Or<(With<MiniRoot>, With<MapRoot>)>>,
) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Calcula las teselas de los chunks cargados (y vuelve a calcular las editadas).
pub fn update_tiles(
    world: Res<World>,
    mut md: ResMut<MapData>,
    mut remesh: MessageReader<RemeshRequest>,
) {
    for RemeshRequest(p) in remesh.read() {
        md.done.remove(p);
        md.done.remove(&ChunkPos::new(p.x, p.z + 1));
    }
    let mut todo: Vec<ChunkPos> = world
        .columns
        .keys()
        .copied()
        .filter(|p| !md.done.contains(p))
        .filter(|p| world.columns.contains_key(&ChunkPos::new(p.x, p.z - 1)))
        .collect();
    if todo.is_empty() {
        return;
    }
    todo.truncate(24);
    for p in todo {
        let north = world.columns.get(&ChunkPos::new(p.x, p.z - 1));
        let t = tile_colors(&world.columns[&p], north, &md.pal);
        md.cache.tiles.insert((p.x, p.z), t);
        md.done.insert(p);
    }
    md.version += 1;
}

/// N: marcador rápido; al morir, el marcador «Muerte».
pub fn marker_keys(
    keys: Res<ButtonInput<KeyCode>>,
    ss: Res<ScreenState>,
    st: Res<PlayerState>,
    mut md: ResMut<MapData>,
    mut was_dead: Local<bool>,
    q: Single<&WorldPos, With<Player>>,
) {
    if st.dead && !*was_dead {
        let p = st.death_pos.unwrap_or(q.pos);
        md.markers
            .set_death([p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32]);
        md.version += 1;
    }
    *was_dead = st.dead;
    if ss.screen == GameScreen::None && !st.dead && keys.just_pressed(KeyCode::KeyN) {
        let p = q.pos;
        md.markers
            .quick([p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32]);
        md.version += 1;
    }
}

/// Recompone el minimapa al moverse (como mucho 10 veces por segundo).
#[allow(clippy::too_many_arguments)]
pub fn update_minimap(
    time: Res<Time>,
    md: Res<MapData>,
    gt: Res<GameTime>,
    ss: Res<ScreenState>,
    mut images: ResMut<Assets<Image>>,
    player: Single<(&Player, &WorldPos)>,
    mut root: Query<&mut Visibility, With<MiniRoot>>,
    mut coords: Query<&mut Text, With<MiniCoords>>,
    others: Option<Res<crate::players_view::OtherPlayers>>,
    mut last: Local<(IVec3, i32, u32, f32, i64)>,
) {
    for mut v in &mut root {
        *v = if ss.screen == GameScreen::Map {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    let (p, wp) = *player;
    let b = IVec3::new(
        wp.pos.x.floor() as i32,
        wp.pos.y.floor() as i32,
        wp.pos.z.floor() as i32,
    );
    let yaw_q = (p.yaw * 16.0).round() as i32;
    let now = time.elapsed_secs();
    let dots = player_dots(others.as_deref());
    let others_key = dots_key(&dots);
    if (b, yaw_q, md.version, others_key) == (last.0, last.1, last.2, last.4) || now - last.3 < 0.1
    {
        return;
    }
    *last = (b, yaw_q, md.version, now, others_key);
    for mut t in &mut coords {
        t.0 = format!("X {}  Z {}", b.x, b.z);
    }
    let light = 0.75 + 0.25 * gt.time.sun_light().clamp(0.0, 1.0);
    let me = Vec2::new(wp.pos.x as f32, wp.pos.z as f32);
    if let Some(mut img) = images.get_mut(&md.mini)
        && let Some(data) = img.data.as_mut()
    {
        md.compose(data, MINI, me, 1.0, light, (me, p.yaw), true);
        draw_player_dots(data, MINI, me, 1.0, &dots);
    }
}

/// M abre y cierra el mapa grande.
pub fn toggle_map(
    keys: Res<ButtonInput<KeyCode>>,
    mut ss: ResMut<ScreenState>,
    mut ms: ResMut<MapState>,
    mut ui: ResMut<crate::interact::UiOpen>,
    mut esc: ResMut<crate::screens::EscConsumed>,
    mut cursor: Single<&mut bevy::window::CursorOptions>,
    st: Res<PlayerState>,
    q: Single<&WorldPos, With<Player>>,
) {
    let typing = ms.editing.is_some();
    let open = ss.screen == GameScreen::Map;
    let close =
        open && !typing && (keys.just_pressed(KeyCode::KeyM) || keys.just_pressed(KeyCode::Escape));
    if open && keys.just_pressed(KeyCode::Escape) {
        // Esc cierra el mapa o la ventanita, no abre la pausa.
        esc.0 = true;
    }
    if close {
        ss.screen = GameScreen::None;
        ui.0 = false;
        cursor.grab_mode = bevy::window::CursorGrabMode::Locked;
        cursor.visible = false;
    } else if !open && ss.screen == GameScreen::None && !st.dead && keys.just_pressed(KeyCode::KeyM)
    {
        ss.screen = GameScreen::Map;
        ui.0 = true;
        ms.center = Vec2::new(q.pos.x as f32, q.pos.z as f32);
        ms.editing = None;
        cursor.grab_mode = bevy::window::CursorGrabMode::None;
        cursor.visible = true;
    }
    if open && typing && keys.just_pressed(KeyCode::Escape) {
        ms.editing = None;
        ms.dialog_ver += 1;
    }
}

fn text(t: impl Into<String>, size: f32) -> impl Bundle {
    (
        Text::new(t),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(INK),
    )
}

/// Construye la pantalla del mapa grande al abrirla.
pub fn build_map(
    mut commands: Commands,
    ss: Res<ScreenState>,
    md: Res<MapData>,
    roots: Query<Entity, With<MapRoot>>,
    mut was: Local<bool>,
) {
    let show = ss.screen == GameScreen::Map;
    if show == *was {
        return;
    }
    *was = show;
    for e in &roots {
        commands.entity(e).despawn();
    }
    if !show {
        return;
    }
    commands
        .spawn((
            MapRoot,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: px(6),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.8)),
            GlobalZIndex(40),
        ))
        .with_children(|c| {
            c.spawn(text("Mapa", 22.0));
            c.spawn((
                BigMapNode,
                ImageNode::new(md.big.clone()),
                RelativeCursorPosition::default(),
                Node {
                    width: px(BIG_SHOWN),
                    height: px(BIG_SHOWN),
                    border: UiRect::all(px(3)),
                    ..default()
                },
                BorderColor::all(EDGE),
            ));
            c.spawn((MapCursorText, text("", 14.0)));
            c.spawn(text(
                "Rueda: zoom · Arrastrar: mover · Clic derecho: crear o editar un marcador · M: cerrar",
                13.0,
            ));
        });
}

/// Zoom, arrastre, coordenadas bajo el cursor, clic derecho y la imagen del mapa grande.
#[allow(clippy::too_many_arguments)]
pub fn update_big_map(
    ss: Res<ScreenState>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    mut motion: MessageReader<MouseMotion>,
    mut ms: ResMut<MapState>,
    md: Res<MapData>,
    world: Res<World>,
    gt: Res<GameTime>,
    mut images: ResMut<Assets<Image>>,
    node: Query<&RelativeCursorPosition, With<BigMapNode>>,
    mut cursor_text: Query<&mut Text, With<MapCursorText>>,
    player: Single<(&Player, &WorldPos)>,
    others: Option<Res<crate::players_view::OtherPlayers>>,
    mut last: Local<(Vec2, usize, u32, i64)>,
) {
    if ss.screen != GameScreen::Map {
        wheel.clear();
        motion.clear();
        return;
    }
    let rel = node
        .single()
        .ok()
        .and_then(|r| r.cursor_over.then_some(r.normalized).flatten());
    if ms.editing.is_none() {
        for w in wheel.read() {
            if rel.is_some() {
                ms.zoom_by(if w.y > 0.0 { 1 } else { -1 });
            }
        }
        if mouse.just_pressed(MouseButton::Left) && rel.is_some() {
            ms.dragging = true;
        }
        if !mouse.pressed(MouseButton::Left) {
            ms.dragging = false;
        }
        let delta: Vec2 = motion.read().map(|m| m.delta).sum();
        if ms.dragging {
            let k = BIG_SHOWN / BIG as f32 * ms.zoom();
            ms.center -= delta / k;
        }
    } else {
        wheel.clear();
        motion.clear();
    }
    let zoom = ms.zoom();
    let at = rel.map(|r| {
        let s = (r + Vec2::splat(0.5)) * BIG as f32;
        screen_to_world(ms.center, zoom, BIG as f32, s)
    });
    // Con el cursor sobre otro jugador se ve su nombre junto a las coordenadas.
    let px_per_block = zoom * BIG_SHOWN / BIG as f32;
    let hover = at.and_then(|w| {
        others
            .as_deref()
            .and_then(|o| player_near(&o.0, w, px_per_block, 8.0))
    });
    for mut t in &mut cursor_text {
        t.0 = at
            .map(|w| {
                let xz = format!("X {}  Z {}", w.x.floor() as i32, w.y.floor() as i32);
                match hover {
                    Some(n) => format!("{n}  ·  {xz}"),
                    None => xz,
                }
            })
            .unwrap_or_default();
    }
    if ms.editing.is_none()
        && mouse.just_pressed(MouseButton::Right)
        && let Some(w) = at
    {
        // A menos de 6 px del mapa mostrado: editar ese marcador.
        let near = md.markers.list.iter().find(|m| {
            let d = Vec2::new(m.x as f32 + 0.5, m.z as f32 + 0.5) - w;
            d.length() * zoom * BIG_SHOWN / BIG as f32 <= 6.0 * 2.0
        });
        ms.editing = Some(match near {
            Some(m) => MarkerEdit {
                id: Some(m.id),
                pos: [m.x, m.y, m.z],
                name: m.name.clone(),
                color: m.color,
                icon: m.icon,
            },
            None => {
                let (bx, bz) = (w.x.floor() as i32, w.y.floor() as i32);
                let c = BlockPos::new(bx, 0, bz).chunk();
                let y = world
                    .columns
                    .get(&c)
                    .map(|col| col.height((bx & 15) as u8, (bz & 15) as u8) + 1)
                    .unwrap_or(player.1.pos.y.floor() as i32);
                MarkerEdit {
                    id: None,
                    pos: [bx, y, bz],
                    name: String::new(),
                    color: MarkerColor::Blanco,
                    icon: MarkerIcon::Bandera,
                }
            }
        });
        ms.dialog_ver += 1;
    }
    let dots = player_dots(others.as_deref());
    let key = (ms.center, ms.zoom_idx, md.version, dots_key(&dots));
    if key == *last {
        return;
    }
    *last = key;
    let (p, wp) = *player;
    let light = 0.75 + 0.25 * gt.time.sun_light().clamp(0.0, 1.0);
    let me = Vec2::new(wp.pos.x as f32, wp.pos.z as f32);
    if let Some(mut img) = images.get_mut(&md.big)
        && let Some(data) = img.data.as_mut()
    {
        md.compose(data, BIG, ms.center, zoom, light, (me, p.yaw), false);
        draw_player_dots(data, BIG, ms.center, zoom, &dots);
    }
}

fn dialog_button(
    p: &mut ChildSpawnerCommands,
    label: &str,
    bg: Color,
    f: impl Fn(&mut MapState, &mut MapData) + Send + Sync + 'static,
) {
    p.spawn((
        Button,
        observe(
            move |_: On<Activate>, mut ms: ResMut<MapState>, mut md: ResMut<MapData>| {
                f(&mut ms, &mut md);
                ms.dialog_ver += 1;
            },
        ),
        Node {
            padding: UiRect::axes(px(10), px(4)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        BackgroundColor(bg),
        BorderColor::all(EDGE),
        children![text(label, 15.0)],
    ));
}

/// Imagen de 9×9 de un icono (para los botones de la ventanita).
pub fn icon_image(icon: MarkerIcon, images: &mut Assets<Image>) -> Handle<Image> {
    let mut data = vec![0u8; 9 * 9 * 4];
    for (y, row) in icon_bits(icon).iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if ch == '#' {
                let i = (y * 9 + x) * 4;
                data[i..i + 4].copy_from_slice(&[255, 248, 230, 255]);
            }
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: 9,
            height: 9,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    img.sampler = ImageSampler::nearest();
    images.add(img)
}

/// Ventanita para crear o editar un marcador.
pub fn build_dialog(
    mut commands: Commands,
    ms: Res<MapState>,
    ss: Res<ScreenState>,
    mut images: ResMut<Assets<Image>>,
    roots: Query<Entity, With<DialogRoot>>,
    mut last: Local<u32>,
) {
    if ms.dialog_ver == *last && (ss.screen == GameScreen::Map || roots.is_empty()) {
        return;
    }
    *last = ms.dialog_ver;
    for e in &roots {
        commands.entity(e).despawn();
    }
    let Some(ed) = ms.editing.clone().filter(|_| ss.screen == GameScreen::Map) else {
        return;
    };
    commands
        .spawn((
            DialogRoot,
            Node {
                position_type: PositionType::Absolute,
                left: percent(50),
                top: percent(50),
                margin: UiRect {
                    left: px(-170),
                    top: px(-130),
                    ..default()
                },
                width: px(340),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                padding: UiRect::all(px(14)),
                border: UiRect::all(px(3)),
                border_radius: BorderRadius::all(px(10)),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(EDGE),
            GlobalZIndex(41),
        ))
        .with_children(|c| {
            c.spawn(text(
                if ed.id.is_some() {
                    "Editar marcador"
                } else {
                    "Nuevo marcador"
                },
                18.0,
            ));
            c.spawn(text(
                format!("X {}  Y {}  Z {}", ed.pos[0], ed.pos[1], ed.pos[2]),
                13.0,
            ));
            c.spawn((
                Node {
                    padding: UiRect::axes(px(8), px(5)),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(5)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.2, 0.14, 0.09)),
                BorderColor::all(INK),
                children![text(format!("{}|", ed.name), 15.0)],
            ));
            c.spawn(Node {
                column_gap: px(4),
                ..default()
            })
            .with_children(|r| {
                for col in MarkerColor::ALL {
                    let [cr, cg, cb] = col.rgb();
                    let on = col == ed.color;
                    r.spawn((
                        Button,
                        observe(move |_: On<Activate>, mut ms: ResMut<MapState>| {
                            if let Some(e) = ms.editing.as_mut() {
                                e.color = col;
                            }
                            ms.dialog_ver += 1;
                        }),
                        Node {
                            width: px(30),
                            height: px(30),
                            border: UiRect::all(px(if on { 3 } else { 1 })),
                            border_radius: BorderRadius::all(px(5)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb_u8(cr, cg, cb)),
                        BorderColor::all(if on { INK } else { EDGE }),
                    ));
                }
            });
            c.spawn(Node {
                column_gap: px(4),
                ..default()
            })
            .with_children(|r| {
                for icon in MarkerIcon::ALL {
                    let on = icon == ed.icon;
                    let img = icon_image(icon, &mut images);
                    r.spawn((
                        Button,
                        observe(move |_: On<Activate>, mut ms: ResMut<MapState>| {
                            if let Some(e) = ms.editing.as_mut() {
                                e.icon = icon;
                            }
                            ms.dialog_ver += 1;
                        }),
                        Node {
                            width: px(30),
                            height: px(30),
                            border: UiRect::all(px(if on { 3 } else { 1 })),
                            border_radius: BorderRadius::all(px(5)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(CELL),
                        BorderColor::all(if on { INK } else { EDGE }),
                        children![(
                            ImageNode::new(img),
                            Node {
                                width: px(18),
                                height: px(18),
                                ..default()
                            }
                        )],
                    ));
                }
            });
            c.spawn(Node {
                column_gap: px(6),
                ..default()
            })
            .with_children(|r| {
                dialog_button(r, "Guardar", CELL, |ms, md| {
                    if let Some(e) = ms.editing.take() {
                        match e.id {
                            Some(id) => md.markers.edit(id, &e.name, e.color, e.icon),
                            None => {
                                md.markers.add(&e.name, e.pos, e.color, e.icon);
                            }
                        }
                        md.version += 1;
                    }
                });
                if let Some(id) = ed.id {
                    dialog_button(r, "Borrar", Color::srgb(0.6, 0.2, 0.15), move |ms, md| {
                        md.markers.remove(id);
                        md.version += 1;
                        ms.editing = None;
                    });
                }
                dialog_button(r, "Cancelar", CELL, |ms, _| ms.editing = None);
            });
        });
}

/// Escribe el nombre del marcador en la ventanita.
pub fn type_marker_name(mut keys: MessageReader<KeyboardInput>, mut ms: ResMut<MapState>) {
    if ms.editing.is_none() {
        keys.clear();
        return;
    }
    let mut changed = false;
    for k in keys.read() {
        if k.state != ButtonState::Pressed {
            continue;
        }
        let Some(e) = ms.editing.as_mut() else { break };
        match &k.logical_key {
            Key::Backspace => {
                e.name.pop();
                changed = true;
            }
            Key::Character(s) if e.name.chars().count() < markers::NAME_MAX => {
                e.name.extend(s.chars().filter(|c| !c.is_control()));
                changed = true;
            }
            Key::Space if e.name.chars().count() < markers::NAME_MAX => {
                e.name.push(' ');
                changed = true;
            }
            _ => {}
        }
    }
    if changed {
        ms.dialog_ver += 1;
    }
}

/// Guarda el mapa cada minuto.
pub fn autosave_map(time: Res<Time>, md: Res<MapData>, mut last: Local<f32>) {
    let now = time.elapsed_secs();
    if now - *last >= 60.0 {
        *last = now;
        md.save();
    }
}

/// Al salir del mundo o cerrar el juego se guarda y se suelta.
pub fn save_and_drop(mut commands: Commands, md: Option<Res<MapData>>) {
    if let Some(md) = md {
        md.save();
    }
    commands.remove_resource::<MapData>();
}

pub fn save_on_exit(mut exits: MessageReader<AppExit>, md: Option<Res<MapData>>) {
    if exits.read().next().is_some()
        && let Some(md) = md
    {
        md.save();
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn hover_finds_nearest_living_player() {
        use crate::players_view::Other;
        let o = |name: &str, x: f64, alive: bool| Other {
            id: 0,
            name: name.into(),
            pos: bevy::math::DVec3::new(x, 70.0, 0.0),
            yaw: 0.0,
            held: None,
            alive,
        };
        let list = [
            o("Ana", 10.0, true),
            o("Beto", 3.0, false),
            o("Caro", 2.0, true),
        ];
        // A 1 píxel por bloque, desde el origen: Beto está muerto, Caro a 2 px.
        assert_eq!(
            super::player_near(&list, Vec2::ZERO, 1.0, 8.0),
            Some("Caro")
        );
        assert_eq!(
            super::player_near(&list, Vec2::new(30.0, 0.0), 1.0, 8.0),
            None
        );
        // Con zoom 4 Caro queda a 8 px: todavía cuenta; Ana a 40 no.
        assert_eq!(
            super::player_near(&list, Vec2::ZERO, 4.0, 8.0),
            Some("Caro")
        );
    }

    #[test]
    fn player_dot_drawn_where_player_is() {
        let size = 32u32;
        let mut data = vec![0u8; (size * size * 4) as usize];
        // Otro jugador 4 bloques al este del centro (16,16) con zoom 1.
        super::draw_player_dots(
            &mut data,
            size,
            Vec2::ZERO,
            1.0,
            &[(Vec2::new(4.0, 0.0), [10, 200, 30])],
        );
        let px = |x: u32, y: u32| {
            let i = ((y * size + x) * 4) as usize;
            [data[i], data[i + 1], data[i + 2]]
        };
        assert_eq!(px(20, 16), [10, 200, 30]);
        assert_eq!(px(23, 16), [0, 0, 0]);
        assert_eq!(px(16, 16), [0, 0, 0]);
        assert_eq!(
            data[((16 * size + 16) * 4 + 3) as usize],
            0,
            "el centro queda sin pintar"
        );
    }
    use super::*;

    #[test]
    fn screen_world_roundtrip() {
        let c = Vec2::new(120.0, -40.0);
        for z in zoom_levels() {
            let p = Vec2::new(133.5, -12.25);
            let s = world_to_screen(c, z, 512.0, p);
            let back = screen_to_world(c, z, 512.0, s);
            assert!((back - p).length() < 1e-3, "{z}: {back:?}");
        }
        assert_eq!(world_to_screen(c, 2.0, 512.0, c), Vec2::splat(256.0));
    }

    #[test]
    fn zoom_clamped() {
        let mut m = MapState::default();
        m.zoom_by(-5);
        assert_eq!(m.zoom(), 0.5);
        m.zoom_by(10);
        assert_eq!(m.zoom(), 4.0);
    }

    #[test]
    fn icons_are_9x9() {
        for i in MarkerIcon::ALL {
            let b = icon_bits(i);
            assert!(b.iter().all(|r| r.chars().count() == 9), "{i:?}");
        }
    }
}

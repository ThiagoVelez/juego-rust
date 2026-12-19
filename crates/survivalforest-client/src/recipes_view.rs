//! Columna de objetos y recetas a la derecha de las pantallas de inventario.

use survivalforest_core::item::ItemId;

const HISTORY: usize = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Recipe,
    Uses,
}

/// Estado de la columna: búsqueda, objeto elegido, pestaña, página e historial.
#[derive(bevy::prelude::Resource, Clone, Debug, Default, PartialEq)]
pub struct RecipeBrowser {
    pub query: String,
    pub focused: bool,
    pub selected: Option<ItemId>,
    pub tab: Tab,
    pub page: usize,
    pub history: Vec<ItemId>,
}

impl RecipeBrowser {
    /// Muestra un objeto; el que se veía pasa al historial.
    pub fn open(&mut self, item: ItemId) {
        if let Some(prev) = self.selected
            && prev != item
        {
            self.history.push(prev);
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
        }
        self.selected = Some(item);
        self.tab = Tab::Recipe;
        self.page = 0;
        self.focused = false;
    }

    /// Vuelve al objeto anterior, o a la lista si no hay más.
    pub fn back(&mut self) {
        self.selected = self.history.pop();
        self.tab = Tab::Recipe;
        self.page = 0;
    }
}

// ---------- Interfaz ----------

use crate::hud::ItemIcons;
use crate::screens::{GameScreen, ScreenState};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button, observe};
use survivalforest_core::item::{item, item_by_key};
use survivalforest_core::recipe::RecipeKind;
use survivalforest_sim::recipe_book::{Source, is_fuel, recipes_for, search, station, uses_of};

const PANEL: Color = Color::srgba(0.33, 0.23, 0.14, 0.96);
const EDGE: Color = Color::srgb(0.2, 0.13, 0.08);
const CELL: Color = Color::srgb(0.47, 0.32, 0.21);
const INK: Color = Color::srgb(1.0, 0.95, 0.86);
const MUTED: Color = Color::srgb(0.85, 0.76, 0.64);
const PER_ROW: usize = 7;
const MAX_LIST: usize = 112;

#[derive(Component)]
pub struct RecipesRoot;

fn shown(ss: &ScreenState) -> bool {
    !matches!(
        ss.screen,
        GameScreen::None | GameScreen::Death | GameScreen::Map
    )
}

fn text(t: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(t),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

/// Casilla con el icono de un objeto; al hacer clic se abre ese objeto.
fn item_cell(p: &mut ChildSpawnerCommands, icons: &ItemIcons, id: ItemId, count: u16) {
    let mut e = p.spawn((
        Button,
        observe(move |_: On<Activate>, mut rb: ResMut<RecipeBrowser>| rb.open(id)),
        Node {
            width: px(34),
            height: px(34),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(CELL),
        BorderColor::all(EDGE),
    ));
    e.with_children(|c| {
        if let Some(h) = icons.0.get(&id) {
            c.spawn((
                ImageNode::new(h.clone()),
                Node {
                    width: px(26),
                    height: px(26),
                    ..default()
                },
            ));
        }
        if count > 1 {
            c.spawn((
                text(count.to_string(), 12.0, Color::WHITE),
                Node {
                    position_type: PositionType::Absolute,
                    right: px(2),
                    bottom: px(0),
                    ..default()
                },
            ));
        }
    });
}

fn empty_cell(p: &mut ChildSpawnerCommands) {
    p.spawn((
        Node {
            width: px(34),
            height: px(34),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.47, 0.32, 0.21, 0.45)),
        BorderColor::all(EDGE),
    ));
}

fn small_button(
    p: &mut ChildSpawnerCommands,
    label: &str,
    f: impl Fn(&mut RecipeBrowser) + Send + Sync + 'static,
) {
    p.spawn((
        Button,
        observe(move |_: On<Activate>, mut rb: ResMut<RecipeBrowser>| f(&mut rb)),
        Node {
            padding: UiRect::axes(px(8), px(3)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            ..default()
        },
        BackgroundColor(CELL),
        BorderColor::all(EDGE),
        children![text(label, 14.0, INK)],
    ));
}

fn id_of(key: &str) -> Option<ItemId> {
    item_by_key(key)
}

/// Rejilla de la receta (filas de hasta 3) con el resultado.
fn spawn_source(p: &mut ChildSpawnerCommands, icons: &ItemIcons, s: &Source) {
    let (cells, w, out, n): (Vec<Option<ItemId>>, usize, Option<ItemId>, u16) = match s {
        Source::Craft(r) => {
            let (w, _) = r.size();
            let cells = match &r.kind {
                RecipeKind::Shaped { rows, key } => rows
                    .iter()
                    .flat_map(|row| {
                        let mut v: Vec<Option<ItemId>> = row
                            .chars()
                            .map(|c| {
                                key.iter()
                                    .find(|(k, _)| *k == c)
                                    .and_then(|(_, v)| id_of(v))
                            })
                            .collect();
                        v.resize(w, None);
                        v
                    })
                    .collect(),
                RecipeKind::Shapeless(v) => v.iter().map(|k| id_of(k)).collect(),
            };
            (cells, w.max(1), id_of(&r.output.0), r.output.1)
        }
        Source::Smelt(r) => (vec![id_of(&r.input)], 1, id_of(&r.output), 1),
    };
    p.spawn(Node {
        column_gap: px(10),
        align_items: AlignItems::Center,
        ..default()
    })
    .with_children(|r| {
        r.spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(3),
            ..default()
        })
        .with_children(|g| {
            for chunk in cells.chunks(w) {
                g.spawn(Node {
                    column_gap: px(3),
                    ..default()
                })
                .with_children(|rw| {
                    for c in chunk {
                        match c {
                            Some(id) => item_cell(rw, icons, *id, 1),
                            None => empty_cell(rw),
                        }
                    }
                });
            }
        });
        r.spawn(text(">", 22.0, INK));
        if let Some(o) = out {
            item_cell(r, icons, o, n);
        }
    });
    p.spawn(text(station(s), 14.0, MUTED));
}

/// Construye la columna cuando se abre una pantalla o cambia el estado.
pub fn build_recipes(
    mut commands: Commands,
    ss: Res<ScreenState>,
    rb: Res<RecipeBrowser>,
    icons: Res<ItemIcons>,
    roots: Query<Entity, With<RecipesRoot>>,
    mut was: Local<bool>,
) {
    let show = shown(&ss);
    if show == *was && !rb.is_changed() {
        return;
    }
    *was = show;
    for e in &roots {
        commands.entity(e).despawn();
    }
    if !show {
        return;
    }
    let rb = rb.clone();
    commands
        .spawn((
            RecipesRoot,
            Node {
                position_type: PositionType::Absolute,
                right: px(10),
                top: px(10),
                width: px(290),
                max_height: percent(96),
                flex_direction: FlexDirection::Column,
                row_gap: px(6),
                padding: UiRect::all(px(10)),
                border: UiRect::all(px(3)),
                border_radius: BorderRadius::all(px(10)),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor::all(EDGE),
            GlobalZIndex(12),
        ))
        .with_children(|c| {
            // Buscador.
            let label = if rb.query.is_empty() && !rb.focused {
                "Buscar...".to_string()
            } else if rb.focused {
                format!("{}|", rb.query)
            } else {
                rb.query.clone()
            };
            c.spawn((
                Button,
                observe(|_: On<Activate>, mut rb: ResMut<RecipeBrowser>| {
                    rb.focused = true;
                    rb.selected = None;
                }),
                Node {
                    padding: UiRect::axes(px(8), px(5)),
                    border: UiRect::all(px(2)),
                    border_radius: BorderRadius::all(px(5)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.2, 0.14, 0.09)),
                BorderColor::all(if rb.focused { INK } else { EDGE }),
                children![text(
                    label,
                    15.0,
                    if rb.query.is_empty() && !rb.focused {
                        MUTED
                    } else {
                        INK
                    }
                )],
            ));
            match rb.selected {
                None => {
                    let found = search(&rb.query);
                    if found.is_empty() {
                        c.spawn(text("No hay objetos con ese nombre", 14.0, MUTED));
                    }
                    let list: Vec<ItemId> = found.iter().copied().take(MAX_LIST).collect();
                    for chunk in list.chunks(PER_ROW) {
                        c.spawn(Node {
                            column_gap: px(3),
                            ..default()
                        })
                        .with_children(|rw| {
                            for id in chunk {
                                item_cell(rw, &icons, *id, 1);
                            }
                        });
                    }
                    if found.len() > MAX_LIST {
                        c.spawn(text(
                            format!("y {} más: escribe para buscar", found.len() - MAX_LIST),
                            13.0,
                            MUTED,
                        ));
                    }
                }
                Some(id) => {
                    c.spawn(Node {
                        column_gap: px(8),
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|h| {
                        small_button(h, "Atrás", |rb| rb.back());
                        if let Some(ic) = icons.0.get(&id) {
                            h.spawn((
                                ImageNode::new(ic.clone()),
                                Node {
                                    width: px(24),
                                    height: px(24),
                                    ..default()
                                },
                            ));
                        }
                        h.spawn(text(item(id).name_es.clone(), 16.0, INK));
                    });
                    c.spawn(Node {
                        column_gap: px(6),
                        ..default()
                    })
                    .with_children(|t| {
                        let mark = |on: bool, s: &str| {
                            if on { format!("[{s}]") } else { s.to_string() }
                        };
                        small_button(t, &mark(rb.tab == Tab::Recipe, "Receta"), |rb| {
                            rb.tab = Tab::Recipe;
                            rb.page = 0;
                        });
                        small_button(t, &mark(rb.tab == Tab::Uses, "Usos"), |rb| {
                            rb.tab = Tab::Uses;
                            rb.page = 0;
                        });
                    });
                    let list = match rb.tab {
                        Tab::Recipe => recipes_for(id),
                        Tab::Uses => uses_of(id),
                    };
                    if rb.tab == Tab::Uses && is_fuel(id) {
                        let n = item(id).fuel_smelts.unwrap_or(0.0);
                        c.spawn(text(
                            format!("Sirve de combustible ({n} fundiciones)"),
                            14.0,
                            MUTED,
                        ));
                    }
                    if list.is_empty() {
                        c.spawn(text(
                            match rb.tab {
                                Tab::Recipe => "Se encuentra en el mundo",
                                Tab::Uses => "No se usa en ninguna receta",
                            },
                            14.0,
                            MUTED,
                        ));
                    } else {
                        let page = rb.page.min(list.len() - 1);
                        spawn_source(c, &icons, &list[page]);
                        if list.len() > 1 {
                            let total = list.len();
                            c.spawn(Node {
                                column_gap: px(8),
                                align_items: AlignItems::Center,
                                ..default()
                            })
                            .with_children(|pg| {
                                small_button(pg, "<", move |rb| {
                                    rb.page = (rb.page + total - 1) % total;
                                });
                                pg.spawn(text(format!("{}/{}", page + 1, total), 14.0, INK));
                                small_button(pg, ">", move |rb| rb.page = (rb.page + 1) % total);
                            });
                        }
                    }
                }
            }
        });
}

/// Escribe en el buscador cuando tiene el foco.
pub fn type_into_search(
    mut keys: MessageReader<KeyboardInput>,
    ss: Res<ScreenState>,
    mut rb: ResMut<RecipeBrowser>,
) {
    if !shown(&ss) {
        keys.clear();
        if rb.focused {
            rb.focused = false;
        }
        return;
    }
    if !rb.focused {
        keys.clear();
        return;
    }
    for k in keys.read() {
        if k.state != ButtonState::Pressed {
            continue;
        }
        match &k.logical_key {
            Key::Backspace => {
                rb.query.pop();
            }
            Key::Enter => rb.focused = false,
            Key::Character(s) if rb.query.chars().count() < 24 => {
                let add: String = s.chars().filter(|c| !c.is_control()).collect();
                rb.query.push_str(&add);
            }
            Key::Space if rb.query.chars().count() < 24 => rb.query.push(' '),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use survivalforest_core::item::items;

    fn id(n: usize) -> ItemId {
        items()[n].id
    }

    #[test]
    fn open_resets_page_and_tab() {
        let mut b = RecipeBrowser {
            tab: Tab::Uses,
            page: 3,
            ..Default::default()
        };
        b.open(id(1));
        assert_eq!((b.selected, b.tab, b.page), (Some(id(1)), Tab::Recipe, 0));
    }

    #[test]
    fn back_returns_previous() {
        let mut b = RecipeBrowser::default();
        b.open(id(1));
        b.open(id(2));
        b.back();
        assert_eq!(b.selected, Some(id(1)));
        b.back();
        assert_eq!(b.selected, None);
    }

    #[test]
    fn history_capped_at_20() {
        let mut b = RecipeBrowser::default();
        for n in 0..30 {
            b.open(id(n));
        }
        assert_eq!(b.history.len(), HISTORY);
    }
}

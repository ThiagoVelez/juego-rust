//! SurvivalForest: cliente del juego.

// Los sistemas de Bevy reciben muchos parámetros por diseño.
#![allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::type_complexity
)]

mod audio;
mod compass;
mod drops_view;
mod effects;
mod hud;
mod icons;
mod interact;
mod look_view;
mod map_tiles;
mod map_view;
mod menu;
mod mobs_view;
mod mods;
mod net_host;
mod net_remote;
mod net_wire;
mod panorama;
mod player;
mod players_view;
mod recipes_view;
mod render;
mod screens;
mod session;
mod settings;
mod sky;
mod smoke_lan;
mod streaming;
mod survival;
mod texture_pack;
mod textures;
mod weather_view;

use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use render::{BlockMaterial, setup_materials};
use session::{AppState, PendingWorld};
use settings::Settings;
use streaming::{
    FloatingOrigin, RemeshRequest, Streaming, ViewDistance, World, rebase_origin, stream_chunks,
};
use survivalforest_core::GameMode;

/// `--smoke <segundos>`: crea un mundo temporal, entra, espera, guarda `smoke.png` y sale.
#[derive(Resource)]
struct Smoke(f32);

fn arg_after(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

fn main() {
    if let Some(dir) = arg_after("--exportar-sonidos") {
        match audio::export_all(std::path::Path::new(&dir)) {
            Ok(n) => println!("{n} sonidos escritos en {dir}"),
            Err(e) => eprintln!("No se pudieron escribir los sonidos: {e}"),
        }
        return;
    }
    let smoke = std::env::args()
        .any(|a| a == "--smoke" || a == "--smoke-lan")
        .then(|| {
            arg_after("--smoke")
                .or_else(|| arg_after("--smoke-lan"))
                .and_then(|s| s.parse().ok())
                .unwrap_or(20.0)
        });
    let settings = Settings::load();
    texture_pack::ensure_readme(&texture_pack::packs_dir());
    // Los mods se instalan antes de usar cualquier objeto o receta.
    mods::ensure_readme(&mods::mods_dir());
    let (mod_data, mod_list) = mods::scan(&mods::mods_dir(), &settings.disabled_mods);
    survivalforest_core::modding::install(mod_data);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "SurvivalForest".into(),
                    resolution: (1280, 720).into(),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: assets_dir(),
                ..default()
            }),
    )
    .add_plugins(FrameTimeDiagnosticsPlugin::default())
    .add_plugins(MaterialPlugin::<BlockMaterial>::default())
    .add_plugins(MaterialPlugin::<sky::SkyMaterial>::default())
    .init_state::<AppState>()
    .insert_resource(ClearColor(render::HORIZON))
    .insert_resource(ViewDistance(if smoke.is_some() {
        8
    } else {
        settings.view_distance
    }))
    .insert_resource(settings)
    .insert_resource(mod_list)
    .insert_resource(Time::<Fixed>::from_hz(20.0))
    .init_resource::<FloatingOrigin>()
    .init_resource::<players_view::OtherPlayers>()
    .init_resource::<panorama::FogOverride>()
    .init_resource::<Streaming>()
    .init_resource::<sky::GameTime>()
    .init_resource::<player::MoveInput>()
    .init_resource::<interact::OpenRequest>()
    .init_resource::<interact::UiOpen>()
    .init_resource::<screens::ScreenState>()
    .init_resource::<screens::EscConsumed>()
    .init_resource::<screens::RespawnClicked>()
    .init_resource::<interact::Target>()
    .init_resource::<menu::Screen>()
    .init_resource::<menu::UiAction>()
    .init_resource::<menu::CreateForm>()
    .init_resource::<hud::ShowDebug>()
    .init_resource::<recipes_view::RecipeBrowser>()
    .init_resource::<map_view::MapState>()
    .init_resource::<net_host::NetRole>()
    .init_resource::<net_remote::LanBrowser>()
    .init_resource::<net_host::LanRequest>()
    .init_resource::<net_host::Notices>()
    .init_resource::<streaming::ExtraFoci>()
    .add_message::<RemeshRequest>()
    .add_systems(Startup, (setup_materials, sky::setup_sky, hud::setup_icons))
    .add_systems(Update, texture_pack::apply_texture_pack)
    // Estados
    .add_systems(
        OnEnter(AppState::Menu),
        (
            map_view::save_and_drop,
            net_host::close_lan_on_leave,
            session::leave_world.run_if(resource_exists::<World>),
            drops_view::despawn_drops,
            mobs_view::despawn_mobs,
            weather_view::despawn_weather,
            remove_weather_assets,
            screens::reset_screens,
            session::spawn_menu_camera,
            menu::on_enter_menu,
        )
            .chain(),
    )
    .add_systems(
        OnEnter(AppState::Loading),
        (
            session::enter_world.run_if(resource_exists::<session::PendingWorld>),
            session::enter_remote.run_if(resource_exists::<net_remote::PendingRemote>),
            menu::on_enter_loading,
        ),
    )
    .add_systems(
        OnEnter(AppState::InGame),
        (
            menu::on_enter_game,
            hud::spawn_hud,
            look_view::spawn_look,
            (
                open_map.run_if(not(resource_exists::<map_view::MapData>)),
                map_view::spawn_minimap,
            )
                .chain(),
            weather_view::spawn_weather.run_if(not(resource_exists::<weather_view::WeatherAssets>)),
        ),
    )
    .add_systems(
        OnExit(AppState::InGame),
        (
            hud::despawn_hud,
            look_view::despawn_look,
            map_view::despawn_minimap,
        ),
    )
    .add_systems(OnEnter(AppState::Paused), menu::on_enter_pause)
    // Simulación (solo jugando)
    .add_systems(
        FixedUpdate,
        (
            player::physics_step,
            survival::survival_step,
            // En una partida ajena el mundo (criaturas, fuego, clima) lo mueve el anfitrión.
            survival::life_step.run_if(|n: Res<net_host::NetRole>| !n.is_remote()),
            net_host::host_step,
            sky::advance_time,
        )
            .chain()
            // Con la LAN abierta el mundo sigue en marcha aunque el anfitrión esté en pausa.
            .run_if(net_host::sim_running),
    )
    // El cliente LAN habla con el anfitrión también durante la carga (pide las columnas).
    .add_systems(
        FixedUpdate,
        net_remote::remote_step
            .after(survival::survival_step)
            .before(survival::life_step)
            .run_if(net_remote::remote_running),
    )
    .add_systems(
        Update,
        (
            net_host::lan_requests.run_if(resource_exists::<World>),
            net_host::tick_notices,
            net_remote::browse_lan,
            net_remote::interp_remote,
            players_view::show_notices,
            (players_view::collect_others, players_view::sync_players)
                .chain()
                .run_if(players_view::in_world),
        ),
    )
    // Menús
    .add_systems(
        Update,
        (
            menu::type_into_form,
            menu::handle_actions,
            menu::rebuild_menu,
            menu::hover_colors,
            menu::apply_fov,
        )
            .chain(),
    )
    .add_systems(
        Update,
        (menu::update_loading_text, session::finish_loading).run_if(in_state(AppState::Loading)),
    )
    // Mundo cargado (cargando, jugando o en pausa)
    .add_systems(
        Update,
        (player::place_camera, rebase_origin, stream_chunks)
            .chain()
            .run_if(resource_exists::<World>)
            .after(menu::handle_actions),
    )
    // Jugando
    .add_systems(
        Update,
        (
            player::grab_cursor,
            player::read_input,
            interact::select_slot,
            interact::aim,
            interact::edit_blocks,
            interact::drop_held,
            interact::draw_outline,
            drops_view::sync_drops,
            mobs_view::sync_mobs,
            weather_view::update_weather,
            hud::update_hud,
            compass::update,
            screens::open_screens,
            screens::build_screen,
            screens::slot_clicks,
            screens::refresh_screen,
            screens::respawn_button,
            hud::update_debug,
            sky::toggle_fast,
            session::autosave,
        )
            .chain()
            .before(player::place_camera)
            .run_if(in_state(AppState::InGame)),
    )
    .add_systems(
        Update,
        (
            recipes_view::type_into_search,
            recipes_view::build_recipes,
            look_view::update_look,
        )
            .chain()
            .after(screens::refresh_screen)
            .before(player::place_camera)
            .run_if(in_state(AppState::InGame)),
    )
    .add_systems(
        Update,
        (
            map_view::update_tiles,
            map_view::marker_keys,
            map_view::toggle_map,
            map_view::type_marker_name,
            map_view::build_map,
            map_view::update_big_map,
            map_view::build_dialog,
            map_view::update_minimap,
            map_view::autosave_map,
        )
            .chain()
            .after(screens::refresh_screen)
            .before(player::place_camera)
            .run_if(in_state(AppState::InGame)),
    )
    .add_systems(
        Update,
        session::toggle_pause
            .after(screens::open_screens)
            .after(map_view::toggle_map)
            .run_if(|s: Res<State<AppState>>| {
                matches!(s.get(), AppState::InGame | AppState::Paused)
            }),
    )
    .add_systems(Update, sky::apply_time)
    .add_systems(Last, (session::save_on_exit, map_view::save_on_exit));
    // Fuente con tildes y eñes (Nunito, licencia OFL) en lugar de la de Bevy.
    app.world_mut()
        .resource_mut::<Assets<bevy::text::Font>>()
        .insert(
            AssetId::default(),
            bevy::text::Font::from_bytes(
                include_bytes!("../../../assets/fonts/Nunito.ttf").to_vec(),
            ),
        )
        .expect("fuente");
    audio::register(&mut app);
    app.add_systems(Update, (audio::play_sounds, audio::update_loops))
        .add_systems(
            OnEnter(AppState::InGame),
            audio::spawn_loops.run_if(|q: Query<(), With<audio::WeatherLoop>>| q.is_empty()),
        )
        .add_systems(
            OnEnter(AppState::Menu),
            (
                audio::despawn_loops,
                players_view::despawn_players,
                // Después de cerrar el mundo (que guarda su hora).
                panorama::enter_menu.after(session::leave_world),
            ),
        )
        .add_systems(OnExit(AppState::Menu), panorama::exit_menu)
        .add_systems(
            Update,
            (panorama::run_panorama, panorama::walk_panorama)
                .chain()
                .run_if(panorama::in_menu),
        );
    if let Some(s) = smoke {
        app.insert_resource(Smoke(s))
            .add_systems(Startup, smoke_start)
            .add_systems(
                Update,
                (
                    shot_setup,
                    shot_recipe,
                    shot_mobs,
                    shot_map,
                    smoke_open_lan,
                    smoke_lan::start_fake_client.run_if(smoke_lan::enabled),
                    smoke_test,
                ),
            )
            .init_resource::<smoke_lan::FakeClient>();
    }
    app.run();
}

/// Al volver al menú se quitan las partículas del clima (se crean al entrar de nuevo).
fn remove_weather_assets(mut commands: Commands) {
    commands.remove_resource::<weather_view::WeatherAssets>();
}

/// Carpeta `assets`: junto al ejecutable o, en desarrollo, en la raíz del repositorio.
fn assets_dir() -> String {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("assets")));
    if let Some(d) = exe_dir.filter(|d| d.exists()) {
        return d.to_string_lossy().into_owned();
    }
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").into()
}

/// Prueba de arranque: mundo nuevo en una carpeta temporal (semilla fija). Con
/// `--join <ip>` entra en esa partida LAN (con `--name <nombre>`).
fn smoke_start(
    mut commands: Commands,
    mut next: ResMut<NextState<AppState>>,
    mut browser: ResMut<net_remote::LanBrowser>,
    settings: Res<Settings>,
) {
    if let Some(addr) = arg_after("--join").and_then(|a| net_remote::parse_addr(&a)) {
        let name = arg_after("--name")
            .map(|n| settings::valid_name(&n))
            .unwrap_or_else(|| settings.player_name.clone());
        browser.connect(addr, name);
        return;
    }
    let root = std::env::temp_dir().join(format!("survivalforest-smoke-{}", std::process::id()));
    let mode = if std::env::args().any(|a| a == "--creative") {
        GameMode::Creative
    } else {
        GameMode::Survival
    };
    let dir = survivalforest_world::save::create_world_in(&root, "Prueba", 20_261_112, mode)
        .expect("mundo de prueba");
    if let Some(t) = arg_after("--time").and_then(|t| t.parse().ok()) {
        let mut m = survivalforest_world::save::load_meta(&dir).expect("meta");
        m.time_ticks = t;
        survivalforest_world::save::save_meta(&dir, &m).expect("meta");
    }
    commands.insert_resource(PendingWorld(dir));
    next.set(AppState::Loading);
}

/// Depuración: `--shot-screen <hud|inventario|mesa|horno|baul|amoladora|muerte|creativo>`
/// abre esa pantalla con objetos de ejemplo poco antes de la captura de la prueba de humo.
#[allow(clippy::too_many_arguments)]
fn shot_setup(
    time: Res<Time>,
    smoke: Res<Smoke>,
    state: Res<State<AppState>>,
    st: Option<ResMut<survival::PlayerState>>,
    ex: Option<ResMut<survival::WorldExtras>>,
    ss: Option<ResMut<screens::ScreenState>>,
    mut done: Local<bool>,
) {
    let Some(name) = arg_after("--shot-screen") else {
        return;
    };
    let (Some(mut st), Some(mut ex), Some(mut ss)) = (st, ex, ss) else {
        return;
    };
    if *done || *state.get() != AppState::InGame || time.elapsed_secs() < smoke.0 - 4.0 {
        return;
    }
    *done = true;
    use survivalforest_core::item::item_by_key;
    use survivalforest_sim::containers::BlockEntity;
    use survivalforest_sim::inventory::ItemStack;
    let s = |k: &str, n: u16| Some(ItemStack::new(item_by_key(k).expect("objeto"), n));
    st.inv.slots.0[0] = Some(ItemStack {
        wear: 40,
        ..s("pick_stone", 1).expect("pico")
    });
    st.inv.slots.0[1] = s("axe_wood", 1);
    st.inv.slots.0[2] = s("machete_iron", 1);
    st.inv.slots.0[3] = s("cobble", 48);
    st.inv.slots.0[4] = s("platano", 5);
    st.inv.slots.0[5] = s("torch", 16);
    st.inv.slots.0[10] = s("iron_ingot", 7);
    st.inv.slots.0[11] = s("coal", 23);
    st.inv.slots.0[12] = s("mora", 9);
    st.inv.slots.0[20] = s("planks", 64);
    st.vitals.health = 13.0;
    st.vitals.hunger = 15.0;
    st.vitals.air = 9.0;
    st.xp.add(40.0);
    let p = survivalforest_core::BlockPos::new(0, 0, 0);
    ss.screen = match name.as_str() {
        "inventario" => {
            ss.grid[0] = s("log", 2);
            screens::GameScreen::Inventory
        }
        "mesa" => {
            for (i, k) in [
                (0, "planks"),
                (2, "planks"),
                (3, "planks"),
                (4, "stick"),
                (5, "planks"),
                (7, "stick"),
            ] {
                ss.grid[i] = s(k, 1);
            }
            screens::GameScreen::Table(p)
        }
        "horno" => {
            ex.be.on_placed(p, survivalforest_core::block::FURNACE);
            if let Some(BlockEntity::Furnace(f)) = ex.be.0.get_mut(&p) {
                f.input = s("iron_ore_item", 6);
                f.fuel = s("coal", 3);
                f.output = s("iron_ingot", 2);
                f.burn_left = 30.0;
                f.burn_total = 64.0;
                f.progress = 5.0;
            }
            screens::GameScreen::Furnace(p)
        }
        "baul" => {
            ex.be.on_placed(p, survivalforest_core::block::CHEST);
            if let Some(BlockEntity::Chest(c)) = ex.be.0.get_mut(&p) {
                c.slots.0[0] = s("guayaba", 12);
                c.slots.0[4] = s("gold_ingot", 3);
                c.slots.0[13] = s("bricks", 40);
            }
            screens::GameScreen::Chest(p)
        }
        "amoladora" => {
            ss.grind = Some(ItemStack {
                wear: 100,
                ..s("pick_iron", 1).expect("pico")
            });
            screens::GameScreen::Grindstone(p)
        }
        "muerte" => {
            st.vitals.health = 0.0;
            st.dead = true;
            st.death_pos = Some(bevy::math::DVec3::new(120.0, 71.0, -35.0));
            screens::GameScreen::Death
        }
        "creativo" => {
            // `--shot-tab <n>`: pestaña de la lista creativa (0..6).
            if let Some(t) = arg_after("--shot-tab").and_then(|t| t.parse::<usize>().ok()) {
                ss.select_tab(survivalforest_core::category::ItemCategory::ALL[t.min(5)]);
            }
            screens::GameScreen::CreativeList
        }
        _ => screens::GameScreen::None,
    };
}

fn smoke_test(
    mut commands: Commands,
    time: Res<Time>,
    smoke: Res<Smoke>,
    st: Res<Streaming>,
    state: Res<State<AppState>>,
    mut taken: Local<bool>,
    mut wait: Local<f32>,
    mut exit: MessageWriter<AppExit>,
    (net, fake): (Res<net_host::NetRole>, Res<smoke_lan::FakeClient>),
) {
    let t = time.elapsed_secs();
    if !*taken && t >= smoke.0 {
        info!(
            "Prueba: estado {:?}, {} chunks mallados",
            state.get(),
            st.meshed
        );
        if smoke_lan::enabled() {
            info!(
                "Prueba LAN: cliente falso dentro {}, bloque roto {}, jugadores {}",
                fake.joined.load(std::sync::atomic::Ordering::Relaxed),
                fake.broke.load(std::sync::atomic::Ordering::Relaxed),
                net.host().map(|h| h.players()).unwrap_or(1)
            );
        }
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(
                arg_after("--shot-file").unwrap_or_else(|| "smoke.png".into()),
            ));
        *taken = true;
        *wait = t;
    }
    if *taken && t > *wait + 3.0 {
        let ok = st.meshed > 0
            && *state.get() == AppState::InGame
            && (!smoke_lan::enabled() || smoke_lan::ok(&net, &fake));
        exit.write(if ok {
            AppExit::Success
        } else {
            AppExit::error()
        });
    }
}

/// Depuración: `--lan` abre el mundo de la prueba de humo a la LAN al empezar a jugar.
fn smoke_open_lan(
    state: Res<State<AppState>>,
    mut lan: ResMut<net_host::LanRequest>,
    mut done: Local<bool>,
) {
    let open = std::env::args().any(|a| a == "--lan") || smoke_lan::enabled();
    if !*done && *state.get() == AppState::InGame && open {
        *done = true;
        lan.0 = Some(true);
    }
}

/// Depuración: `--shot-receta <clave>` abre la columna de recetas en ese objeto.
use survivalforest_core::item::item_by_key;
fn shot_recipe(mut rb: ResMut<recipes_view::RecipeBrowser>, mut done: Local<bool>) {
    if *done {
        return;
    }
    *done = true;
    if let Some(id) = arg_after("--shot-receta").and_then(|k| item_by_key(&k)) {
        rb.open(id);
    }
}

/// Depuración: `--shot-screen criaturas` pone las 12 criaturas en fila sobre una plataforma.
#[allow(clippy::too_many_arguments)]
fn shot_mobs(
    time: Res<Time>,
    smoke: Res<Smoke>,
    state: Res<State<AppState>>,
    world: Option<ResMut<streaming::World>>,
    ex: Option<ResMut<survival::WorldExtras>>,
    mut remesh: MessageWriter<streaming::RemeshRequest>,
    mut q: Query<(&mut player::Player, &mut player::WorldPos)>,
    mut done: Local<u8>,
    mut base0: Local<Option<survivalforest_core::BlockPos>>,
) {
    if arg_after("--shot-screen").as_deref() != Some("criaturas") {
        return;
    }
    let (Some(mut world), Some(mut ex)) = (world, ex) else {
        return;
    };
    if *state.get() != AppState::InGame || time.elapsed_secs() < smoke.0 - 6.0 {
        return;
    }
    let Ok((mut p, mut wp)) = q.single_mut() else {
        return;
    };
    use bevy::math::DVec3;
    use survivalforest_core::BlockPos;
    let base = *base0.get_or_insert(BlockPos::new(
        wp.pos.x.floor() as i32,
        wp.pos.y.floor() as i32 + 14,
        wp.pos.z.floor() as i32,
    ));
    // Mantener al jugador quieto mirando la fila.
    let eye = DVec3::new(
        base.x as f64 + 0.5,
        base.y as f64 + 2.6,
        base.z as f64 + 10.5,
    );
    wp.pos = eye;
    wp.prev = eye;
    p.vel = DVec3::ZERO;
    p.flying = true;
    p.yaw = 0.0;
    p.pitch = -0.22;
    if *done == 0 {
        *done = 1;
        for dx in -16..=16 {
            for dz in -12..=6 {
                let b = BlockPos::new(base.x + dx, base.y, base.z + dz);
                streaming::set_block(
                    &mut world,
                    b,
                    survivalforest_core::block::GRASS,
                    &mut remesh,
                );
                for dy in 1..10 {
                    let a = BlockPos::new(base.x + dx, base.y + dy, base.z + dz);
                    streaming::set_block(
                        &mut world,
                        a,
                        survivalforest_core::block::AIR,
                        &mut remesh,
                    );
                }
            }
        }
    }
    if *done == 1 && time.elapsed_secs() >= smoke.0 - 1.2 {
        *done = 2;
        let kinds = survivalforest_core::mob::mob_kinds();
        for (i, d) in kinds.iter().enumerate() {
            let row = (i / 6) as f64;
            let col = (i % 6) as f64;
            let k = survivalforest_core::mob::mob_by_key(&d.key).expect("criatura");
            let pos = DVec3::new(
                base.x as f64 - 8.0 + col * 3.3,
                base.y as f64 + 1.0,
                base.z as f64 - 1.0 + row * 4.0,
            );
            ex.mobs.spawn(k, pos, false);
        }
    }
    // Que no paseen ni se desvanezcan durante la foto.
    for m in &mut ex.mobs.list {
        m.vel = DVec3::ZERO;
        m.yaw = std::f32::consts::PI;
    }
}

/// Abre el mapa del mundo cargado (teselas y marcadores de su carpeta).
fn open_map(mut commands: Commands, world: Res<World>, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(map_view::MapData::open(
        Some(world.dir.clone()),
        &mut images,
    ));
}

/// Depuración: `--shot-screen mapa` abre el mapa grande con dos marcadores de ejemplo.
#[allow(clippy::too_many_arguments)]
fn shot_map(
    time: Res<Time>,
    smoke: Res<Smoke>,
    state: Res<State<AppState>>,
    ss: Option<ResMut<screens::ScreenState>>,
    md: Option<ResMut<map_view::MapData>>,
    mut ms: ResMut<map_view::MapState>,
    q: Query<&player::WorldPos>,
    mut done: Local<bool>,
) {
    if *done
        || arg_after("--shot-screen").as_deref() != Some("mapa")
        || *state.get() != AppState::InGame
        || time.elapsed_secs() < smoke.0 - 3.0
    {
        return;
    }
    let (Some(mut ss), Some(mut md), Ok(wp)) = (ss, md, q.single()) else {
        return;
    };
    *done = true;
    use survivalforest_sim::markers::{MarkerColor, MarkerIcon};
    let (x, y, z) = (wp.pos.x as i32, wp.pos.y as i32, wp.pos.z as i32);
    md.markers.add(
        "Casa",
        [x + 30, y, z - 20],
        MarkerColor::Verde,
        MarkerIcon::Casa,
    );
    md.markers.add(
        "Cueva",
        [x - 45, y, z + 35],
        MarkerColor::Naranja,
        MarkerIcon::Cueva,
    );
    md.markers.quick([x - 10, y, z - 60]);
    md.version += 1;
    ms.center = bevy::math::Vec2::new(wp.pos.x as f32, wp.pos.z as f32);
    ms.zoom_idx = 2;
    ss.screen = screens::GameScreen::Map;
}

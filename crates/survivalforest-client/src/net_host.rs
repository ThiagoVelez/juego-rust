//! Partida abierta a la LAN: el anfitrión. Responde a los clientes, valida sus ediciones,
//! reenvía los cambios y manda instantáneas de jugadores, criaturas y objetos.

use crate::audio::{PlaySound, Sfx};
use crate::net_wire::*;
use crate::player::{Mode, Player, WorldPos};
use crate::screens::{GameScreen, ScreenState};
use crate::streaming::{ExtraFoci, RemeshRequest, World, set_block};
use crate::survival::{PlayerState, WorldExtras};
use bevy::ecs::message::MessageCursor;
use bevy::math::DVec3;
use bevy::prelude::*;
use std::collections::HashMap;
use survivalforest_core::block::{AIR, CHEST, FURNACE, FURNACE_LIT};
use survivalforest_core::tuning::tuning;
use survivalforest_core::{BlockPos, ChunkPos};
use survivalforest_net::host::{ConnId, Host, HostEvent, HostInfo};
use survivalforest_net::proto::{ItemSnap, PlayerBlob, PlayerSnap, ToClient, ToHost, Welcome};
use survivalforest_sim::containers::{BlockEntities, BlockEntity};
use survivalforest_sim::drops::{GroundItems, scatter};
use survivalforest_sim::lan::{
    ContainerLocks, PlayerSaveFull, RemotePlayer, load_remote, pickup, save_remote, validate_edit,
};
use survivalforest_sim::mining::drops_for;
use survivalforest_sim::mobs::{MobEvent, Mobs};
use survivalforest_sim::persist::SurvivalSave;
use survivalforest_world::ChunkAccess;
use survivalforest_world::save::PlayerSave;

pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");
/// La conexión del propio anfitrión en los préstamos de baúles (las de red empiezan en 1).
pub const HOST_CONN: ConnId = 0;
/// Radio de las instantáneas de criaturas y objetos.
const SNAP_RADIUS: f64 = 64.0;
const MAX_MOBS: usize = 128;
const MAX_ITEMS: usize = 256;
/// Distancia a la que un cliente oye los sonidos del mundo.
const HEAR_RADIUS: f64 = 48.0;

/// Avisos de unos 5 segundos arriba a la izquierda («Ana se unió a la partida»).
#[derive(Resource, Default)]
pub struct Notices(pub Vec<(String, f32)>);

impl Notices {
    pub fn push(&mut self, s: impl Into<String>) {
        self.0.push((s.into(), 5.0));
        if self.0.len() > 5 {
            self.0.remove(0);
        }
    }
}

pub struct HostSession {
    pub host: Host,
    pub remotes: HashMap<ConnId, RemotePlayer>,
    pub locks: ContainerLocks,
    next_id: u32,
    tick: u32,
    spawn: [i32; 3],
    /// Daño a jugadores remotos pendiente de enviar: (id de jugador, daño, desde dónde).
    pub hurts: Vec<(u32, f32, DVec3)>,
}

impl HostSession {
    pub fn players(&self) -> usize {
        1 + self.remotes.len()
    }

    fn conn_of(&self, player_id: u32) -> Option<ConnId> {
        self.remotes
            .values()
            .find(|r| r.id == player_id)
            .map(|r| r.conn)
    }

    /// Cómo ven las criaturas a los jugadores remotos.
    pub fn views(&self) -> Vec<survivalforest_sim::mobs::PlayerView> {
        self.remotes
            .values()
            .map(|r| survivalforest_sim::mobs::PlayerView {
                id: r.id,
                feet: r.pos,
                mode: r.mode,
                held: r.held,
                alive: r.alive,
            })
            .collect()
    }

    fn save_all(&self, dir: &std::path::Path) {
        for r in self.remotes.values() {
            if let Err(e) = save_remote(dir, &r.name, &r.last_save) {
                warn!("No se pudo guardar a {}: {e}", r.name);
            }
        }
    }
}

/// Quién es este programa en la red.
#[derive(Resource, Default)]
pub enum NetRole {
    #[default]
    Offline,
    Host(Box<HostSession>),
    Remote(Box<crate::net_remote::RemoteSession>),
}

impl NetRole {
    pub fn host(&self) -> Option<&HostSession> {
        match self {
            NetRole::Host(h) => Some(h),
            _ => None,
        }
    }
    pub fn host_mut(&mut self) -> Option<&mut HostSession> {
        match self {
            NetRole::Host(h) => Some(h),
            _ => None,
        }
    }
    pub fn remote(&self) -> Option<&crate::net_remote::RemoteSession> {
        match self {
            NetRole::Remote(r) => Some(r),
            _ => None,
        }
    }
    pub fn remote_mut(&mut self) -> Option<&mut crate::net_remote::RemoteSession> {
        match self {
            NetRole::Remote(r) => Some(r),
            _ => None,
        }
    }
    pub fn is_remote(&self) -> bool {
        matches!(self, NetRole::Remote(_))
    }
}

/// La simulación corre jugando y, con la LAN abierta, también en la pausa del anfitrión.
pub fn sim_running(state: Res<State<crate::AppState>>, net: Res<NetRole>) -> bool {
    match state.get() {
        crate::AppState::InGame => true,
        crate::AppState::Paused => !matches!(*net, NetRole::Offline),
        _ => false,
    }
}

/// Lo pedido desde la pausa: abrir (true) o cerrar (false) la LAN.
#[derive(Resource, Default)]
pub struct LanRequest(pub Option<bool>);

/// Separa los ataques a jugadores remotos (id distinto de 0) del resto de sucesos.
pub fn split_remote_attacks(ev: Vec<MobEvent>) -> (Vec<MobEvent>, Vec<(u32, f32, DVec3)>) {
    let mut local = Vec::new();
    let mut remote = Vec::new();
    for e in ev {
        match e {
            MobEvent::AttackPlayer {
                player,
                damage,
                from,
            } if player != 0 => remote.push((player, damage, from)),
            e => local.push(e),
        }
    }
    (local, remote)
}

/// Criaturas a menos de `radius` de `at`, de la más cercana a la más lejana, hasta `max`.
pub fn nearest_mobs(mobs: &Mobs, at: DVec3, radius: f64, max: usize) -> Vec<MobSnap> {
    let mut v: Vec<(f64, &survivalforest_sim::mobs::Mob)> = mobs
        .list
        .iter()
        .map(|m| (m.pos.distance(at), m))
        .filter(|(d, _)| *d <= radius)
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.into_iter().take(max).map(|(_, m)| mob_snap(m)).collect()
}

/// Objetos (y orbes, con cantidad 0) a menos de `radius` de `at`, hasta `max`.
pub fn nearest_items(items: &GroundItems, at: DVec3, radius: f64, max: usize) -> Vec<ItemSnap> {
    let mut v: Vec<(f64, ItemSnap)> = items
        .0
        .iter()
        .map(|it| {
            let stack = match &it.stack {
                Some(s) => stack_to_net(s),
                None => NetStack {
                    item: 0,
                    count: 0,
                    wear: 0,
                },
            };
            (
                it.pos.distance(at),
                ItemSnap {
                    id: it.id,
                    stack,
                    pos: pos(it.pos),
                },
            )
        })
        .filter(|(d, _)| *d <= radius)
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.into_iter().take(max).map(|(_, s)| s).collect()
}

/// Un cliente devuelve un baúl u horno: se acepta si el bloque sigue siendo de ese tipo y los
/// bytes son un contenido válido del mismo tipo.
pub fn apply_close(
    be: &mut BlockEntities,
    pos: BlockPos,
    bytes: &[u8],
    w: &impl ChunkAccess,
) -> bool {
    let Ok(e) = postcard::from_bytes::<BlockEntity>(bytes) else {
        return false;
    };
    let b = w.block_at(pos);
    let ok = match &e {
        BlockEntity::Chest(_) => b == Some(CHEST),
        BlockEntity::Furnace(_) => b == Some(FURNACE) || b == Some(FURNACE_LIT),
    };
    if ok {
        be.0.insert(pos, e);
    }
    ok
}

fn blob_of(s: &PlayerSaveFull) -> PlayerBlob {
    PlayerBlob {
        pos: s.player.pos,
        yaw: s.player.yaw,
        pitch: s.player.pitch,
        flying: s.player.flying,
        survival: postcard::to_stdvec(&s.survival).unwrap_or_default(),
    }
}

fn save_of(b: &PlayerBlob) -> Option<PlayerSaveFull> {
    let survival: SurvivalSave = postcard::from_bytes(&b.survival).ok()?;
    b.pos
        .iter()
        .all(|v| v.is_finite())
        .then_some(PlayerSaveFull {
            player: PlayerSave {
                pos: b.pos,
                yaw: b.yaw,
                pitch: b.pitch,
                flying: b.flying,
            },
            survival,
        })
}

/// Abre o cierra la LAN según lo pedido en la pausa.
#[allow(clippy::too_many_arguments)]
pub fn lan_requests(
    mut req: ResMut<LanRequest>,
    mut net: ResMut<NetRole>,
    mut world: ResMut<World>,
    mut notices: ResMut<Notices>,
    mut foci: ResMut<ExtraFoci>,
    settings: Res<crate::settings::Settings>,
    mode: Res<Mode>,
    st: Res<PlayerState>,
) {
    let Some(open) = req.0.take() else { return };
    if open {
        if net.host().is_some() {
            return;
        }
        let info = HostInfo {
            mods: survivalforest_core::modding::fingerprint(),
            ..HostInfo::lan(
                &world.meta.name,
                &settings.player_name,
                mode_to_u8(mode.0),
                GAME_VERSION,
            )
        };
        match Host::open(info) {
            Ok(host) => {
                notices.push(format!("Mundo abierto en la LAN (puerto {})", host.port()));
                let spawn = st.spawn.unwrap_or_else(|| {
                    let p = crate::session::spawn_point(&world.gen_);
                    [p.x, p.y, p.z]
                });
                world.log_edits = true;
                world.edits.clear();
                *net = NetRole::Host(Box::new(HostSession {
                    host,
                    remotes: HashMap::new(),
                    locks: ContainerLocks::default(),
                    next_id: 1,
                    tick: 0,
                    spawn,
                    hurts: Vec::new(),
                }));
            }
            Err(e) => {
                warn!("No se pudo abrir la LAN: {e}");
                notices.push("No se pudo abrir la LAN");
            }
        }
    } else {
        close_host(&mut net, &mut world, &mut foci);
        notices.push("La partida LAN se cerró");
    }
}

fn close_host(net: &mut NetRole, world: &mut World, foci: &mut ExtraFoci) {
    if let NetRole::Host(h) = std::mem::take(net) {
        h.save_all(&world.dir);
        h.host.close();
    }
    world.log_edits = false;
    world.edits.clear();
    foci.0.clear();
}

/// Al salir del mundo se cierra la LAN (y se guardan los remotos). Un cliente envía su estado
/// y se despide.
pub fn close_lan_on_leave(
    mut net: ResMut<NetRole>,
    world: Option<ResMut<World>>,
    mut foci: ResMut<ExtraFoci>,
    st: Option<Res<PlayerState>>,
    q: Query<(&Player, &WorldPos)>,
) {
    if let NetRole::Remote(r) = &*net {
        if let (Some(st), Some((p, wp))) = (st.as_deref(), q.iter().next()) {
            r.send(ToHost::PlayerState(crate::net_remote::player_blob(
                p, wp, st,
            )));
        }
        r.client.close();
        *net = NetRole::Offline;
        return;
    }
    if let Some(mut w) = world {
        close_host(&mut net, &mut w, &mut foci);
    } else {
        *net = NetRole::Offline;
    }
}

/// Tick de 20 Hz del anfitrión, después de `life_step`.
#[allow(clippy::too_many_arguments)]
pub fn host_step(
    mut net: ResMut<NetRole>,
    mut world: ResMut<World>,
    mut ex: ResMut<WorldExtras>,
    mut st: ResMut<PlayerState>,
    mut notices: ResMut<Notices>,
    mut foci: ResMut<ExtraFoci>,
    gt: Res<crate::sky::GameTime>,
    mode: Res<Mode>,
    settings: Res<crate::settings::Settings>,
    ss: Res<ScreenState>,
    mut remesh: MessageWriter<RemeshRequest>,
    // Lee y escribe sonidos: un lector y un escritor del mismo tipo chocarían en Bevy.
    mut sound_msgs: ResMut<Messages<PlaySound>>,
    mut sound_cursor: Local<MessageCursor<PlaySound>>,
    q: Single<(&Player, &WorldPos)>,
) {
    let Some(h) = net.host_mut() else {
        sound_cursor.clear(&sound_msgs);
        return;
    };
    let (p, wp) = *q;
    let mode = mode.0;
    let ex = &mut *ex;
    let dir = world.dir.clone();
    h.tick = h.tick.wrapping_add(1);

    // El anfitrión tiene prestado lo que tenga abierto en pantalla.
    h.locks.drop_conn(HOST_CONN);
    if let GameScreen::Chest(pos) | GameScreen::Furnace(pos) = ss.screen {
        h.locks.try_open(pos, HOST_CONN);
    }

    let mut new_sounds: Vec<PlaySound> = Vec::new();
    for ev in h.host.poll() {
        match ev {
            HostEvent::Joining { conn, name } => {
                let id = h.next_id;
                h.next_id += 1;
                let saved = load_remote(&dir, &name);
                let last_save = saved.clone().unwrap_or_else(|| PlayerSaveFull {
                    player: PlayerSave {
                        pos: [
                            h.spawn[0] as f64 + 0.5,
                            h.spawn[1] as f64,
                            h.spawn[2] as f64 + 0.5,
                        ],
                        yaw: 0.0,
                        pitch: 0.0,
                        flying: false,
                    },
                    survival: SurvivalSave::default(),
                });
                h.host.accept(
                    conn,
                    Welcome {
                        player_id: id,
                        world: world.meta.name.clone(),
                        seed: world.meta.seed,
                        mode: mode_to_u8(mode),
                        time_ticks: gt.time.ticks,
                        sky: sky_to_u8(ex.weather.sky),
                        spawn: h.spawn,
                        save: saved.as_ref().map(blob_of),
                    },
                );
                let text = format!("{name} se unió a la partida");
                h.host.broadcast(ToClient::Notice(text.clone()));
                notices.push(text);
                h.remotes.insert(
                    conn,
                    RemotePlayer {
                        conn,
                        id,
                        name,
                        pos: DVec3::from_array(last_save.player.pos),
                        yaw: last_save.player.yaw,
                        pitch: last_save.player.pitch,
                        held: None,
                        mode,
                        flying: last_save.player.flying,
                        alive: true,
                        last_save,
                    },
                );
            }
            HostEvent::Left { conn } => {
                // Lo prestado se libera: el anfitrión conserva el último contenido conocido.
                h.locks.drop_conn(conn);
                if let Some(r) = h.remotes.remove(&conn) {
                    if let Err(e) = save_remote(&dir, &r.name, &r.last_save) {
                        warn!("No se pudo guardar a {}: {e}", r.name);
                    }
                    let text = format!("{} salió de la partida", r.name);
                    h.host.broadcast(ToClient::Notice(text.clone()));
                    notices.push(text);
                }
            }
            HostEvent::Msg { conn, msg } => {
                let Some(r) = h.remotes.get_mut(&conn) else {
                    continue;
                };
                match msg {
                    ToHost::Move {
                        pos: at,
                        yaw,
                        pitch,
                        held,
                        flying,
                        alive,
                    } => {
                        if at.iter().all(|v| v.is_finite()) {
                            r.pos = dvec(at);
                        }
                        r.yaw = yaw;
                        r.pitch = pitch;
                        r.held = held.and_then(item_from_u16);
                        r.flying = flying;
                        r.alive = alive;
                    }
                    ToHost::WantColumn(x, z) => {
                        let bytes = world.encoded(ChunkPos::new(x, z));
                        h.host.send(conn, ToClient::Column(x, z, bytes));
                    }
                    ToHost::Break(bp) => {
                        let at = block_pos(bp);
                        if validate_edit(r.pos, at, false, &*world) {
                            let b = world.block_at(at).unwrap_or(AIR);
                            let held = r
                                .held
                                .map(|i| survivalforest_sim::inventory::ItemStack::new(i, 1));
                            let seed = (h.tick as u64) ^ ((at.x as u64) << 32) ^ (at.z as u64);
                            let (drops, xp) = drops_for(b, held.as_ref(), r.mode, seed);
                            set_block(&mut world, at, AIR, &mut remesh);
                            h.locks.forget(at);
                            ex.be.on_broken(at, &mut ex.items);
                            let c =
                                DVec3::new(at.x as f64 + 0.5, at.y as f64 + 0.5, at.z as f64 + 0.5);
                            scatter(&mut ex.items, c, drops, tuning().ground_item_ttl);
                            if r.mode == survivalforest_core::GameMode::Survival && xp > 0 {
                                ex.items.spawn_orb(c, xp as f32, tuning().ground_item_ttl);
                            }
                        } else {
                            let b = world.block_at(at).unwrap_or(AIR);
                            h.host.send(conn, ToClient::Blocks(vec![(bp, b.0)]));
                        }
                    }
                    ToHost::Place(bp, id) => {
                        let at = block_pos(bp);
                        let ok = block_from_u16(id)
                            .filter(|_| validate_edit(r.pos, at, true, &*world))
                            .filter(|b| set_block(&mut world, at, *b, &mut remesh));
                        match ok {
                            Some(b) => ex.be.on_placed(at, b),
                            None => {
                                let b = world.block_at(at).unwrap_or(AIR);
                                h.host.send(conn, ToClient::Blocks(vec![(bp, b.0)]));
                            }
                        }
                    }
                    ToHost::Attack(mob, held) => {
                        let eye = r.pos + DVec3::Y * survivalforest_sim::physics::EYE_HEIGHT;
                        let near = ex
                            .mobs
                            .get(mob)
                            .is_some_and(|m| m.pos.distance(r.pos) < 8.0);
                        if near {
                            let dmg = survivalforest_core::item::attack_damage(
                                held.and_then(item_from_u16),
                            );
                            let ev = ex.mobs.hit(mob, dmg, eye, r.id);
                            let mut vel = DVec3::ZERO;
                            crate::survival::apply_mob_events(
                                ev,
                                &mut st,
                                ex,
                                mode,
                                &mut vel,
                                wp.pos,
                                &mut new_sounds,
                            );
                        }
                    }
                    ToHost::Feed(mob, item) => {
                        let near = ex
                            .mobs
                            .get(mob)
                            .is_some_and(|m| m.pos.distance(r.pos) < 8.0);
                        let ok = near && item_from_u16(item).is_some_and(|i| ex.mobs.feed(mob, i));
                        h.host.send(conn, ToClient::Fed(mob, ok));
                    }
                    ToHost::Pickup(id) => {
                        if let Some(s) = pickup(&mut ex.items, id, r.pos) {
                            h.host.send(conn, ToClient::Picked(id, stack_to_net(&s)));
                        } else if let Some(i) = ex.items.0.iter().position(|it| {
                            it.id == id && it.stack.is_none() && it.pos.distance(r.pos) < 2.5
                        }) {
                            // Orbe de experiencia: viaja como pila vacía con la experiencia en `wear`.
                            let orb = ex.items.0.remove(i);
                            let xp = orb.xp.round().clamp(0.0, u16::MAX as f32) as u16;
                            h.host.send(
                                conn,
                                ToClient::Picked(
                                    id,
                                    NetStack {
                                        item: 0,
                                        count: 0,
                                        wear: xp,
                                    },
                                ),
                            );
                        }
                    }
                    ToHost::DropItems {
                        stacks,
                        pos: at,
                        xp,
                    } => {
                        if at.iter().all(|v| v.is_finite()) && dvec(at).distance(r.pos) < 8.0 {
                            let stacks: Vec<_> = stacks.iter().filter_map(stack_from_net).collect();
                            let t = tuning();
                            scatter(&mut ex.items, dvec(at), stacks, t.death_item_ttl);
                            if xp.is_finite() && xp > 0.0 {
                                ex.items
                                    .spawn_orb(dvec(at), xp.min(10_000.0), t.death_item_ttl);
                            }
                        }
                    }
                    ToHost::OpenContainer(bp) => {
                        let at = block_pos(bp);
                        let b = world.block_at(at);
                        let is_box = matches!(b, Some(CHEST) | Some(FURNACE) | Some(FURNACE_LIT));
                        if !is_box || !validate_edit(r.pos, at, false, &*world) {
                            continue;
                        }
                        if !h.locks.try_open(at, conn) {
                            h.host.send(conn, ToClient::ContainerBusy);
                            continue;
                        }
                        if b == Some(CHEST) {
                            let gen_ = world.gen_.clone();
                            ex.be
                                .open_or_loot(at, |p| gen_.is_village_chest(p), gen_.seed);
                        } else if let Some(b) = b {
                            ex.be.on_placed(at, b);
                        }
                        if let Some(e) = ex.be.0.get(&at) {
                            let bytes = postcard::to_stdvec(e).unwrap_or_default();
                            h.host.send(conn, ToClient::Container(bp, bytes));
                        }
                    }
                    ToHost::CloseContainer(bp, bytes) => {
                        let at = block_pos(bp);
                        if h.locks.close(at, conn) {
                            apply_close(&mut ex.be, at, &bytes, &*world);
                        }
                    }
                    ToHost::PlayerState(blob) => {
                        if let Some(s) = save_of(&blob) {
                            r.last_save = s;
                            if let Err(e) = save_remote(&dir, &r.name, &r.last_save) {
                                warn!("No se pudo guardar a {}: {e}", r.name);
                            }
                        }
                    }
                    ToHost::Hello(_) | ToHost::Ping | ToHost::Bye => {}
                }
            }
        }
    }

    // Cambios de bloques de todos (también el fuego y las ediciones del anfitrión).
    if !world.edits.is_empty() {
        let edits: Vec<_> = world.edits.drain(..).map(|(p, b)| (bpos(p), b.0)).collect();
        for chunk in edits.chunks(4096) {
            h.host.broadcast(ToClient::Blocks(chunk.to_vec()));
        }
    }

    // Columnas cargadas y regiones leídas alrededor de cada remoto.
    foci.0 = h
        .remotes
        .values()
        .map(|r| BlockPos::new(r.pos.x.floor() as i32, 0, r.pos.z.floor() as i32).chunk())
        .collect();
    for r in h.remotes.values() {
        crate::survival::load_nearby_regions(&dir, ex, r.pos);
    }
    ex.items.ensure_ids();

    // Daño a remotos (criaturas y rayos).
    for (id, damage, from) in h.hurts.drain(..).collect::<Vec<_>>() {
        if let Some(conn) = h.conn_of(id) {
            h.host.send(
                conn,
                ToClient::Hurt {
                    damage,
                    from: pos(from),
                },
            );
        }
    }

    // Sonidos del mundo, a quien esté cerca.
    let mut all_sounds: Vec<PlaySound> = sound_cursor.read(&sound_msgs).copied().collect();
    for s in new_sounds {
        sound_msgs.write(s);
        all_sounds.push(s);
    }
    // Lo recién escrito ya se envió: que el cursor no lo vuelva a leer.
    sound_cursor.clear(&sound_msgs);
    for s in all_sounds {
        let (Some(at), false) = (s.pos, matches!(s.what, Sfx::PlayerHurt)) else {
            continue;
        };
        for r in h
            .remotes
            .values()
            .filter(|r| r.pos.distance(at) < HEAR_RADIUS)
        {
            h.host.send(
                r.conn,
                ToClient::Sound {
                    what: sfx_to_u16(s.what),
                    pos: Some(pos(at)),
                },
            );
        }
    }

    // Instantáneas.
    let me = PlayerSnap {
        id: 0,
        name: settings.player_name.clone(),
        pos: pos(wp.pos),
        yaw: p.yaw,
        pitch: p.pitch,
        held: st.inv.held().map(|s| s.item.0),
        alive: !st.dead,
    };
    let snaps: Vec<PlayerSnap> = std::iter::once(me)
        .chain(h.remotes.values().map(|r| PlayerSnap {
            id: r.id,
            name: r.name.clone(),
            pos: pos(r.pos),
            yaw: r.yaw,
            pitch: r.pitch,
            held: r.held.map(|i| i.0),
            alive: r.alive,
        }))
        .collect();
    for r in h.remotes.values() {
        let others: Vec<PlayerSnap> = snaps.iter().filter(|s| s.id != r.id).cloned().collect();
        h.host.send(r.conn, ToClient::Players(others));
        if h.tick % 2 == 0 {
            let mobs = nearest_mobs(&ex.mobs, r.pos, SNAP_RADIUS, MAX_MOBS);
            h.host.send(r.conn, ToClient::Mobs(mobs));
        }
        if h.tick % 5 == 0 {
            let items = nearest_items(&ex.items, r.pos, SNAP_RADIUS, MAX_ITEMS);
            h.host.send(r.conn, ToClient::Items(items));
        }
    }
    let strike_now = ex
        .last_strike
        .filter(|(_, age)| *age == 0.0)
        .map(|(p, _)| pos(p));
    if h.tick % 20 == 0 || strike_now.is_some() {
        h.host.broadcast(ToClient::Sky {
            time_ticks: gt.time.ticks,
            sky: sky_to_u8(ex.weather.sky),
            strike: strike_now,
        });
    }
}

/// Los avisos se apagan solos.
pub fn tick_notices(time: Res<Time>, mut n: ResMut<Notices>) {
    let dt = time.delta_secs();
    for (_, t) in &mut n.0 {
        *t -= dt;
    }
    n.0.retain(|(_, t)| *t > 0.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use survivalforest_core::ChunkPos;
    use survivalforest_core::block::{CHEST, STONE};
    use survivalforest_core::item::item_by_key;
    use survivalforest_core::mob::MobKind;
    use survivalforest_sim::containers::BlockEntities;
    use survivalforest_sim::drops::GroundItems;
    use survivalforest_sim::furnace::Chest;
    use survivalforest_sim::inventory::ItemStack;
    use survivalforest_sim::mobs::{MobEvent, Mobs};
    use survivalforest_world::{ChunkAccess, ChunkColumn};

    #[test]
    fn remote_attacks_split_out() {
        let ev = vec![
            MobEvent::AttackPlayer {
                player: 0,
                damage: 2.0,
                from: DVec3::ZERO,
            },
            MobEvent::AttackPlayer {
                player: 3,
                damage: 4.0,
                from: DVec3::X,
            },
            MobEvent::Born { id: 9 },
        ];
        let (local, remote) = split_remote_attacks(ev);
        assert_eq!(local.len(), 2);
        assert_eq!(remote, vec![(3, 4.0, DVec3::X)]);
    }

    #[test]
    fn mob_snapshot_nearest_and_capped() {
        let mut m = Mobs::new(1);
        for i in 0..200 {
            m.spawn(MobKind(0), DVec3::new(i as f64, 61.0, 0.0), false);
        }
        let s = nearest_mobs(&m, DVec3::new(0.0, 61.0, 0.0), 64.0, 128);
        assert_eq!(s.len(), 65, "solo las que están a 64 bloques o menos");
        assert_eq!(s[0].pos[0], 0.0, "la más cercana primero");
        let s = nearest_mobs(&m, DVec3::new(100.0, 61.0, 0.0), 1000.0, 128);
        assert_eq!(s.len(), 128);
    }

    #[test]
    fn item_snapshot_skips_orbs_and_far() {
        let mut g = GroundItems::default();
        let coal = ItemStack::new(item_by_key("coal").unwrap(), 2);
        g.spawn(DVec3::new(1.0, 61.0, 0.0), coal.clone(), 300.0);
        g.spawn(DVec3::new(500.0, 61.0, 0.0), coal, 300.0);
        g.spawn_orb(DVec3::new(2.0, 61.0, 0.0), 3.0, 300.0);
        let s = nearest_items(&g, DVec3::new(0.0, 61.0, 0.0), 64.0, 256);
        assert_eq!(s.len(), 2, "el objeto cercano y el orbe");
        assert!(
            s.iter().any(|i| i.stack.count == 0),
            "el orbe va con cantidad 0"
        );
    }

    #[test]
    fn closed_container_checked() {
        let c = ChunkColumn::new(ChunkPos::new(0, 0));
        let mut w = std::collections::HashMap::from([(c.pos, c)]);
        let pos = BlockPos::new(2, 61, 2);
        let put = |w: &mut std::collections::HashMap<ChunkPos, ChunkColumn>, b| {
            w.column_mut(pos.chunk()).unwrap().set(pos.local(), b)
        };
        put(&mut w, CHEST);
        let mut be = BlockEntities::default();
        be.on_placed(pos, CHEST);
        let mut c = Chest::default();
        c.slots.0[0] = Some(ItemStack::new(item_by_key("coal").unwrap(), 5));
        let bytes = postcard::to_stdvec(&BlockEntity::Chest(c.clone())).unwrap();
        assert!(apply_close(&mut be, pos, &bytes, &w));
        assert_eq!(be.0.get(&pos), Some(&BlockEntity::Chest(c)));
        assert!(!apply_close(&mut be, pos, b"basura", &w));
        put(&mut w, STONE);
        assert!(!apply_close(&mut be, pos, &bytes, &w), "ya no es un baúl");
    }
}

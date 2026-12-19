//! Partida LAN vista desde un cliente: conexión desde la pantalla Multijugador, columnas y
//! cambios que llegan del anfitrión, instantáneas interpoladas y mensajes que se envían en
//! lugar de tocar el mundo.

use crate::audio::{PlaySound, Sfx};
use crate::interact::OpenRequest;
use crate::net_host::{GAME_VERSION, NetRole, Notices};
use crate::net_wire::*;
use crate::player::{Mode, Player, WorldPos};
use crate::screens::{GameScreen, ScreenState};
use crate::streaming::{RemeshRequest, World, set_block};
use crate::survival::{PlayerState, WorldExtras};
use bevy::math::DVec3;
use bevy::prelude::*;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use survivalforest_core::block::{CHEST, FURNACE, FURNACE_LIT};
use survivalforest_core::tuning::tuning;
use survivalforest_core::{BlockPos, GameMode};
use survivalforest_net::client::{Client, Listener};
use survivalforest_net::discovery::Announce;
use survivalforest_net::proto::{
    Hello, ItemSnap, PlayerBlob, PlayerSnap, ToClient, ToHost, Welcome,
};
use survivalforest_net::{GAME_PORT, PROTOCOL};
use survivalforest_sim::containers::BlockEntity;
use survivalforest_sim::drops::{GroundItem, GroundItems};
use survivalforest_sim::inventory::ItemStack;
use survivalforest_sim::lan::Interp;
use survivalforest_sim::mobs::{Mob, Mobs};

/// Mensaje al volver al menú si se cae la partida.
pub const LOST: &str = "Se perdió la conexión con el anfitrión";
/// Los objetos que son copia de los del anfitrión llevan esta duración (nunca caducan aquí).
const MIRROR_TTL: f32 = f32::MAX;

/// `ip` o `ip:puerto` (o `localhost`). Sin puerto, el 47800.
pub fn parse_addr(s: &str) -> Option<SocketAddr> {
    let s = s.trim();
    if let Ok(a) = s.parse::<SocketAddr>() {
        return Some(a);
    }
    if s.eq_ignore_ascii_case("localhost") {
        return Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), GAME_PORT));
    }
    if let Some((h, p)) = s.rsplit_once(':')
        && h.eq_ignore_ascii_case("localhost")
        && let Ok(p) = p.parse::<u16>()
    {
        return Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), p));
    }
    s.parse::<IpAddr>()
        .ok()
        .map(|ip| SocketAddr::new(ip, GAME_PORT))
}

/// Cambia la copia local de los objetos del anfitrión por la instantánea (los objetos propios,
/// aún sin enviar, se conservan).
pub fn mirror_items(items: &mut GroundItems, snaps: &[ItemSnap]) {
    items.0.retain(|it| it.ttl != MIRROR_TTL);
    for s in snaps {
        let stack = stack_from_net(&s.stack);
        let xp = if stack.is_none() { 1.0 } else { 0.0 };
        items.0.push(GroundItem {
            id: s.id,
            pos: dvec(s.pos),
            vel: DVec3::ZERO,
            stack,
            xp,
            age: 10.0,
            ttl: MIRROR_TTL,
        });
    }
}

/// Saca los objetos tirados en este cliente (al tirar, cerrar una pantalla o morir) para
/// enviárselos al anfitrión: las pilas y la experiencia de los orbes.
pub fn take_local_items(items: &mut GroundItems) -> (Vec<ItemStack>, f32) {
    let mut stacks = Vec::new();
    let mut xp = 0.0;
    items.0.retain(|it| {
        if it.ttl == MIRROR_TTL {
            return true;
        }
        if let Some(s) = &it.stack {
            stacks.push(s.clone());
        }
        xp += it.xp;
        false
    });
    (stacks, xp)
}

/// Otro jugador, tal como se dibuja.
pub struct Figure {
    pub name: String,
    pub pos: Interp<DVec3>,
    pub yaw: f32,
    pub pitch: f32,
    pub held: Option<u16>,
    pub alive: bool,
}

pub struct RemoteSession {
    pub client: Client,
    pub player_id: u32,
    pub players: HashMap<u32, Figure>,
    mobs: HashMap<u32, (Mob, Interp<DVec3>)>,
    /// Objetos ya pedidos y cuándo (para no pedirlos en cada tick).
    asked: HashMap<u64, f64>,
    t_state: f32,
    /// Baúl u horno prestado y abierto en pantalla.
    pub open_box: Option<BlockPos>,
    /// Pedido al anfitrión, a la espera de su contenido.
    pub waiting_box: Option<BlockPos>,
}

impl RemoteSession {
    pub fn new(client: Client, w: &Welcome) -> Self {
        RemoteSession {
            client,
            player_id: w.player_id,
            players: HashMap::new(),
            mobs: HashMap::new(),
            asked: HashMap::new(),
            t_state: 0.0,
            open_box: None,
            waiting_box: None,
        }
    }

    pub fn send(&self, m: ToHost) {
        self.client.send(m);
    }

    pub fn peer(&self) -> SocketAddr {
        self.client.peer()
    }
}

/// El estado del jugador tal como se guarda en el anfitrión.
pub fn player_blob(p: &Player, wp: &WorldPos, st: &PlayerState) -> PlayerBlob {
    PlayerBlob {
        pos: pos(wp.pos),
        yaw: p.yaw,
        pitch: p.pitch,
        flying: p.flying,
        survival: postcard::to_stdvec(&st.to_save()).unwrap_or_default(),
    }
}

/// Bienvenida pendiente: se usa al entrar en la carga (`session::enter_remote`).
#[derive(Resource)]
pub struct PendingRemote(pub Welcome);

/// Pantalla Multijugador: partidas vistas, campo de IP y conexión en curso.
#[derive(Resource, Default)]
pub struct LanBrowser {
    pub listener: Option<Listener>,
    pub games: Vec<(SocketAddr, Announce)>,
    pub ip: String,
    pub error: Option<String>,
    pub connecting: bool,
    result: Option<Mutex<Receiver<Result<(Client, Welcome), String>>>>,
    /// Al volver al menú, abrir la pantalla Multijugador (tras perder la conexión).
    pub back_to_lan: bool,
}

impl LanBrowser {
    pub fn start(&mut self) {
        if self.listener.is_none() {
            self.listener = Some(Listener::start());
        }
        self.games.clear();
    }

    pub fn stop(&mut self) {
        self.listener = None;
        self.games.clear();
    }

    /// Conecta en otro hilo para no congelar la ventana.
    pub fn connect(&mut self, addr: SocketAddr, name: String) {
        if self.connecting {
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let hello = Hello {
                protocol: PROTOCOL,
                game_version: GAME_VERSION.to_string(),
                name,
                mods: survivalforest_core::modding::fingerprint(),
            };
            let _ = tx.send(Client::connect(addr, hello, Duration::from_secs(10)));
        });
        self.result = Some(Mutex::new(rx));
        self.connecting = true;
        self.error = None;
    }
}

/// Lista de partidas (cada segundo) y resultado de la conexión.
pub fn browse_lan(
    time: Res<Time<Real>>,
    mut last: Local<f64>,
    mut b: ResMut<LanBrowser>,
    mut net: ResMut<NetRole>,
    mut commands: Commands,
    mut next: ResMut<NextState<crate::AppState>>,
) {
    let now = time.elapsed_secs_f64();
    if now - *last >= 1.0 {
        *last = now;
        if let Some(l) = &b.listener {
            let mut games = l.games();
            games.sort_by(|a, b| a.1.world.cmp(&b.1.world).then(a.0.cmp(&b.0)));
            let same = games.len() == b.games.len()
                && games
                    .iter()
                    .zip(&b.games)
                    .all(|(x, y)| x.0 == y.0 && x.1 == y.1);
            if !same {
                b.games = games;
            }
        }
    }
    let got = b
        .result
        .as_ref()
        .and_then(|r| r.lock().ok().and_then(|rx| rx.try_recv().ok()));
    if let Some(r) = got {
        b.result = None;
        b.connecting = false;
        match r {
            Ok((client, welcome)) => {
                b.stop();
                *net = NetRole::Remote(Box::new(RemoteSession::new(client, &welcome)));
                commands.insert_resource(PendingRemote(welcome));
                next.set(crate::AppState::Loading);
            }
            Err(e) => b.error = Some(e),
        }
    }
}

/// Mueve las criaturas remotas a su posición interpolada (cada frame).
pub fn interp_remote(
    time: Res<Time<Real>>,
    mut net: ResMut<NetRole>,
    ex: Option<ResMut<WorldExtras>>,
) {
    // Mirar primero sin pedir acceso mutable: `remote_mut` marca `NetRole` como cambiado y eso
    // reconstruiría el menú en cada frame (los botones dejarían de responder).
    if !net.is_remote() {
        return;
    }
    let (Some(r), Some(mut ex)) = (net.remote_mut(), ex) else {
        return;
    };
    let now = time.elapsed_secs_f64();
    let mut list: Vec<Mob> = r
        .mobs
        .values()
        .map(|(m, i)| {
            let mut m = m.clone();
            if let Some(p) = i.sample(now) {
                m.pos = p;
            }
            m
        })
        .collect();
    list.sort_by_key(|m| m.id);
    ex.mobs.list = list;
}

fn mob_from_snap(old: Option<Mob>, s: &MobSnap) -> Option<Mob> {
    let kind = kind_from_u16(s.kind)?;
    let mut m = match old.filter(|m| m.kind == kind) {
        Some(m) => m,
        None => {
            let mut tmp = Mobs::new(0);
            tmp.spawn(kind, dvec(s.pos), false);
            tmp.list.pop()?
        }
    };
    m.id = s.id;
    m.vel = dvec(s.vel);
    m.yaw = s.yaw;
    m.health = s.health;
    m.age = s.age;
    m.hurt_t = s.hurt_t;
    m.dying = s.dying;
    m.on_ground = s.on_ground;
    Some(m)
}

/// El cliente se comunica cargando, jugando y en pausa.
pub fn remote_running(state: Res<State<crate::AppState>>, net: Res<NetRole>) -> bool {
    net.is_remote() && *state.get() != crate::AppState::Menu
}

/// Tick de 20 Hz del cliente: lo que llega del anfitrión y lo que se le envía.
#[allow(clippy::too_many_arguments)]
pub fn remote_step(
    time: Res<Time<Real>>,
    mut net: ResMut<NetRole>,
    mut world: ResMut<World>,
    mut ex: ResMut<WorldExtras>,
    mut st: ResMut<PlayerState>,
    mut gt: ResMut<crate::sky::GameTime>,
    mode: Res<Mode>,
    ss: Res<ScreenState>,
    mut open: ResMut<OpenRequest>,
    mut notices: ResMut<Notices>,
    mut browser: ResMut<LanBrowser>,
    mut next: ResMut<NextState<crate::AppState>>,
    mut msgs: (MessageWriter<RemeshRequest>, MessageWriter<PlaySound>),
    q: Single<(&mut Player, &WorldPos)>,
) {
    let Some(r) = net.remote_mut() else { return };
    let (mut p, wp) = q.into_inner();
    let (remesh, sounds) = (&mut msgs.0, &mut msgs.1);
    let now = time.elapsed_secs_f64();
    let dt = 1.0 / 20.0;
    let mode = mode.0;
    let feet = wp.pos;
    let mut lost = !r.client.alive();
    for m in r.client.poll() {
        match m {
            ToClient::Column(x, z, bytes) => {
                world
                    .incoming
                    .push((survivalforest_core::ChunkPos::new(x, z), bytes));
            }
            ToClient::Blocks(v) => {
                for (bp, id) in v {
                    let (at, Some(b)) = (block_pos(bp), block_from_u16(id)) else {
                        continue;
                    };
                    if !world.pending.edit(at, b)
                        && survivalforest_world::ChunkAccess::block_at(&*world, at)
                            .is_some_and(|old| old != b)
                    {
                        set_block(&mut world, at, b, remesh);
                    }
                }
            }
            ToClient::Players(v) => {
                let seen: std::collections::HashSet<u32> = v.iter().map(|s| s.id).collect();
                r.players.retain(|id, _| seen.contains(id));
                for PlayerSnap {
                    id,
                    name,
                    pos: at,
                    yaw,
                    pitch,
                    held,
                    alive,
                } in v
                {
                    let f = r.players.entry(id).or_insert_with(|| Figure {
                        name: name.clone(),
                        pos: Interp::default(),
                        yaw,
                        pitch,
                        held,
                        alive,
                    });
                    f.name = name;
                    f.pos.push(now, dvec(at));
                    f.yaw = yaw;
                    f.pitch = pitch;
                    f.held = held;
                    f.alive = alive;
                }
            }
            ToClient::Mobs(v) => {
                let mut fresh = HashMap::new();
                for s in &v {
                    let (old, mut interp) = match r.mobs.remove(&s.id) {
                        Some((m, i)) => (Some(m), i),
                        None => (None, Interp::default()),
                    };
                    if let Some(m) = mob_from_snap(old, s) {
                        interp.push(now, dvec(s.pos));
                        fresh.insert(s.id, (m, interp));
                    }
                }
                r.mobs = fresh;
            }
            ToClient::Items(v) => mirror_items(&mut ex.items, &v),
            ToClient::Picked(id, s) => {
                ex.items
                    .0
                    .retain(|it| !(it.id == id && it.ttl == MIRROR_TTL));
                if s.count == 0 {
                    // Orbe: la experiencia viaja en `wear` (ver net_host).
                    st.xp.add(s.wear as f32);
                } else if let Some(stack) = stack_from_net(&s)
                    && let Some(rest) = st.inv.add(stack)
                {
                    r.send(ToHost::DropItems {
                        stacks: vec![stack_to_net(&rest)],
                        pos: pos(feet),
                        xp: 0.0,
                    });
                }
            }
            ToClient::Container(bp, bytes) => {
                let at = block_pos(bp);
                if r.waiting_box == Some(at)
                    && let Ok(e) = postcard::from_bytes::<BlockEntity>(&bytes)
                {
                    let b = match e {
                        BlockEntity::Chest(_) => CHEST,
                        BlockEntity::Furnace(_) => FURNACE,
                    };
                    ex.be.0.insert(at, e);
                    open.0 = Some((b, at));
                    r.open_box = Some(at);
                }
                r.waiting_box = None;
            }
            ToClient::ContainerBusy => {
                let what = r
                    .waiting_box
                    .and_then(|at| survivalforest_world::ChunkAccess::block_at(&*world, at));
                notices.push(if matches!(what, Some(FURNACE) | Some(FURNACE_LIT)) {
                    "El horno está en uso"
                } else {
                    "El baúl está en uso"
                });
                r.waiting_box = None;
            }
            ToClient::Hurt { damage, from } => {
                if damage.is_finite() && !st.dead {
                    let d = st.vitals.damage(damage.clamp(0.0, 100.0), mode);
                    if d > 0.0 {
                        st.hurt_flash = 0.3;
                        let from = dvec(from);
                        let away =
                            DVec3::new(feet.x - from.x, 0.0, feet.z - from.z).normalize_or_zero();
                        p.vel += away * tuning().knockback * 12.0 + DVec3::Y * 4.0;
                        sounds.write(PlaySound {
                            what: Sfx::PlayerHurt,
                            pos: None,
                        });
                    }
                }
            }
            ToClient::Fed(_, ok) => {
                if ok
                    && mode == GameMode::Survival
                    && let Some(s) = st.inv.held_mut()
                {
                    s.count -= 1;
                    if s.count == 0 {
                        *st.inv.held_mut() = None;
                    }
                }
            }
            ToClient::Sky {
                time_ticks,
                sky,
                strike,
            } => {
                gt.time.ticks = time_ticks;
                ex.weather.sky = sky_from_u8(sky);
                ex.weather.remaining = f32::INFINITY;
                if let Some(at) = strike.filter(|a| a.iter().all(|v| v.is_finite())) {
                    ex.last_strike = Some((dvec(at), 0.0));
                }
            }
            ToClient::Sound { what, pos: at } => {
                if let Some(what) = sfx_from_u16(what) {
                    sounds.write(PlaySound {
                        what,
                        pos: at.map(dvec),
                    });
                }
            }
            ToClient::Notice(s) => notices.push(s),
            ToClient::Bye(_) => lost = true,
            ToClient::Welcome(_) | ToClient::Reject(_) | ToClient::Ping => {}
        }
    }
    if lost {
        r.client.close();
        *net = NetRole::Offline;
        browser.error = Some(LOST.to_string());
        browser.back_to_lan = true;
        next.set(crate::AppState::Menu);
        return;
    }

    // Lo tirado aquí (al tirar, cerrar una pantalla o morir) va al anfitrión.
    let (stacks, xp) = take_local_items(&mut ex.items);
    if !stacks.is_empty() || xp > 0.0 {
        r.send(ToHost::DropItems {
            stacks: stacks.iter().map(stack_to_net).collect(),
            pos: pos(feet + DVec3::Y * 0.5),
            xp,
        });
    }
    // Recoger: se piden los objetos cercanos; el anfitrión decide.
    if !st.dead {
        let t = tuning();
        let center = feet + DVec3::Y * 0.9;
        r.asked.retain(|_, at| now - *at < 1.0);
        for it in &ex.items.0 {
            let d = it.pos.distance(center).min(it.pos.distance(feet));
            if d <= t.pickup_radius as f64 && !r.asked.contains_key(&it.id) {
                r.asked.insert(it.id, now);
                r.send(ToHost::Pickup(it.id));
            }
        }
    }
    // Clima: solo la transición suave (el cielo lo decide el anfitrión).
    ex.weather.remaining = f32::INFINITY;
    let _ = ex.weather.tick(dt);
    if let Some((_, age)) = ex.last_strike.as_mut() {
        *age += dt;
    }
    // Baúl u horno prestado: al cerrar la pantalla se devuelve.
    if let Some(at) = r.open_box {
        let still = matches!(ss.screen, GameScreen::Chest(b) | GameScreen::Furnace(b) if b == at);
        if !still {
            if let Some(e) = ex.be.0.remove(&at) {
                let bytes = postcard::to_stdvec(&e).unwrap_or_default();
                r.send(ToHost::CloseContainer(bpos(at), bytes));
            }
            r.open_box = None;
        }
    }
    // Columnas que pide la transmisión.
    for c in world.want.drain(..).collect::<Vec<_>>() {
        r.send(ToHost::WantColumn(c.x, c.z));
    }
    r.send(ToHost::Move {
        pos: pos(feet),
        yaw: p.yaw,
        pitch: p.pitch,
        held: st.inv.held().map(|s| s.item.0),
        flying: p.flying,
        alive: !st.dead,
    });
    r.t_state += dt;
    if r.t_state >= 5.0 {
        r.t_state = 0.0;
        r.send(ToHost::PlayerState(player_blob(&p, wp, &st)));
    }
}

#[cfg(test)]
mod tests {

    /// Regresión 0.4.0: sin partida ajena, `interp_remote` marcaba `NetRole` como cambiado en
    /// cada frame; el menú se reconstruía sin parar y sus botones no respondían al clic.
    #[test]
    fn interp_remote_leaves_offline_role_untouched() {
        use bevy::prelude::*;
        #[derive(Resource, Default)]
        struct Changed(u32);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(NetRole::Offline)
            .init_resource::<Changed>()
            .add_systems(
                Update,
                (
                    interp_remote,
                    |net: Res<NetRole>, mut c: ResMut<Changed>| {
                        if net.is_changed() {
                            c.0 += 1;
                        }
                    },
                )
                    .chain(),
            );
        for _ in 0..5 {
            app.update();
        }
        // Solo cuenta el primer frame (el recurso recién insertado).
        assert_eq!(app.world().resource::<Changed>().0, 1);
    }
    use super::*;
    use survivalforest_core::item::item_by_key;
    use survivalforest_net::proto::ItemSnap;
    use survivalforest_sim::drops::GroundItems;
    use survivalforest_sim::inventory::ItemStack;

    #[test]
    fn addresses_parsed() {
        assert_eq!(
            parse_addr("192.168.1.5"),
            Some("192.168.1.5:47800".parse().unwrap())
        );
        assert_eq!(
            parse_addr(" 10.0.0.2:47805 "),
            Some("10.0.0.2:47805".parse().unwrap())
        );
        assert_eq!(
            parse_addr("localhost"),
            Some("127.0.0.1:47800".parse().unwrap())
        );
        assert_eq!(parse_addr("no es una ip"), None);
        assert_eq!(parse_addr(""), None);
    }

    #[test]
    fn local_items_go_to_host_and_mirror_stays() {
        let coal = ItemStack::new(item_by_key("coal").unwrap(), 4);
        let mut g = GroundItems::default();
        mirror_items(
            &mut g,
            &[ItemSnap {
                id: 77,
                stack: stack_to_net(&coal),
                pos: [1.0, 61.0, 1.0],
            }],
        );
        g.throw(DVec3::new(0.0, 62.0, 0.0), DVec3::X, coal.clone());
        g.spawn_orb(DVec3::new(0.0, 62.0, 0.0), 5.0, 300.0);
        let (stacks, xp) = take_local_items(&mut g);
        assert_eq!(stacks, vec![coal.clone()]);
        assert_eq!(xp, 5.0);
        assert_eq!(g.0.len(), 1, "solo queda la copia del anfitrión");
        assert_eq!(g.0[0].id, 77);
        mirror_items(&mut g, &[]);
        assert!(g.0.is_empty(), "una instantánea vacía borra la copia");
    }

    #[test]
    fn mirrored_orb_drawn_as_orb() {
        let mut g = GroundItems::default();
        let orb = ItemSnap {
            id: 5,
            stack: NetStack {
                item: 0,
                count: 0,
                wear: 0,
            },
            pos: [0.0, 61.0, 0.0],
        };
        mirror_items(&mut g, &[orb]);
        assert!(g.0[0].stack.is_none() && g.0[0].xp > 0.0);
    }
}

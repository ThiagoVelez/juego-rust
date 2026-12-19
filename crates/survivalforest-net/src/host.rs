//! Anfitrión: acepta conexiones TCP, comprueba el saludo, anuncia la partida por UDP
//! y pasa los mensajes al juego por un canal.

use crate::discovery::Announce;
use crate::frame::{read_frame, write_frame};
use crate::proto::{Hello, RejectReason, ToClient, ToHost, Welcome};
use crate::{DISCOVERY_PORT, GAME_PORT, MAX_PLAYERS, PROTOCOL};
use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub type ConnId = u32;

/// Datos de la partida que se abre.
#[derive(Clone, Debug)]
pub struct HostInfo {
    pub world: String,
    pub host_name: String,
    pub mode: u8,
    pub game_version: String,
    /// Mods del anfitrión («id@versión», ordenados).
    pub mods: Vec<String>,
    /// Dirección donde escuchar (0.0.0.0 en la LAN, 127.0.0.1 en pruebas).
    pub bind: Ipv4Addr,
    /// Puertos a probar en orden (0: el que dé el sistema).
    pub ports: Vec<u16>,
    /// Sin recibir nada durante este tiempo, la conexión se da por perdida.
    pub timeout: Duration,
    /// Anunciar la partida por UDP broadcast.
    pub announce: bool,
}

impl HostInfo {
    pub fn lan(world: &str, host_name: &str, mode: u8, game_version: &str) -> HostInfo {
        HostInfo {
            world: world.into(),
            host_name: host_name.into(),
            mode,
            game_version: game_version.into(),
            mods: vec![],
            bind: Ipv4Addr::UNSPECIFIED,
            ports: (GAME_PORT..GAME_PORT + 10).collect(),
            timeout: Duration::from_secs(10),
            announce: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum HostEvent {
    /// Saludo válido: el juego responde con `accept` o `reject`.
    Joining {
        conn: ConnId,
        name: String,
    },
    Msg {
        conn: ConnId,
        msg: ToHost,
    },
    Left {
        conn: ConnId,
    },
}

struct Conn {
    name: String,
    tx: Sender<ToClient>,
    stream: TcpStream,
    active: bool,
}

struct Shared {
    conns: HashMap<ConnId, Conn>,
    next: ConnId,
}

pub struct Host {
    port: u16,
    shared: Arc<Mutex<Shared>>,
    /// En un Mutex para que `Host` sea `Sync` (el juego lo guarda en un recurso).
    events: Mutex<Receiver<HostEvent>>,
    closed: Arc<AtomicBool>,
}

/// Cada cuánto se envía un latido (un tercio del tiempo de espera, como mucho 1 s).
pub(crate) fn ping_every(timeout: Duration) -> Duration {
    (timeout / 3).min(Duration::from_secs(1))
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Comprueba un saludo contra la partida.
pub fn check_hello(
    info: &HostInfo,
    h: &Hello,
    taken: &[String],
    players: usize,
) -> Result<(), RejectReason> {
    if h.protocol != PROTOCOL || h.game_version != info.game_version {
        return Err(RejectReason::Version(info.game_version.clone()));
    }
    if h.mods != info.mods {
        return Err(RejectReason::Mods(info.mods.clone()));
    }
    if players >= MAX_PLAYERS {
        return Err(RejectReason::Full);
    }
    let name = h.name.trim();
    if name.is_empty() || name.chars().count() > crate::MAX_NAME {
        return Err(RejectReason::Bad);
    }
    if same_name(name, &info.host_name) || taken.iter().any(|t| same_name(t, name)) {
        return Err(RejectReason::NameTaken(name.to_string()));
    }
    Ok(())
}

fn writer(mut stream: TcpStream, rx: Receiver<ToClient>, ping: Duration) {
    loop {
        let msg = match rx.recv_timeout(ping) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => ToClient::Ping,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let last = matches!(msg, ToClient::Bye(_) | ToClient::Reject(_));
        if write_frame(&mut stream, &msg).is_err() || last {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
}

fn handle(
    stream: TcpStream,
    info: Arc<HostInfo>,
    shared: Arc<Mutex<Shared>>,
    events: Sender<HostEvent>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(info.timeout.min(Duration::from_secs(5))));
    let mut rd = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let hello = match read_frame::<_, ToHost>(&mut rd) {
        Ok(ToHost::Hello(h)) => h,
        _ => {
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
    };
    let (tx, rx) = channel();
    let conn = {
        let mut sh = shared.lock().unwrap_or_else(|e| e.into_inner());
        let taken: Vec<String> = sh.conns.values().map(|c| c.name.clone()).collect();
        if let Err(r) = check_hello(&info, &hello, &taken, 1 + sh.conns.len()) {
            drop(sh);
            let mut s = stream;
            let _ = write_frame(&mut s, &ToClient::Reject(r));
            let _ = s.shutdown(Shutdown::Both);
            return;
        }
        let id = sh.next;
        sh.next += 1;
        let ws = match stream.try_clone() {
            Ok(s) => s,
            Err(_) => return,
        };
        sh.conns.insert(
            id,
            Conn {
                name: hello.name.trim().to_string(),
                tx,
                stream: ws,
                active: false,
            },
        );
        id
    };
    let ws = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    let ping = ping_every(info.timeout);
    thread::spawn(move || writer(ws, rx, ping));
    let _ = events.send(HostEvent::Joining {
        conn,
        name: hello.name.trim().to_string(),
    });
    let _ = rd.set_read_timeout(Some(info.timeout));
    loop {
        match read_frame::<_, ToHost>(&mut rd) {
            Ok(ToHost::Bye) | Err(_) => break,
            Ok(ToHost::Ping) => {}
            Ok(msg) => {
                if events.send(HostEvent::Msg { conn, msg }).is_err() {
                    break;
                }
            }
        }
    }
    let removed = shared
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .conns
        .remove(&conn);
    if let Some(c) = removed {
        let _ = c.stream.shutdown(Shutdown::Both);
    }
    let _ = events.send(HostEvent::Left { conn });
}

impl Host {
    /// Abre la partida: escucha en el primer puerto libre y, si se pide, se anuncia.
    pub fn open(info: HostInfo) -> io::Result<Host> {
        let listener = info
            .ports
            .iter()
            .find_map(|p| TcpListener::bind(SocketAddr::from((info.bind, *p))).ok())
            .ok_or_else(|| io::Error::new(io::ErrorKind::AddrInUse, "no hay puerto libre"))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Mutex::new(Shared {
            conns: HashMap::new(),
            next: 1,
        }));
        let closed = Arc::new(AtomicBool::new(false));
        let (etx, erx) = channel();
        let info = Arc::new(info);
        {
            let (shared, closed, info) = (shared.clone(), closed.clone(), info.clone());
            thread::spawn(move || {
                while !closed.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((s, _)) => {
                            let _ = s.set_nonblocking(false);
                            let (sh, ev, inf) = (shared.clone(), etx.clone(), info.clone());
                            thread::spawn(move || handle(s, inf, sh, ev));
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(15));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(50)),
                    }
                }
            });
        }
        if info.announce {
            let (shared, closed, info) = (shared.clone(), closed.clone(), info.clone());
            thread::spawn(move || {
                let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
                    return;
                };
                let _ = sock.set_broadcast(true);
                while !closed.load(Ordering::Relaxed) {
                    let players = 1 + shared.lock().unwrap_or_else(|e| e.into_inner()).conns.len();
                    let a = Announce {
                        protocol: PROTOCOL,
                        game_version: info.game_version.clone(),
                        world: info.world.clone(),
                        host: info.host_name.clone(),
                        players: players as u8,
                        max: MAX_PLAYERS as u8,
                        mode: info.mode,
                        port,
                    };
                    let b = a.to_bytes();
                    let _ = sock.send_to(&b, (Ipv4Addr::BROADCAST, DISCOVERY_PORT));
                    let _ = sock.send_to(&b, (Ipv4Addr::LOCALHOST, DISCOVERY_PORT));
                    thread::sleep(Duration::from_secs(1));
                }
            });
        }
        Ok(Host {
            port,
            shared,
            events: Mutex::new(erx),
            closed,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Lo que llegó desde el último `poll`.
    pub fn poll(&self) -> Vec<HostEvent> {
        let rx = self.events.lock().unwrap_or_else(|e| e.into_inner());
        rx.try_iter().collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn accept(&self, conn: ConnId, w: Welcome) {
        let mut sh = self.lock();
        if let Some(c) = sh.conns.get_mut(&conn) {
            c.active = true;
            let _ = c.tx.send(ToClient::Welcome(w));
        }
    }

    pub fn reject(&self, conn: ConnId, r: RejectReason) {
        if let Some(c) = self.lock().conns.remove(&conn) {
            let _ = c.tx.send(ToClient::Reject(r));
        }
    }

    pub fn send(&self, conn: ConnId, msg: ToClient) {
        if let Some(c) = self.lock().conns.get(&conn).filter(|c| c.active) {
            let _ = c.tx.send(msg);
        }
    }

    /// A todos los jugadores ya aceptados.
    pub fn broadcast(&self, msg: ToClient) {
        for c in self.lock().conns.values().filter(|c| c.active) {
            let _ = c.tx.send(msg.clone());
        }
    }

    pub fn kick(&self, conn: ConnId, reason: &str) {
        if let Some(c) = self.lock().conns.get(&conn) {
            let _ = c.tx.send(ToClient::Bye(reason.to_string()));
        }
    }

    /// Jugadores contando al anfitrión.
    pub fn players(&self) -> usize {
        1 + self.lock().conns.len()
    }

    pub fn names(&self) -> Vec<(ConnId, String)> {
        self.lock()
            .conns
            .iter()
            .filter(|(_, c)| c.active)
            .map(|(k, c)| (*k, c.name.clone()))
            .collect()
    }

    /// Cierra la partida: avisa a todos y deja de escuchar.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::Relaxed) {
            return;
        }
        for c in self.lock().conns.values() {
            let _ =
                c.tx.send(ToClient::Bye("El anfitrión cerró la partida".into()));
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.close();
    }
}

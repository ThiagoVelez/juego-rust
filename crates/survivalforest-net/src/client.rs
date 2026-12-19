//! Cliente: se conecta al anfitrión, saluda y pasa los mensajes al juego por un canal.
//! También escucha los anuncios de la LAN.

use crate::DISCOVERY_PORT;
use crate::discovery::{Announce, GameList};
use crate::frame::{read_frame, write_frame};
use crate::host::ping_every;
use crate::proto::{Hello, RejectReason, ToClient, ToHost, Welcome};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub struct Client {
    rx: Mutex<Receiver<ToClient>>,
    tx: Sender<ToHost>,
    alive: Arc<AtomicBool>,
    stream: TcpStream,
    peer: SocketAddr,
}

impl Client {
    /// Conecta y saluda. El error es el mensaje para quien juega.
    pub fn connect(
        addr: SocketAddr,
        hello: Hello,
        timeout: Duration,
    ) -> Result<(Client, Welcome), String> {
        let fail = || RejectReason::Bad.message();
        let mut stream =
            TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|_| fail())?;
        let _ = stream.set_nodelay(true);
        write_frame(&mut stream, &ToHost::Hello(hello)).map_err(|_| fail())?;
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|_| fail())?;
        let welcome = match read_frame::<_, ToClient>(&mut stream) {
            Ok(ToClient::Welcome(w)) => w,
            Ok(ToClient::Reject(r)) => return Err(r.message()),
            _ => return Err(fail()),
        };
        let _ = stream.set_read_timeout(Some(timeout));
        let alive = Arc::new(AtomicBool::new(true));
        let (in_tx, in_rx) = channel();
        let (out_tx, out_rx) = channel::<ToHost>();
        let mut rd = stream.try_clone().map_err(|_| fail())?;
        {
            let alive = alive.clone();
            thread::spawn(move || {
                loop {
                    match read_frame::<_, ToClient>(&mut rd) {
                        Ok(ToClient::Ping) => {}
                        Ok(m) => {
                            let bye = matches!(m, ToClient::Bye(_));
                            if in_tx.send(m).is_err() || bye {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                alive.store(false, Ordering::Relaxed);
            });
        }
        let mut wr = stream.try_clone().map_err(|_| fail())?;
        {
            let alive = alive.clone();
            let ping = ping_every(timeout);
            thread::spawn(move || {
                loop {
                    let msg = match out_rx.recv_timeout(ping) {
                        Ok(m) => m,
                        Err(RecvTimeoutError::Timeout) => ToHost::Ping,
                        Err(RecvTimeoutError::Disconnected) => break,
                    };
                    let bye = msg == ToHost::Bye;
                    if write_frame(&mut wr, &msg).is_err() || bye {
                        break;
                    }
                }
                alive.store(false, Ordering::Relaxed);
                let _ = wr.shutdown(Shutdown::Both);
            });
        }
        Ok((
            Client {
                rx: Mutex::new(in_rx),
                tx: out_tx,
                alive,
                stream,
                peer: addr,
            },
            welcome,
        ))
    }

    pub fn poll(&self) -> Vec<ToClient> {
        let rx = self.rx.lock().unwrap_or_else(|e| e.into_inner());
        rx.try_iter().collect()
    }

    pub fn send(&self, msg: ToHost) {
        let _ = self.tx.send(msg);
    }

    /// Falso si se perdió la conexión o el anfitrión la cerró.
    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub fn peer(&self) -> SocketAddr {
        self.peer
    }

    pub fn close(&self) {
        let _ = self.tx.send(ToHost::Bye);
        // Da tiempo al hilo escritor a enviar el adiós antes de cortar.
        thread::sleep(Duration::from_millis(30));
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Escucha los anuncios de partidas en la LAN.
pub struct Listener {
    list: Arc<Mutex<GameList>>,
    start: Instant,
    stop: Arc<AtomicBool>,
}

impl Listener {
    /// Si el puerto está ocupado, la lista queda vacía (se puede conectar por IP).
    pub fn start() -> Listener {
        let list = Arc::new(Mutex::new(GameList::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let start = Instant::now();
        if let Ok(sock) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT)) {
            let _ = sock.set_read_timeout(Some(Duration::from_millis(400)));
            let (list, stop) = (list.clone(), stop.clone());
            thread::spawn(move || {
                let mut buf = [0u8; 1024];
                while !stop.load(Ordering::Relaxed) {
                    if let Ok((n, from)) = sock.recv_from(&mut buf)
                        && let Some(a) = Announce::from_bytes(&buf[..n])
                    {
                        let addr = SocketAddr::new(from.ip(), a.port);
                        let now = start.elapsed().as_secs_f64();
                        list.lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .seen(addr, a, now);
                    }
                }
            });
        }
        Listener { list, start, stop }
    }

    pub fn games(&self) -> Vec<(SocketAddr, Announce)> {
        let now = self.start.elapsed().as_secs_f64();
        self.list
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .fresh(now)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

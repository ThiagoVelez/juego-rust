//! Una partida LAN completa sobre 127.0.0.1: un anfitrión de prueba con las reglas de
//! `survivalforest_sim::lan` y varios clientes reales.

use glam::DVec3;
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use survivalforest_core::item::ItemId;
use survivalforest_net::client::Client;
use survivalforest_net::host::{Host, HostEvent, HostInfo};
use survivalforest_net::proto::{Hello, NetStack, RejectReason, ToClient, ToHost, Welcome};
use survivalforest_net::{MAX_PLAYERS, PROTOCOL};
use survivalforest_sim::drops::{GroundItem, GroundItems, new_item_id};
use survivalforest_sim::inventory::ItemStack;
use survivalforest_sim::lan::pickup;

const ITEM_AT: DVec3 = DVec3::new(0.5, 70.0, 0.5);

/// Anfitrión de prueba: acepta a todos, reparte las roturas de bloques, entrega cada
/// objeto una sola vez y avisa cuando alguien se va.
struct TestHost {
    port: u16,
    stop: Arc<AtomicBool>,
    item: u64,
    thread: Option<thread::JoinHandle<()>>,
}

impl TestHost {
    fn start() -> TestHost {
        let h = Host::open(HostInfo {
            bind: Ipv4Addr::LOCALHOST,
            ports: vec![0],
            timeout: Duration::from_secs(5),
            announce: false,
            ..HostInfo::lan("Prueba", "Anfitrion", 0, "0.4.0")
        })
        .unwrap();
        let port = h.port();
        let item = new_item_id();
        let mut items = GroundItems(vec![GroundItem {
            id: item,
            pos: ITEM_AT,
            vel: DVec3::ZERO,
            stack: Some(ItemStack::new(ItemId(3), 2)),
            xp: 0.0,
            age: 0.0,
            ttl: 300.0,
        }]);
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        let thread = thread::spawn(move || {
            let mut names: HashMap<u32, String> = HashMap::new();
            let mut pos: HashMap<u32, DVec3> = HashMap::new();
            while !s.load(Ordering::Relaxed) {
                for e in h.poll() {
                    match e {
                        HostEvent::Joining { conn, name } => {
                            names.insert(conn, name);
                            pos.insert(conn, ITEM_AT);
                            h.accept(
                                conn,
                                Welcome {
                                    player_id: conn,
                                    world: "Prueba".into(),
                                    seed: 7,
                                    mode: 0,
                                    time_ticks: 0,
                                    sky: 0,
                                    spawn: [0, 70, 0],
                                    save: None,
                                },
                            );
                        }
                        HostEvent::Msg { conn, msg } => match msg {
                            ToHost::Move { pos: p, .. } => {
                                pos.insert(conn, DVec3::from_array(p));
                            }
                            ToHost::Break(b) => h.broadcast(ToClient::Blocks(vec![(b, 0)])),
                            ToHost::Pickup(id) => {
                                let at = pos.get(&conn).copied().unwrap_or(ITEM_AT);
                                if let Some(st) = pickup(&mut items, id, at) {
                                    h.send(
                                        conn,
                                        ToClient::Picked(
                                            id,
                                            NetStack {
                                                item: st.item.0,
                                                count: st.count,
                                                wear: st.wear,
                                            },
                                        ),
                                    );
                                }
                            }
                            _ => {}
                        },
                        HostEvent::Left { conn } => {
                            if let Some(n) = names.remove(&conn) {
                                h.broadcast(ToClient::Notice(format!("{n} salió de la partida")));
                            }
                        }
                    }
                }
                thread::sleep(Duration::from_millis(2));
            }
            h.close();
        });
        TestHost {
            port,
            stop,
            item,
            thread: Some(thread),
        }
    }

    fn addr(&self) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, self.port))
    }

    fn join(&self, name: &str) -> Result<(Client, Welcome), String> {
        Client::connect(
            self.addr(),
            Hello {
                protocol: PROTOCOL,
                game_version: "0.4.0".into(),
                name: name.into(),
                mods: vec![],
            },
            Duration::from_secs(5),
        )
    }
}

impl Drop for TestHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Mensajes que recibe un cliente durante como mucho `secs`, hasta que `f` diga basta.
fn wait(c: &Client, secs: f32, mut f: impl FnMut(&ToClient) -> bool) -> Vec<ToClient> {
    let t = Instant::now();
    let mut all = Vec::new();
    while t.elapsed().as_secs_f32() < secs {
        for m in c.poll() {
            let stop = f(&m);
            all.push(m);
            if stop {
                return all;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    all
}

#[test]
fn partida_lan_completa() {
    let host = TestHost::start();

    // Los dos entran.
    let (ana, wa) = host.join("Ana").unwrap();
    let (beto, wb) = host.join("Beto").unwrap();
    assert_ne!(wa.player_id, wb.player_id);
    assert_eq!(wa.world, "Prueba");

    // Ana rompe un bloque y Beto recibe el cambio.
    ana.send(ToHost::Break([3, 69, 4]));
    let got = wait(&beto, 3.0, |m| matches!(m, ToClient::Blocks(_)));
    assert!(
        got.contains(&ToClient::Blocks(vec![([3, 69, 4], 0)])),
        "Beto no recibió la rotura: {got:?}"
    );

    // Los dos piden el mismo objeto a la vez: solo uno lo recibe.
    ana.send(ToHost::Pickup(host.item));
    beto.send(ToHost::Pickup(host.item));
    let picked = |c: &Client| {
        wait(c, 1.0, |m| matches!(m, ToClient::Picked(..)))
            .iter()
            .filter(|m| matches!(m, ToClient::Picked(id, s) if *id == host.item && s.count == 2))
            .count()
    };
    assert_eq!(
        picked(&ana) + picked(&beto),
        1,
        "el objeto se entregó dos veces o ninguna"
    );

    // Se llena la partida: el undécimo es rechazado.
    let mut otros = Vec::new();
    for i in 0..MAX_PLAYERS - 3 {
        otros.push(host.join(&format!("J{i}")).unwrap());
    }
    assert_eq!(
        host.join("Once").err(),
        Some(RejectReason::Full.message().to_string())
    );

    // Beto se va y Ana recibe el aviso.
    beto.close();
    let got = wait(&ana, 3.0, |m| matches!(m, ToClient::Notice(_)));
    assert!(
        got.contains(&ToClient::Notice("Beto salió de la partida".into())),
        "Ana no recibió el aviso: {got:?}"
    );
}

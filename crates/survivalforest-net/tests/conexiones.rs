//! Conexiones reales sobre 127.0.0.1.

use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::thread;
use std::time::{Duration, Instant};
use survivalforest_net::client::Client;
use survivalforest_net::frame::write_frame;
use survivalforest_net::host::{Host, HostEvent, HostInfo};
use survivalforest_net::proto::{Hello, RejectReason, ToClient, ToHost, Welcome};
use survivalforest_net::{MAX_PLAYERS, PROTOCOL};

fn info(timeout_ms: u64) -> HostInfo {
    HostInfo {
        bind: Ipv4Addr::LOCALHOST,
        ports: vec![0],
        timeout: Duration::from_millis(timeout_ms),
        announce: false,
        ..HostInfo::lan("Mundo", "Anfitrion", 0, "0.4.0")
    }
}

fn hello(name: &str) -> Hello {
    Hello {
        protocol: PROTOCOL,
        game_version: "0.4.0".into(),
        name: name.into(),
        mods: vec![],
    }
}

fn welcome(id: u32) -> Welcome {
    Welcome {
        player_id: id,
        world: "Mundo".into(),
        seed: 42,
        mode: 0,
        time_ticks: 1000,
        sky: 0,
        spawn: [0, 70, 0],
        save: None,
    }
}

fn addr(h: &Host) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, h.port()))
}

/// Espera eventos del anfitrión hasta que `f` diga que basta (máximo 3 s).
fn wait_events(h: &Host, mut f: impl FnMut(&HostEvent) -> bool) -> Vec<HostEvent> {
    let t = Instant::now();
    let mut all = Vec::new();
    while t.elapsed() < Duration::from_secs(3) {
        for e in h.poll() {
            let stop = f(&e);
            all.push(e);
            if stop {
                return all;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    all
}

/// Un anfitrión que acepta a todos en otro hilo mientras se conecta.
fn join(h: &Host, name: &str) -> Result<(Client, Welcome), String> {
    join_t(h, name, Duration::from_secs(5))
}

fn join_t(h: &Host, name: &str, timeout: Duration) -> Result<(Client, Welcome), String> {
    let a = addr(h);
    let n = name.to_string();
    let t = thread::spawn(move || Client::connect(a, hello(&n), timeout));
    let start = Instant::now();
    while !t.is_finished() && start.elapsed() < Duration::from_secs(3) {
        for e in h.poll() {
            if let HostEvent::Joining { conn, .. } = e {
                h.accept(conn, welcome(conn));
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    t.join().unwrap()
}

#[test]
fn client_joins_and_gets_welcome() {
    let h = Host::open(info(5000)).unwrap();
    let (c, w) = join(&h, "Ana").unwrap();
    assert_eq!(w.seed, 42);
    assert!(c.alive());
    assert_eq!(h.players(), 2);
    assert_eq!(h.names().len(), 1);
}

#[test]
fn eleventh_player_rejected_full() {
    let h = Host::open(info(5000)).unwrap();
    let mut keep = Vec::new();
    for i in 0..MAX_PLAYERS - 1 {
        keep.push(join(&h, &format!("J{i}")).unwrap());
    }
    assert_eq!(h.players(), MAX_PLAYERS);
    let e = join(&h, "Otro").err().unwrap();
    assert_eq!(e, RejectReason::Full.message());
}

#[test]
fn duplicate_name_rejected() {
    let h = Host::open(info(5000)).unwrap();
    let _a = join(&h, "Ana").unwrap();
    assert_eq!(
        join(&h, "ana").err().unwrap(),
        "Ya hay un jugador llamado ana"
    );
    assert_eq!(
        join(&h, "Anfitrion").err().unwrap(),
        "Ya hay un jugador llamado Anfitrion"
    );
}

#[test]
fn version_mismatch_rejected() {
    let h = Host::open(info(5000)).unwrap();
    let mut bad = hello("Ana");
    bad.game_version = "0.3.0".into();
    let e = Client::connect(addr(&h), bad, Duration::from_secs(5))
        .err()
        .unwrap();
    assert_eq!(e, "Versión distinta: el anfitrión tiene la 0.4.0");
}

#[test]
fn messages_flow_both_ways() {
    let h = Host::open(info(5000)).unwrap();
    let (c, w) = join(&h, "Ana").unwrap();
    c.send(ToHost::Break([1, 2, 3]));
    let ev = wait_events(&h, |e| matches!(e, HostEvent::Msg { .. }));
    assert!(ev.contains(&HostEvent::Msg {
        conn: w.player_id,
        msg: ToHost::Break([1, 2, 3])
    }));
    h.broadcast(ToClient::Notice("Hola".into()));
    let t = Instant::now();
    let mut got = Vec::new();
    while got.is_empty() && t.elapsed() < Duration::from_secs(3) {
        got = c.poll();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(got, vec![ToClient::Notice("Hola".into())]);
}

#[test]
fn client_close_emits_left() {
    let h = Host::open(info(5000)).unwrap();
    let (c, w) = join(&h, "Ana").unwrap();
    c.close();
    let ev = wait_events(&h, |e| matches!(e, HostEvent::Left { .. }));
    assert!(ev.contains(&HostEvent::Left { conn: w.player_id }));
    assert_eq!(h.players(), 1);
}

#[test]
fn host_close_tells_clients() {
    let h = Host::open(info(5000)).unwrap();
    let (c, _) = join(&h, "Ana").unwrap();
    h.close();
    let t = Instant::now();
    let mut got = Vec::new();
    while c.alive() && t.elapsed() < Duration::from_secs(3) {
        got.extend(c.poll());
        thread::sleep(Duration::from_millis(5));
    }
    got.extend(c.poll());
    assert!(!c.alive());
    assert!(got.contains(&ToClient::Bye("El anfitrión cerró la partida".into())));
}

#[test]
fn garbage_connection_does_not_stop_host() {
    let h = Host::open(info(5000)).unwrap();
    let mut s = TcpStream::connect(addr(&h)).unwrap();
    s.write_all(&[0xff, 0xff, 0xff, 0x7f, 1, 2, 3]).unwrap();
    let mut s2 = TcpStream::connect(addr(&h)).unwrap();
    s2.write_all(&[3, 0, 0, 0, 250, 251, 252]).unwrap();
    thread::sleep(Duration::from_millis(100));
    let (c, _) = join(&h, "Ana").unwrap();
    assert!(c.alive());
    assert_eq!(h.players(), 2);
}

#[test]
fn heartbeat_timeout_drops_silent_peer() {
    let h = Host::open(info(300)).unwrap();
    // Saluda y luego calla (sin latidos).
    let mut s = TcpStream::connect(addr(&h)).unwrap();
    write_frame(&mut s, &ToHost::Hello(hello("Mudo"))).unwrap();
    let ev = wait_events(&h, |e| matches!(e, HostEvent::Joining { .. }));
    let conn = ev
        .iter()
        .find_map(|e| match e {
            HostEvent::Joining { conn, .. } => Some(*conn),
            _ => None,
        })
        .unwrap();
    h.accept(conn, welcome(conn));
    let ev = wait_events(&h, |e| matches!(e, HostEvent::Left { .. }));
    assert!(ev.contains(&HostEvent::Left { conn }));
    // Un cliente de verdad con el mismo tiempo de espera sigue vivo gracias a los latidos.
    let (c, _) = join_t(&h, "Ana", Duration::from_millis(300)).unwrap();
    thread::sleep(Duration::from_millis(900));
    assert!(c.alive());
    assert_eq!(h.players(), 2);
}

#[test]
fn host_and_client_are_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<survivalforest_net::host::Host>();
    check::<survivalforest_net::client::Client>();
    check::<survivalforest_net::client::Listener>();
}

#[test]
fn overlong_name_rejected() {
    use survivalforest_net::host::check_hello;
    let i = info(5000);
    let long = "A".repeat(survivalforest_net::MAX_NAME + 1);
    assert_eq!(
        check_hello(&i, &hello(&long), &[], 1),
        Err(RejectReason::Bad)
    );
    let ok = "Á".repeat(survivalforest_net::MAX_NAME);
    assert_eq!(check_hello(&i, &hello(&ok), &[], 1), Ok(()));
}

#[test]
fn different_mods_rejected_with_host_list() {
    use survivalforest_net::host::check_hello;
    let i = HostInfo {
        mods: vec!["ejemplo@1.0".into()],
        ..info(5000)
    };
    let plain = hello("Ana");
    assert_eq!(
        check_hello(&i, &plain, &[], 1),
        Err(RejectReason::Mods(vec!["ejemplo@1.0".into()]))
    );
    let same = Hello {
        mods: vec!["ejemplo@1.0".into()],
        ..hello("Ana")
    };
    assert_eq!(check_hello(&i, &same, &[], 1), Ok(()));
    let msg = RejectReason::Mods(vec!["ejemplo@1.0".into()]).message();
    assert!(msg.contains("ejemplo@1.0"), "{msg}");
    assert!(RejectReason::Mods(vec![]).message().contains("sin mods"));
}

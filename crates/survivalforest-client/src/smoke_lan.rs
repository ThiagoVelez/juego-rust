//! `--smoke-lan <segundos>`: la prueba de humo abre el mundo a la LAN y un cliente falso,
//! en otro hilo del mismo proceso, entra, camina delante de la cámara y rompe un bloque.

use crate::net_host::{GAME_VERSION, NetRole};
use crate::session::AppState;
use bevy::prelude::*;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use survivalforest_net::PROTOCOL;
use survivalforest_net::client::Client;
use survivalforest_net::proto::{Hello, ToClient, ToHost};

pub const FAKE_NAME: &str = "Visitante";

pub fn enabled() -> bool {
    std::env::args().any(|a| a == "--smoke-lan")
}

/// Lo que hizo el cliente falso (para el resultado de la prueba).
#[derive(Resource, Default, Clone)]
pub struct FakeClient {
    pub joined: Arc<AtomicBool>,
    pub broke: Arc<AtomicBool>,
    started: bool,
}

/// Punto a `dist` bloques delante de alguien que mira con `yaw` (la cámara mira a -z).
pub fn ahead(pos: [f64; 3], yaw: f32, dist: f64) -> [f64; 3] {
    let (s, c) = (yaw as f64).sin_cos();
    [pos[0] - s * dist, pos[1], pos[2] - c * dist]
}

fn run(port: u16, fake: FakeClient) {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let hello = Hello {
        protocol: PROTOCOL,
        game_version: GAME_VERSION.into(),
        name: FAKE_NAME.into(),
        mods: survivalforest_core::modding::fingerprint(),
    };
    let Ok((client, w)) = Client::connect(addr, hello, Duration::from_secs(10)) else {
        warn!("Prueba LAN: el cliente falso no pudo entrar");
        return;
    };
    fake.joined.store(true, Ordering::Relaxed);
    let t0 = Instant::now();
    // Dónde está y hacia dónde mira el anfitrión (lo dicen sus `Players`).
    let mut host: Option<([f64; 3], f32)> = None;
    let mut broke_at: Option<[i32; 3]> = None;
    while client.alive() {
        for m in client.poll() {
            match m {
                ToClient::Players(ps) => {
                    if let Some(p) = ps.iter().find(|p| p.id != w.player_id) {
                        host.get_or_insert((p.pos, p.yaw));
                    }
                }
                ToClient::Blocks(bs)
                    if broke_at.is_some_and(|b| bs.iter().any(|(p, _)| *p == b)) =>
                {
                    fake.broke.store(true, Ordering::Relaxed);
                }
                _ => {}
            }
        }
        if let Some((hp, yaw)) = host {
            // Camina de lado a lado a 4 bloques delante del anfitrión, mirándolo.
            let t = t0.elapsed().as_secs_f64();
            let mid = ahead(hp, yaw, 4.0);
            let side = (t * 1.2).sin() * 1.5;
            let (s, c) = (yaw as f64).sin_cos();
            let pos = [mid[0] - c * side, mid[1], mid[2] + s * side];
            client.send(ToHost::Move {
                pos,
                yaw: yaw + std::f32::consts::PI,
                pitch: 0.0,
                held: Some(1),
                flying: false,
                alive: true,
            });
            if broke_at.is_none() && t > 2.0 {
                // El bloque bajo sus pies, un paso hacia el anfitrión.
                let b = ahead(pos, yaw + std::f32::consts::PI, 1.0);
                let b = [
                    b[0].floor() as i32,
                    b[1].floor() as i32 - 1,
                    b[2].floor() as i32,
                ];
                client.send(ToHost::Break(b));
                broke_at = Some(b);
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// En cuanto el mundo está abierto a la LAN, arranca el cliente falso.
pub fn start_fake_client(
    state: Res<State<AppState>>,
    net: Res<NetRole>,
    mut fake: ResMut<FakeClient>,
) {
    if fake.started || *state.get() != AppState::InGame {
        return;
    }
    if let Some(h) = net.host() {
        fake.started = true;
        let port = h.host.port();
        let f = fake.clone();
        thread::spawn(move || run(port, f));
    }
}

/// La prueba pasa si el cliente falso entró y el anfitrión lo tiene en la partida.
pub fn ok(net: &NetRole, fake: &FakeClient) -> bool {
    fake.joined.load(Ordering::Relaxed) && net.host().is_some_and(|h| h.remotes.len() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ahead_follows_camera_forward() {
        // Con yaw 0 la cámara mira a -z.
        let p = ahead([0.0, 70.0, 0.0], 0.0, 4.0);
        assert!((p[2] + 4.0).abs() < 1e-9 && p[0].abs() < 1e-9 && p[1] == 70.0);
        let q = ahead([0.0, 0.0, 0.0], std::f32::consts::FRAC_PI_2, 2.0);
        assert!((q[0] + 2.0).abs() < 1e-6 && q[2].abs() < 1e-6);
    }
}

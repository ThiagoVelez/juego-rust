//! Anuncio de partidas en la LAN por UDP broadcast.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::SocketAddr;

const SIGNATURE: &[u8; 6] = b"SFLAN1";
/// Segundos sin anunciarse tras los que una partida se quita de la lista.
pub const STALE_SECS: f64 = 4.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Announce {
    pub protocol: u16,
    pub game_version: String,
    pub world: String,
    pub host: String,
    pub players: u8,
    pub max: u8,
    pub mode: u8,
    pub port: u16,
}

impl Announce {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = SIGNATURE.to_vec();
        out.extend(postcard::to_stdvec(self).unwrap_or_default());
        out
    }
    /// `None` si el paquete no es un anuncio de SurvivalForest.
    pub fn from_bytes(b: &[u8]) -> Option<Announce> {
        let body = b.strip_prefix(SIGNATURE.as_slice())?;
        postcard::from_bytes(body).ok()
    }
}

/// Partidas vistas en la LAN, por dirección del anfitrión.
#[derive(Default)]
pub struct GameList {
    seen: HashMap<SocketAddr, (Announce, f64)>,
}

impl GameList {
    pub fn seen(&mut self, addr: SocketAddr, a: Announce, now: f64) {
        self.seen.insert(addr, (a, now));
    }
    /// Las que se anunciaron hace menos de 4 s, por nombre de mundo.
    pub fn fresh(&mut self, now: f64) -> Vec<(SocketAddr, Announce)> {
        self.seen.retain(|_, (_, t)| now - *t <= STALE_SECS);
        let mut v: Vec<_> = self
            .seen
            .iter()
            .map(|(k, (a, _))| (*k, a.clone()))
            .collect();
        v.sort_by(|x, y| x.1.world.cmp(&y.1.world).then(x.0.cmp(&y.0)));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(world: &str) -> Announce {
        Announce {
            protocol: 1,
            game_version: "0.4.0".into(),
            world: world.into(),
            host: "Ana".into(),
            players: 3,
            max: 10,
            mode: 0,
            port: 47800,
        }
    }

    #[test]
    fn announce_roundtrip() {
        let x = a("Mi mundo");
        assert_eq!(Announce::from_bytes(&x.to_bytes()), Some(x));
    }

    #[test]
    fn foreign_packet_ignored() {
        assert_eq!(Announce::from_bytes(b"hola"), None);
        assert_eq!(Announce::from_bytes(b"SFLAN1\xff\xff"), None);
        assert_eq!(Announce::from_bytes(b""), None);
    }

    #[test]
    fn stale_games_dropped_after_4s() {
        let mut l = GameList::default();
        let x: SocketAddr = "192.168.1.5:47800".parse().unwrap();
        let y: SocketAddr = "192.168.1.6:47800".parse().unwrap();
        l.seen(x, a("Beta"), 0.0);
        l.seen(y, a("Alfa"), 2.0);
        let f = l.fresh(3.0);
        assert_eq!(
            f.iter().map(|(_, g)| g.world.as_str()).collect::<Vec<_>>(),
            ["Alfa", "Beta"]
        );
        let f = l.fresh(5.0);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].0, y);
    }
}

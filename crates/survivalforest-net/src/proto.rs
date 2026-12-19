//! Mensajes entre el anfitrión y los clientes. Tipos simples, sin depender del juego:
//! el estado de supervivencia y el contenido de baúles viajan como bytes opacos.

use serde::{Deserialize, Serialize};

pub type Pos = [f64; 3];
pub type BPos = [i32; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NetStack {
    pub item: u16,
    pub count: u16,
    pub wear: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u16,
    pub game_version: String,
    pub name: String,
    /// Mods activos («id@versión», ordenados): deben ser los mismos que los del anfitrión.
    pub mods: Vec<String>,
}

/// Estado guardado de un jugador: posición y su supervivencia (bytes del juego).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerBlob {
    pub pos: Pos,
    pub yaw: f32,
    pub pitch: f32,
    pub flying: bool,
    pub survival: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Welcome {
    pub player_id: u32,
    pub world: String,
    pub seed: u64,
    /// 0 supervivencia, 1 creativo.
    pub mode: u8,
    pub time_ticks: u64,
    /// 0 despejado, 1 lluvia, 2 tormenta.
    pub sky: u8,
    pub spawn: BPos,
    pub save: Option<PlayerBlob>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RejectReason {
    Full,
    NameTaken(String),
    /// Mods del anfitrión (los del jugador no coinciden).
    Mods(Vec<String>),
    Version(String),
    Bad,
}

impl RejectReason {
    /// Texto para quien juega.
    pub fn message(&self) -> String {
        match self {
            RejectReason::Full => format!("La partida está llena ({0}/{0})", crate::MAX_PLAYERS),
            RejectReason::NameTaken(n) => format!("Ya hay un jugador llamado {n}"),
            RejectReason::Version(v) => format!("Versión distinta: el anfitrión tiene la {v}"),
            RejectReason::Mods(m) if m.is_empty() => {
                "El anfitrión juega sin mods: desactiva los tuyos".to_string()
            }
            RejectReason::Mods(m) => format!("El anfitrión usa estos mods: {}", m.join(", ")),
            RejectReason::Bad => "No se pudo conectar".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerSnap {
    pub id: u32,
    pub name: String,
    pub pos: Pos,
    pub yaw: f32,
    pub pitch: f32,
    pub held: Option<u16>,
    pub alive: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MobSnap {
    pub id: u32,
    pub kind: u16,
    pub pos: Pos,
    pub vel: Pos,
    pub yaw: f32,
    pub health: f32,
    pub age: f32,
    pub hurt_t: f32,
    pub dying: f32,
    pub on_ground: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ItemSnap {
    pub id: u64,
    pub stack: NetStack,
    pub pos: Pos,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToHost {
    Hello(Hello),
    Move {
        pos: Pos,
        yaw: f32,
        pitch: f32,
        held: Option<u16>,
        flying: bool,
        alive: bool,
    },
    WantColumn(i32, i32),
    Break(BPos),
    Place(BPos, u16),
    Attack(u32, Option<u16>),
    Feed(u32, u16),
    Pickup(u64),
    DropItems {
        stacks: Vec<NetStack>,
        pos: Pos,
        xp: f32,
    },
    OpenContainer(BPos),
    CloseContainer(BPos, Vec<u8>),
    PlayerState(PlayerBlob),
    Ping,
    Bye,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ToClient {
    Welcome(Welcome),
    Reject(RejectReason),
    /// `None`: sin cambios, genérala con la semilla.
    Column(i32, i32, Option<Vec<u8>>),
    Blocks(Vec<(BPos, u16)>),
    Players(Vec<PlayerSnap>),
    Mobs(Vec<MobSnap>),
    Items(Vec<ItemSnap>),
    Picked(u64, NetStack),
    Container(BPos, Vec<u8>),
    ContainerBusy,
    Hurt {
        damage: f32,
        from: Pos,
    },
    Fed(u32, bool),
    Sky {
        time_ticks: u64,
        sky: u8,
        strike: Option<Pos>,
    },
    Sound {
        what: u16,
        pos: Option<Pos>,
    },
    Notice(String),
    Ping,
    /// El anfitrión cierra la partida o echa al jugador.
    Bye(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_messages_exact() {
        assert_eq!(
            RejectReason::Full.message(),
            "La partida está llena (10/10)"
        );
        assert_eq!(
            RejectReason::NameTaken("Ana".into()).message(),
            "Ya hay un jugador llamado Ana"
        );
        assert_eq!(
            RejectReason::Version("0.4.1".into()).message(),
            "Versión distinta: el anfitrión tiene la 0.4.1"
        );
        assert_eq!(RejectReason::Bad.message(), "No se pudo conectar");
    }
}

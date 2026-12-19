//! Multijugador por LAN: protocolo, tramas, anuncio por UDP y conexiones.
//! No depende de Bevy: el juego vacía los canales en cada tick.

pub mod client;
pub mod discovery;
pub mod frame;
pub mod host;
pub mod proto;

/// Versión del protocolo (sube con cualquier cambio de los mensajes).
pub const PROTOCOL: u16 = 1;
/// Tamaño máximo de una trama.
pub const MAX_FRAME: usize = 4 << 20;
/// Jugadores por mundo, anfitrión incluido.
pub const MAX_PLAYERS: usize = 10;
/// Nombre de jugador: como mucho 16 caracteres.
pub const MAX_NAME: usize = 16;
pub const GAME_PORT: u16 = 47800;
pub const DISCOVERY_PORT: u16 = 47801;

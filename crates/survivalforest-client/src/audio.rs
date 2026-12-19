//! Sonido: mensajes para pedir sonidos. La síntesis llega en la tarea de audio.

use bevy::math::DVec3;
use bevy::prelude::*;
use survivalforest_core::mob::MobKind;

// Se consumen en la tarea de audio.
#[allow(dead_code)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Sfx {
    Call(MobKind),
    MobHurt(MobKind),
    MobDeath(MobKind),
    PlayerHurt,
    Thunder,
    Fire,
}

/// Pide un sonido; `pos` es dónde suena (sin posición: en la cabeza del jugador).
#[allow(dead_code)]
#[derive(Message, Copy, Clone, Debug)]
pub struct PlaySound {
    pub what: Sfx,
    pub pos: Option<DVec3>,
}

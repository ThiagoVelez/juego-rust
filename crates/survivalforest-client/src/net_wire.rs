//! Conversiones entre los tipos del juego y los del protocolo de red (que no conoce el juego).
//! Todo lo que llega de la red se valida: un número fuera de rango da `None`.

use crate::audio::Sfx;
use bevy::math::DVec3;
use survivalforest_core::BlockPos;
use survivalforest_core::GameMode;
use survivalforest_core::block::{BlockId, blocks};
use survivalforest_core::item::{ItemId, items};
use survivalforest_core::mob::{MobKind, mob_kinds};
pub use survivalforest_net::proto::{BPos, MobSnap, NetStack, Pos};
use survivalforest_sim::inventory::ItemStack;
use survivalforest_sim::mobs::Mob;
use survivalforest_sim::weather::Sky;

pub fn item_from_u16(v: u16) -> Option<ItemId> {
    ((v as usize) < items().len()).then_some(ItemId(v))
}

pub fn block_from_u16(v: u16) -> Option<BlockId> {
    ((v as usize) < blocks().len()).then_some(BlockId(v))
}

#[allow(dead_code)] // lo usa el cliente remoto (tarea 8)
pub fn kind_from_u16(v: u16) -> Option<MobKind> {
    ((v as usize) < mob_kinds().len()).then_some(MobKind(v))
}

pub fn stack_to_net(s: &ItemStack) -> NetStack {
    NetStack {
        item: s.item.0,
        count: s.count,
        wear: s.wear,
    }
}

/// Pila recibida: objeto existente y al menos uno (sin pasar del máximo de la pila).
pub fn stack_from_net(n: &NetStack) -> Option<ItemStack> {
    let item = item_from_u16(n.item)?;
    let mut s = ItemStack::new(item, n.count);
    s.wear = n.wear;
    (n.count > 0 && n.count <= s.max().max(1)).then_some(s)
}

pub fn sky_to_u8(s: Sky) -> u8 {
    match s {
        Sky::Clear => 0,
        Sky::Rain => 1,
        Sky::Storm => 2,
    }
}

#[allow(dead_code)] // lo usa el cliente remoto (tarea 8)
pub fn sky_from_u8(v: u8) -> Sky {
    match v {
        1 => Sky::Rain,
        2 => Sky::Storm,
        _ => Sky::Clear,
    }
}

pub fn mode_to_u8(m: GameMode) -> u8 {
    match m {
        GameMode::Survival => 0,
        GameMode::Creative => 1,
    }
}

#[allow(dead_code)] // lo usa el cliente remoto (tarea 8)
pub fn mode_from_u8(v: u8) -> GameMode {
    if v == 1 {
        GameMode::Creative
    } else {
        GameMode::Survival
    }
}

/// Sonidos: los fijos van del 0 al 2; los de criaturas, 1000 × grupo + especie.
pub fn sfx_to_u16(s: Sfx) -> u16 {
    match s {
        Sfx::PlayerHurt => 0,
        Sfx::Thunder => 1,
        Sfx::Fire => 2,
        Sfx::Call(k) => 1000 + k.0,
        Sfx::MobHurt(k) => 2000 + k.0,
        Sfx::MobDeath(k) => 3000 + k.0,
    }
}

#[allow(dead_code)] // lo usa el cliente remoto (tarea 8)
pub fn sfx_from_u16(v: u16) -> Option<Sfx> {
    Some(match v {
        0 => Sfx::PlayerHurt,
        1 => Sfx::Thunder,
        2 => Sfx::Fire,
        1000..=1999 => Sfx::Call(kind_from_u16(v - 1000)?),
        2000..=2999 => Sfx::MobHurt(kind_from_u16(v - 2000)?),
        3000..=3999 => Sfx::MobDeath(kind_from_u16(v - 3000)?),
        _ => return None,
    })
}

pub fn pos(p: DVec3) -> Pos {
    p.to_array()
}

pub fn dvec(p: Pos) -> DVec3 {
    DVec3::from_array(p)
}

pub fn bpos(p: BlockPos) -> BPos {
    [p.x, p.y, p.z]
}

pub fn block_pos(p: BPos) -> BlockPos {
    BlockPos::new(p[0], p[1], p[2])
}

pub fn mob_snap(m: &Mob) -> MobSnap {
    MobSnap {
        id: m.id,
        kind: m.kind.0,
        pos: pos(m.pos),
        vel: pos(m.vel),
        yaw: m.yaw,
        health: m.health,
        age: m.age,
        hurt_t: m.hurt_t,
        dying: m.dying,
        on_ground: m.on_ground,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::Sfx;
    use survivalforest_core::GameMode;
    use survivalforest_core::item::item_by_key;
    use survivalforest_core::mob::MobKind;
    use survivalforest_sim::inventory::ItemStack;
    use survivalforest_sim::weather::Sky;

    #[test]
    fn stack_roundtrip_and_bad_ids() {
        let mut s = ItemStack::new(item_by_key("coal").unwrap(), 7);
        s.wear = 3;
        assert_eq!(stack_from_net(&stack_to_net(&s)), Some(s));
        let bad = NetStack {
            item: 60000,
            count: 1,
            wear: 0,
        };
        assert_eq!(stack_from_net(&bad), None);
        let empty = NetStack {
            item: 1,
            count: 0,
            wear: 0,
        };
        assert_eq!(stack_from_net(&empty), None);
    }

    #[test]
    fn sky_and_mode_roundtrip() {
        for s in [Sky::Clear, Sky::Rain, Sky::Storm] {
            assert_eq!(sky_from_u8(sky_to_u8(s)), s);
        }
        assert_eq!(sky_from_u8(200), Sky::Clear);
        for m in [GameMode::Survival, GameMode::Creative] {
            assert_eq!(mode_from_u8(mode_to_u8(m)), m);
        }
    }

    #[test]
    fn sfx_roundtrip() {
        for s in [
            Sfx::PlayerHurt,
            Sfx::Thunder,
            Sfx::Fire,
            Sfx::Call(MobKind(2)),
            Sfx::MobHurt(MobKind(5)),
            Sfx::MobDeath(MobKind(0)),
        ] {
            assert_eq!(sfx_from_u16(sfx_to_u16(s)), Some(s));
        }
        assert_eq!(sfx_from_u16(9999), None);
    }

    #[test]
    fn block_ids_validated() {
        assert_eq!(block_from_u16(1).map(|b| b.0), Some(1));
        assert_eq!(block_from_u16(60000), None);
        assert_eq!(item_from_u16(60000), None);
    }
}

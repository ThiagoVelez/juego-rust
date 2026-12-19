//! Botín de los baúles de vereda: determinista por semilla y posición.

use crate::furnace::Chest;
use crate::inventory::ItemStack;
use crate::rng::SimRng;
use survivalforest_core::BlockPos;
use survivalforest_core::item::item_by_key;

/// (objeto, mínimo, máximo, probabilidad)
const TABLE: &[(&str, i32, i32, f32)] = &[
    ("platano", 2, 5, 0.8),
    ("guayaba", 1, 4, 0.6),
    ("mora", 2, 6, 0.5),
    ("honey", 1, 3, 0.4),
    ("beef_cooked", 1, 3, 0.4),
    ("chicken_cooked", 1, 3, 0.3),
    ("coal", 2, 8, 0.6),
    ("copper_ingot", 1, 4, 0.4),
    ("iron_ingot", 1, 3, 0.3),
    ("gold_ingot", 1, 2, 0.1),
    ("planks", 4, 12, 0.5),
];
const TOOLS: &[&str] = &[
    "machete_stone",
    "pick_stone",
    "axe_copper",
    "machete_copper",
    "shovel_stone",
];

/// Contenido del baúl de vereda en `pos`: comida, lingotes y a veces una herramienta.
pub fn village_chest(seed: u64, pos: BlockPos) -> Chest {
    let mut rng = SimRng::new(
        seed ^ 0x1007_C4E5
            ^ (pos.x as i64 as u64).wrapping_mul(0x9E37_79B9)
            ^ (pos.y as i64 as u64).wrapping_mul(0x85EB_CA6B)
            ^ (pos.z as i64 as u64).wrapping_mul(0xC2B2_AE35),
    );
    let mut chest = Chest::default();
    let n = chest.slots.len();
    let mut put = |rng: &mut SimRng, s: ItemStack| {
        for _ in 0..8 {
            let i = rng.range_i(0, n as i32 - 1) as usize;
            if chest.slots.0[i].is_none() {
                chest.slots.0[i] = Some(s);
                return;
            }
        }
    };
    for (key, lo, hi, p) in TABLE {
        if rng.chance(*p)
            && let Some(it) = item_by_key(key)
        {
            let c = rng.range_i(*lo, *hi) as u16;
            put(&mut rng, ItemStack::new(it, c));
        }
    }
    if rng.chance(0.5) {
        let t = TOOLS[rng.range_i(0, TOOLS.len() as i32 - 1) as usize];
        if let Some(it) = item_by_key(t) {
            put(&mut rng, ItemStack::new(it, 1));
        }
    }
    if chest.slots.is_empty()
        && let Some(it) = item_by_key("platano")
    {
        chest.slots.0[0] = Some(ItemStack::new(it, 3));
    }
    chest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::containers::{BlockEntities, BlockEntity};
    use crate::drops::GroundItems;
    use crate::persist::{save_extras, try_load_extras};

    fn chest_of(e: &BlockEntity) -> Chest {
        match e {
            BlockEntity::Chest(c) => c.clone(),
            _ => panic!("no es baúl"),
        }
    }

    #[test]
    fn loot_is_deterministic_and_not_empty() {
        let p = BlockPos::new(100, 70, -40);
        let a = village_chest(9, p);
        assert_eq!(a, village_chest(9, p));
        assert!(!a.slots.is_empty());
        assert_ne!(a, village_chest(9, BlockPos::new(101, 70, -40)));
    }

    #[test]
    fn loot_once_and_kept() {
        let p = BlockPos::new(5, 70, 5);
        let is_loot = |q: BlockPos| q == p;
        let mut be = BlockEntities::default();
        let first = chest_of(be.open_or_loot(p, is_loot, 3));
        assert!(!first.slots.is_empty());
        assert_eq!(chest_of(be.open_or_loot(p, is_loot, 3)), first);

        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("region")).unwrap();
        save_extras(d.path(), (0, 0), &be, &GroundItems::default(), &[]).unwrap();
        let (mut back, _, _) = try_load_extras(d.path(), (0, 0)).unwrap();
        assert_eq!(chest_of(back.open_or_loot(p, is_loot, 3)), first);

        // Vaciarlo no lo vuelve a llenar.
        if let Some(BlockEntity::Chest(c)) = back.0.get_mut(&p) {
            c.slots.drain_all();
        }
        assert!(chest_of(back.open_or_loot(p, is_loot, 3)).slots.is_empty());

        // Un baúl normal sale vacío.
        let other = BlockPos::new(6, 70, 5);
        assert!(
            chest_of(back.open_or_loot(other, is_loot, 3))
                .slots
                .is_empty()
        );
    }
}

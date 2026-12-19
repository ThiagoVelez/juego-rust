use super::combat::{attack_wear, pick_target};
use super::*;
use crate::inventory::Inventory;
use crate::testworld::{flat, put};
use crate::vitals::Vitals;
use survivalforest_core::block::{LOG, STONE};
use survivalforest_core::item::{attack_damage, item_by_key};
use survivalforest_core::mob::mob_by_key;

fn k(key: &str) -> MobKind {
    mob_by_key(key).unwrap()
}

/// Golpes hasta matar, dejando pasar la invulnerabilidad entre uno y otro.
fn hits_to_kill(held: Option<&str>) -> usize {
    let mut m = Mobs::new(1);
    let id = m.spawn(k("paramo_cow"), DVec3::new(0.5, 61.0, 0.5), false);
    let dmg = attack_damage(held.map(|h| item_by_key(h).unwrap()));
    let mut n = 0;
    while m.get(id).is_some() {
        m.get_mut(id).unwrap().hurt_t = 0.0;
        m.hit(id, dmg, DVec3::new(-1.0, 61.0, 0.5), 1);
        n += 1;
        assert!(n < 100);
    }
    n
}

#[test]
fn machete_kills_faster_than_hand() {
    assert!(hits_to_kill(Some("machete_stone")) < hits_to_kill(None));
}

#[test]
fn knockback_and_invulnerability() {
    let mut m = Mobs::new(2);
    let id = m.spawn(k("paramo_cow"), DVec3::new(0.5, 61.0, 0.5), false);
    let full = m.get(id).unwrap().health;
    let ev = m.hit(id, 2.0, DVec3::new(-1.0, 61.0, 0.5), 1);
    assert!(ev.iter().any(|e| matches!(e, MobEvent::Hurt { .. })));
    assert!(m.hit(id, 2.0, DVec3::new(-1.0, 61.0, 0.5), 1).is_empty());
    let cow = m.get(id).unwrap();
    assert_eq!(cow.health, full - 2.0);
    assert!(cow.ai.knock.x > 0.0, "empuje lejos del golpe");
}

#[test]
fn death_gives_drops_and_xp_from_data() {
    let mut m = Mobs::new(3);
    let id = m.spawn(k("paramo_cow"), DVec3::new(0.5, 61.0, 0.5), false);
    let ev = m.hit(id, 100.0, DVec3::new(-1.0, 61.0, 0.5), 1);
    let def = mob_kind(k("paramo_cow"));
    let (drops, xp) = ev
        .iter()
        .find_map(|e| match e {
            MobEvent::Died { drops, xp, .. } => Some((drops.clone(), *xp)),
            _ => None,
        })
        .expect("muere");
    assert_eq!(xp, def.xp);
    let beef = item_by_key("beef_raw").unwrap();
    assert!(
        drops
            .iter()
            .any(|s| s.item == beef && (1..=3).contains(&s.count))
    );
    assert!(drops.iter().all(|s| {
        def.drops
            .iter()
            .any(|d| item_by_key(&d.item) == Some(s.item))
    }));
    assert!(m.get(id).is_none());
}

#[test]
fn block_in_front_wins() {
    assert_eq!(pick_target(Some((3, 4.0)), Some(2.5)), None);
    assert_eq!(pick_target(Some((3, 2.0)), Some(2.5)), Some(3));
    assert_eq!(pick_target(Some((3, 2.0)), None), Some(3));
}

#[test]
fn raycast_finds_the_mob_in_front() {
    let mut m = Mobs::new(4);
    let id = m.spawn(k("paramo_cow"), DVec3::new(3.5, 61.0, 0.5), false);
    let eye = DVec3::new(0.5, 62.0, 0.5);
    let (hit, d) = m.raycast(eye, DVec3::X, 5.0).expect("la ve");
    assert_eq!(hit, id);
    assert!(d > 2.0 && d < 3.5);
    assert!(m.raycast(eye, -DVec3::X, 5.0).is_none());
    assert!(m.raycast(eye, DVec3::X, 2.0).is_none());
}

#[test]
fn hitting_a_neutral_angers_it() {
    let mut m = Mobs::new(5);
    let id = m.spawn(k("spectacled_bear"), DVec3::new(0.5, 61.0, 0.5), false);
    m.hit(id, 1.0, DVec3::new(-1.0, 61.0, 0.5), 7);
    assert_eq!(m.get(id).unwrap().angry_at, Some(7));
}

#[test]
fn player_damage_respects_creative() {
    let mut v = Vitals::default();
    let full = v.health;
    assert_eq!(v.damage(4.0, GameMode::Creative), 0.0);
    assert_eq!(v.health, full);
    assert_eq!(v.damage(4.0, GameMode::Survival), 4.0);
    assert_eq!(v.health, full - 4.0);
}

#[test]
fn attack_wears_tools() {
    let mut inv = Inventory::default();
    inv.slots.0[0] = Some(ItemStack::new(item_by_key("machete_wood").unwrap(), 1));
    inv.slots.0[1] = Some(ItemStack::new(item_by_key("pick_wood").unwrap(), 1));
    attack_wear(&mut inv, 0);
    attack_wear(&mut inv, 1);
    attack_wear(&mut inv, 2);
    assert_eq!(inv.slots.0[0].as_ref().unwrap().wear, 1);
    assert_eq!(inv.slots.0[1].as_ref().unwrap().wear, 2);
    assert!(inv.slots.0[2].is_none());
}

fn light(_: BlockPos) -> u8 {
    15
}
fn biome(_: i32, _: i32) -> &'static str {
    "paramo"
}

#[test]
fn fire_and_lightning_hurt_mobs() {
    let mut w = flat(2, 60, STONE);
    put(&mut w, 0, 60, 0, LOG);
    let mut fires = Fires::new(1);
    let edit = fires.ignite(&w, BlockPos::new(0, 61, 0)).expect("prende");
    crate::testworld::apply(&mut w, &[edit]);
    fires.burn_forever_for_tests();
    let mut m = Mobs::new(6);
    let id = m.spawn(k("goat"), DVec3::new(0.5, 61.0, 0.5), false);
    let full = m.get(id).unwrap().health;
    let c = TickCtx {
        w: &w,
        players: &[],
        night: 0.0,
        sky: Sky::Clear,
        dt: 0.05,
        light_at: &light,
        biome_at: &biome,
        fires: &fires,
    };
    let mut ev = Vec::new();
    for _ in 0..25 {
        ev.extend(m.tick(&c));
    }
    assert!(m.get(id).unwrap().health < full);
    assert!(ev.iter().any(|e| matches!(e, MobEvent::Hurt { .. })));

    let before = m.get(id).unwrap().health;
    let at = m.get(id).unwrap().pos;
    m.get_mut(id).unwrap().hurt_t = 0.0;
    m.strike(at + DVec3::X);
    assert!(m.get(id).is_none_or(|g| g.health < before));
}

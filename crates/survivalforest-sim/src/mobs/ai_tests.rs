use super::*;
use crate::testworld::flat;
use survivalforest_core::block::STONE;
use survivalforest_core::item::item_by_key;
use survivalforest_core::mob::mob_by_key;
use survivalforest_core::tuning::tuning;

fn k(key: &str) -> MobKind {
    mob_by_key(key).expect("especie")
}
fn light(_: BlockPos) -> u8 {
    15
}
fn biome(_: i32, _: i32) -> &'static str {
    "paramo"
}
fn player(x: f64, mode: GameMode, held: Option<&str>) -> PlayerView {
    PlayerView {
        id: 1,
        feet: DVec3::new(x, 61.0, 0.5),
        mode,
        held: held.map(|h| item_by_key(h).expect("objeto")),
        alive: true,
    }
}

/// Avanza `secs` con los jugadores dados y devuelve todos los eventos.
fn run<W: ChunkAccess>(
    m: &mut Mobs,
    w: &W,
    ps: &[PlayerView],
    night: f32,
    secs: f32,
) -> Vec<MobEvent> {
    let fires = Fires::new(1);
    let c = TickCtx {
        w,
        players: ps,
        night,
        sky: Sky::Clear,
        dt: 0.05,
        light_at: &light,
        biome_at: &biome,
        fires: &fires,
    };
    let mut ev = Vec::new();
    for _ in 0..(secs / 0.05).round() as usize {
        ev.extend(m.tick(&c));
    }
    ev
}

fn attacks(ev: &[MobEvent]) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match e {
            MobEvent::AttackPlayer { damage, .. } => Some(*damage),
            _ => None,
        })
        .collect()
}

fn hdist(a: DVec3, b: DVec3) -> f64 {
    DVec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

#[test]
fn passive_flees_after_hit() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(1);
    let p = player(0.5, GameMode::Survival, None);
    let id = m.spawn(k("paramo_cow"), DVec3::new(1.5, 61.0, 0.5), false);
    m.scare(id, p.feet);
    run(&mut m, &w, std::slice::from_ref(&p), 0.0, 4.0);
    assert!(hdist(m.get(id).unwrap().pos, p.feet) >= 6.0);
}

#[test]
fn cow_follows_player_holding_food() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(2);
    let p = player(0.5, GameMode::Survival, Some("guayaba"));
    let id = m.spawn(k("paramo_cow"), DVec3::new(9.5, 61.0, 0.5), false);
    run(&mut m, &w, std::slice::from_ref(&p), 0.0, 12.0);
    assert!(hdist(m.get(id).unwrap().pos, p.feet) <= 3.5);
    assert_eq!(m.get(id).unwrap().state, MobState::Follow);
}

#[test]
fn two_fed_adults_make_a_baby_that_grows() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(3);
    let a = m.spawn(k("goat"), DVec3::new(0.5, 61.0, 0.5), false);
    let b = m.spawn(k("goat"), DVec3::new(3.5, 61.0, 0.5), false);
    let food = item_by_key("platano").unwrap();
    assert!(m.feed(a, food));
    assert!(m.feed(b, food));
    let ev = run(&mut m, &w, &[], 0.0, 15.0);
    let born: Vec<MobId> = ev
        .iter()
        .filter_map(|e| match e {
            MobEvent::Born { id } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(born.len(), 1);
    let baby = born[0];
    assert!(m.get(baby).unwrap().baby());
    run(&mut m, &w, &[], 0.0, tuning().grow_secs);
    assert!(!m.get(baby).unwrap().baby());
}

#[test]
fn breed_cooldown_blocks_second_baby() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(4);
    let a = m.spawn(k("hen"), DVec3::new(0.5, 61.0, 0.5), false);
    let b = m.spawn(k("hen"), DVec3::new(2.5, 61.0, 0.5), false);
    let food = item_by_key("mora").unwrap();
    m.feed(a, food);
    m.feed(b, food);
    run(&mut m, &w, &[], 0.0, 15.0);
    assert!(!m.feed(a, food));
    assert!(!m.feed(b, food));
    let ev = run(&mut m, &w, &[], 0.0, 20.0);
    assert!(!ev.iter().any(|e| matches!(e, MobEvent::Born { .. })));
}

#[test]
fn hostile_chases_and_attacks_survival_player() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(5);
    m.spawn(k("wendigo"), DVec3::new(12.5, 61.0, 0.5), false);
    let ev = run(
        &mut m,
        &w,
        &[player(0.5, GameMode::Survival, None)],
        1.0,
        15.0,
    );
    let a = attacks(&ev);
    assert!(!a.is_empty());
    assert!(a.iter().all(|d| *d == 6.0));
}

#[test]
fn no_attacks_in_creative_even_mid_chase() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(6);
    let id = m.spawn(k("wendigo"), DVec3::new(18.5, 61.0, 0.5), false);
    run(
        &mut m,
        &w,
        &[player(0.5, GameMode::Survival, None)],
        1.0,
        2.0,
    );
    assert_eq!(m.get(id).unwrap().state, MobState::Chase);
    let ev = run(
        &mut m,
        &w,
        &[player(0.5, GameMode::Creative, None)],
        1.0,
        10.0,
    );
    assert!(attacks(&ev).is_empty());
}

#[test]
fn bear_neutral_until_hit() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(7);
    let p = player(0.5, GameMode::Survival, None);
    let id = m.spawn(k("spectacled_bear"), DVec3::new(2.5, 61.0, 0.5), false);
    assert!(attacks(&run(&mut m, &w, std::slice::from_ref(&p), 1.0, 10.0)).is_empty());
    let at = m.get(id).unwrap().pos;
    m.anger_group(at, k("spectacled_bear"), 1, 2.0);
    assert!(!attacks(&run(&mut m, &w, &[p], 1.0, 10.0)).is_empty());
}

#[test]
fn bees_anger_as_group() {
    let mut m = Mobs::new(8);
    let near: Vec<MobId> = (0..3)
        .map(|i| m.spawn(k("bees"), DVec3::new(i as f64, 64.0, 0.5), false))
        .collect();
    let far = m.spawn(k("bees"), DVec3::new(30.5, 64.0, 0.5), false);
    m.anger_group(DVec3::new(1.0, 64.0, 0.5), k("bees"), 9, 8.0);
    assert!(
        near.iter()
            .all(|id| m.get(*id).unwrap().angry_at == Some(9))
    );
    assert_eq!(m.get(far).unwrap().angry_at, None);
}

#[test]
fn ghost_fades_at_dawn() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(9);
    let id = m.spawn(k("ghost"), DVec3::new(0.5, 64.0, 0.5), false);
    let ev = run(&mut m, &w, &[], 0.0, 5.0);
    assert!(ev.iter().any(|e| matches!(e,
        MobEvent::Died { id: d, drops, xp, .. } if *d == id && drops.is_empty() && *xp == 0.0)));
    assert!(m.get(id).is_none());
}

#[test]
fn dead_player_is_not_targeted() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(10);
    let id = m.spawn(k("wendigo"), DVec3::new(3.5, 61.0, 0.5), false);
    let mut p = player(0.5, GameMode::Survival, None);
    p.alive = false;
    let ev = run(&mut m, &w, &[p], 1.0, 10.0);
    assert!(attacks(&ev).is_empty());
    assert_ne!(m.get(id).unwrap().state, MobState::Chase);
}

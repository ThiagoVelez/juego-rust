use super::*;
use crate::testworld::{flat, layer};
use survivalforest_core::block::STONE;
use survivalforest_core::mob::{Category, mob_by_key};
use survivalforest_core::tuning::tuning;

fn dark(_: BlockPos) -> u8 {
    0
}
fn bright(_: BlockPos) -> u8 {
    15
}
fn paramo(_: i32, _: i32) -> &'static str {
    "paramo"
}
fn me(mode: GameMode) -> PlayerView {
    PlayerView {
        id: 1,
        feet: DVec3::new(0.5, 61.0, 0.5),
        mode,
        held: None,
        alive: true,
    }
}

/// Mundo plano de 11×11 chunks con suelo en y=60 y, si `cave`, un piso de cueva en y=40.
fn world(cave: bool) -> crate::testworld::TestWorld {
    let mut w = flat(5, 60, STONE);
    if cave {
        layer(&mut w, 40, STONE);
    }
    w
}

/// Llama a `spawn_tick` `n` veces y devuelve las criaturas.
fn spawn_n<W: ChunkAccess>(
    w: &W,
    ps: &[PlayerView],
    night: f32,
    sky: Sky,
    light: &dyn Fn(BlockPos) -> u8,
    n: usize,
    mut each: impl FnMut(&Mobs),
) -> Mobs {
    let fires = Fires::new(1);
    let c = TickCtx {
        w,
        players: ps,
        night,
        sky,
        dt: 0.05,
        light_at: light,
        biome_at: &paramo,
        fires: &fires,
    };
    let mut m = Mobs::new(42);
    for _ in 0..n {
        m.spawn_tick(&c);
        each(&m);
    }
    m
}

fn count(m: &Mobs, cat: Category) -> usize {
    m.list.iter().filter(|x| x.def().category == cat).count()
}

#[test]
fn hostiles_only_at_night_and_dark() {
    let w = world(false);
    let p = [me(GameMode::Survival)];
    let day = spawn_n(&w, &p, 0.0, Sky::Clear, &dark, 200, |_| {});
    assert_eq!(count(&day, Category::Hostile), 0);
    let lit = spawn_n(&w, &p, 1.0, Sky::Clear, &bright, 200, |_| {});
    assert_eq!(count(&lit, Category::Hostile), 0);
    let night = spawn_n(&w, &p, 1.0, Sky::Clear, &dark, 200, |_| {});
    assert!(count(&night, Category::Hostile) > 0);
}

#[test]
fn storms_allow_daytime_hostiles() {
    let w = world(false);
    let m = spawn_n(
        &w,
        &[me(GameMode::Survival)],
        0.0,
        Sky::Storm,
        &dark,
        200,
        |_| {},
    );
    assert!(count(&m, Category::Hostile) > 0);
}

#[test]
fn no_hostiles_in_creative() {
    let w = world(true);
    let m = spawn_n(
        &w,
        &[me(GameMode::Creative)],
        1.0,
        Sky::Clear,
        &dark,
        300,
        |_| {},
    );
    assert_eq!(count(&m, Category::Hostile), 0);
}

#[test]
fn caps_per_category() {
    let w = world(false);
    let p = [me(GameMode::Survival)];
    let t = tuning();
    spawn_n(&w, &p, 0.0, Sky::Clear, &bright, 600, |m| {
        assert!(count(m, Category::Passive) + count(m, Category::Neutral) <= t.mob_cap_passive);
    });
    spawn_n(&w, &p, 1.0, Sky::Clear, &dark, 600, |m| {
        assert!(count(m, Category::Hostile) <= t.mob_cap_hostile);
    });
}

#[test]
fn spawn_distance_band() {
    let w = world(true);
    let p = [me(GameMode::Survival)];
    let t = tuning();
    for (night, light) in [(0.0, &bright as &dyn Fn(BlockPos) -> u8), (1.0, &dark)] {
        let m = spawn_n(&w, &p, night, Sky::Clear, light, 100, |_| {});
        assert!(!m.list.is_empty());
        for x in &m.list {
            let d = DVec3::new(x.pos.x - 0.5, 0.0, x.pos.z - 0.5).length();
            assert!(
                d >= t.mob_spawn_min - 2.5 && d <= t.mob_spawn_max + 2.5,
                "a {d}"
            );
        }
    }
}

#[test]
fn species_in_their_biomes() {
    let w = world(false);
    let hen = mob_by_key("hen").unwrap();
    let m = spawn_n(
        &w,
        &[me(GameMode::Survival)],
        0.0,
        Sky::Clear,
        &bright,
        300,
        |_| {},
    );
    assert!(!m.list.is_empty());
    assert!(m.list.iter().all(|x| x.kind != hen));
}

#[test]
fn spiders_underground_only() {
    let w = world(true);
    let spider = mob_by_key("giant_spider").unwrap();
    let m = spawn_n(
        &w,
        &[me(GameMode::Survival)],
        1.0,
        Sky::Clear,
        &dark,
        300,
        |_| {},
    );
    let spiders: Vec<_> = m.list.iter().filter(|x| x.kind == spider).collect();
    assert!(!spiders.is_empty());
    assert!(spiders.iter().all(|x| x.pos.y < 60.0));
    assert!(
        m.list
            .iter()
            .filter(|x| x.kind != spider)
            .all(|x| x.pos.y >= 61.0)
    );
}

#[test]
fn far_hostiles_despawn_passives_stay() {
    let mut m = Mobs::new(1);
    let ghost = m.spawn(
        mob_by_key("wendigo").unwrap(),
        DVec3::new(120.5, 61.0, 0.5),
        false,
    );
    let near = m.spawn(
        mob_by_key("wendigo").unwrap(),
        DVec3::new(30.5, 61.0, 0.5),
        false,
    );
    let cow = m.spawn(
        mob_by_key("paramo_cow").unwrap(),
        DVec3::new(120.5, 61.0, 0.5),
        false,
    );
    m.despawn_far(&[me(GameMode::Survival)]);
    assert!(m.get(ghost).is_none());
    assert!(m.get(near).is_some());
    assert!(m.get(cow).is_some());
}

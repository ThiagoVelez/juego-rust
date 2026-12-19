use super::*;
use crate::testworld::{flat, put};
use survivalforest_core::block::{STONE, WATER};
use survivalforest_core::mob::mob_by_key;

fn k(key: &str) -> MobKind {
    mob_by_key(key).expect("especie")
}

fn no_light(_: BlockPos) -> u8 {
    15
}
fn biome(_: i32, _: i32) -> &'static str {
    "paramo"
}

fn run<W: ChunkAccess>(mobs: &mut Mobs, w: &W, secs: f32, mut each: impl FnMut(&Mobs)) {
    let fires = Fires::new(1);
    let ctx = TickCtx {
        w,
        players: &[],
        night: 0.0,
        sky: Sky::Clear,
        dt: 0.05,
        light_at: &no_light,
        biome_at: &biome,
        fires: &fires,
    };
    for _ in 0..(secs / 0.05) as usize {
        mobs.tick(&ctx);
        each(mobs);
    }
}

#[test]
fn walker_falls_and_rests_on_ground() {
    let w = flat(2, 60, STONE);
    let mut m = Mobs::new(3);
    let id = m.spawn(k("paramo_cow"), DVec3::new(0.5, 70.0, 0.5), false);
    run(&mut m, &w, 5.0, |_| {});
    let c = m.get(id).unwrap();
    assert!((c.pos.y - 61.0).abs() < 0.01, "y = {}", c.pos.y);
    assert!(c.on_ground);
}

#[test]
fn wanderer_never_enters_walls() {
    let mut w = flat(2, 60, STONE);
    for i in -6..=6 {
        for y in 61..=62 {
            put(&mut w, i, y, -6, STONE);
            put(&mut w, i, y, 6, STONE);
            put(&mut w, -6, y, i, STONE);
            put(&mut w, 6, y, i, STONE);
        }
    }
    put(&mut w, 2, 61, 2, STONE);
    let mut m = Mobs::new(9);
    for (i, key) in ["paramo_cow", "hen", "goat", "giant_spider"]
        .iter()
        .enumerate()
    {
        m.spawn(k(key), DVec3::new(-2.5 + i as f64, 61.0, 0.5), false);
    }
    run(&mut m, &w, 60.0, |ms| {
        for mob in &ms.list {
            let b = mob.aabb();
            for x in b.min.x.floor() as i32..=b.max.x.floor() as i32 {
                for y in b.min.y.floor() as i32..=b.max.y.floor() as i32 {
                    for z in b.min.z.floor() as i32..=b.max.z.floor() as i32 {
                        let p = BlockPos::new(x, y, z);
                        assert!(
                            !(crate::physics::is_solid(&w, p) && b.intersects_block(p)),
                            "{} dentro de {p:?}",
                            mob.kind.0
                        );
                    }
                }
            }
        }
    });
}

#[test]
fn walker_steps_up_one_block_not_two() {
    let mut w = flat(2, 60, STONE);
    for x in 2..8 {
        for z in -3..=3 {
            put(&mut w, x, 61, z, STONE);
        }
    }
    let mut m = Mobs::new(1);
    let a = m.spawn(k("goat"), DVec3::new(0.5, 61.0, 0.5), false);
    for _ in 0..60 {
        body::step(
            &w,
            m.list.iter_mut().find(|x| x.id == a).unwrap(),
            DVec3::new(1.0, 0.0, 0.0),
            0.05,
        );
    }
    let g = m.get(a).unwrap();
    assert!(
        g.pos.x > 2.5 && (g.pos.y - 62.0).abs() < 0.01,
        "{:?}",
        g.pos
    );

    for x in 2..8 {
        for z in -3..=3 {
            put(&mut w, x, 62, z, STONE);
        }
    }
    let b = m.spawn(k("goat"), DVec3::new(0.5, 61.0, 0.5), false);
    for _ in 0..60 {
        body::step(
            &w,
            m.list.iter_mut().find(|x| x.id == b).unwrap(),
            DVec3::new(1.0, 0.0, 0.0),
            0.05,
        );
    }
    assert!(m.get(b).unwrap().pos.x < 2.0);
}

#[test]
fn mob_in_unloaded_chunk_stays_put() {
    let w = flat(1, 60, STONE);
    let mut m = Mobs::new(2);
    let start = DVec3::new(500.5, 70.0, 0.5);
    let id = m.spawn(k("paramo_cow"), start, false);
    run(&mut m, &w, 10.0, |_| {});
    assert_eq!(m.get(id).unwrap().pos, start);
}

#[test]
fn macaw_flies_and_turtle_floats() {
    let mut w = flat(2, 50, STONE);
    for x in -4..=4 {
        for z in -4..=4 {
            for y in 51..=60 {
                put(&mut w, x, y, z, WATER);
            }
        }
    }
    let mut m = Mobs::new(4);
    let bird = m.spawn(k("macaw"), DVec3::new(20.5, 52.0, 20.5), false);
    let turtle = m.spawn(k("turtle"), DVec3::new(0.5, 54.0, 0.5), false);
    let mut low = f64::MAX;
    run(&mut m, &w, 10.0, |ms| {
        low = low.min(ms.get(bird).unwrap().pos.y)
    });
    let b = m.get(bird).unwrap();
    assert!(b.pos.y >= 53.5, "la guacamaya bajó a {}", b.pos.y);
    assert!(low > 51.0);
    let t = m.get(turtle).unwrap();
    assert!(
        (59.6..=61.3).contains(&t.pos.y),
        "tortuga en y = {}",
        t.pos.y
    );
}

#[test]
fn spider_climbs_walls() {
    let mut w = flat(2, 60, STONE);
    for x in 3..30 {
        for z in -3..=3 {
            for y in 61..=64 {
                put(&mut w, x, y, z, STONE);
            }
        }
    }
    let mut m = Mobs::new(5);
    let s = m.spawn(k("giant_spider"), DVec3::new(0.5, 61.0, 0.5), false);
    for _ in 0..200 {
        body::step(
            &w,
            m.list.iter_mut().find(|x| x.id == s).unwrap(),
            DVec3::new(1.0, 0.0, 0.0),
            0.05,
        );
    }
    let sp = m.get(s).unwrap();
    assert!(sp.pos.y >= 64.99, "araña en {:?}", sp.pos);
}

#[test]
fn same_seed_same_behavior() {
    let w = flat(2, 60, STONE);
    let mk = || {
        let mut m = Mobs::new(77);
        m.spawn(k("hen"), DVec3::new(0.5, 61.0, 0.5), false);
        m.spawn(k("goat"), DVec3::new(4.5, 61.0, 0.5), true);
        m
    };
    let (mut a, mut b) = (mk(), mk());
    run(&mut a, &w, 20.0, |_| {});
    run(&mut b, &w, 20.0, |_| {});
    for (x, y) in a.list.iter().zip(&b.list) {
        assert_eq!(x.pos, y.pos);
    }
    assert!(
        a.list[0].pos != DVec3::new(0.5, 61.0, 0.5),
        "debería deambular"
    );
}

#[test]
fn adopted_mobs_get_fresh_ids() {
    let mut a = Mobs::new(1);
    a.spawn(k("hen"), DVec3::ZERO, false);
    let mut b = Mobs::new(2);
    b.spawn(k("goat"), DVec3::ZERO, false);
    a.adopt(b.list.clone());
    assert_eq!(a.list.len(), 2);
    assert_ne!(a.list[0].id, a.list[1].id);
}

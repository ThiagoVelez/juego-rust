//! Partida de prueba de la etapa 3 sin ventana: animales de día, crías, carne asada,
//! hostiles de noche, tormenta y fuego, vereda con botín, y guardar las vacas.

use glam::DVec3;
use std::collections::HashMap;
use survivalforest_core::block::{AIR, LEAVES, LOG};
use survivalforest_core::item::{attack_damage, item_by_key};
use survivalforest_core::mob::{Category, mob_by_key};
use survivalforest_core::{BlockPos, ChunkPos, GameMode};
use survivalforest_sim::containers::{BlockEntities, BlockEntity};
use survivalforest_sim::drops::GroundItems;
use survivalforest_sim::fire::Fires;
use survivalforest_sim::furnace::Furnace;
use survivalforest_sim::inventory::ItemStack;
use survivalforest_sim::mobs::{MobEvent, Mobs, PlayerView, TickCtx};
use survivalforest_sim::persist::{save_all_extras, try_load_extras};
use survivalforest_sim::vitals::Vitals;
use survivalforest_sim::weather::{Sky, Weather};
use survivalforest_world::worldgen::villages;
use survivalforest_world::{ChunkAccess, ChunkColumn, WorldGen};

const SEED: u64 = 20_261_218;

type W = HashMap<ChunkPos, ChunkColumn>;

/// Primera vereda de la semilla y los chunks de alrededor.
fn village_world(wg: &WorldGen) -> (W, villages::VillagePlan) {
    let plan = (0i32..30)
        .flat_map(|r| (-r..=r).flat_map(move |x| (-r..=r).map(move |z| (x, z))))
        .find_map(|c| villages::plan(wg, c))
        .expect("una vereda");
    let c = plan.houses[0].origin.chunk();
    let mut w = HashMap::new();
    for dz in -5..=5 {
        for dx in -5..=5 {
            let p = ChunkPos::new(c.x + dx, c.z + dz);
            w.insert(p, wg.generate(p));
        }
    }
    (w, plan)
}

fn surface(w: &W, x: i32, z: i32) -> DVec3 {
    let b = BlockPos::new(x, 0, z);
    let col = w.column(b.chunk()).unwrap();
    let l = b.local();
    DVec3::new(
        x as f64 + 0.5,
        col.height(l.x, l.z) as f64 + 1.0,
        z as f64 + 0.5,
    )
}

fn day(_: BlockPos) -> u8 {
    15
}
fn dark(_: BlockPos) -> u8 {
    0
}

struct Game<'a> {
    w: &'a W,
    wg: &'a WorldGen,
    fires: Fires,
}

impl Game<'_> {
    fn run(
        &self,
        m: &mut Mobs,
        me: &PlayerView,
        night: f32,
        light: &dyn Fn(BlockPos) -> u8,
        secs: f32,
    ) -> Vec<MobEvent> {
        let wg = self.wg;
        let biome = move |x: i32, z: i32| wg.biome_at(x, z).key();
        let players = [me.clone()];
        let c = TickCtx {
            w: self.w,
            players: &players,
            night,
            sky: Sky::Clear,
            dt: 0.05,
            light_at: light,
            biome_at: &biome,
            fires: &self.fires,
        };
        let mut ev = Vec::new();
        for _ in 0..(secs / 0.05) as usize {
            ev.extend(m.tick(&c));
        }
        ev
    }
}

#[test]
fn partida_etapa3() {
    let wg = WorldGen::new(SEED);
    let (w, plan) = village_world(&wg);
    let h = &plan.houses[0];
    let feet = surface(
        &w,
        h.origin.x + h.size.0 as i32 / 2,
        h.origin.z + h.size.1 as i32 + 2,
    );
    let mut me = PlayerView {
        id: 0,
        feet,
        mode: GameMode::Survival,
        held: None,
        alive: true,
    };
    let g = Game {
        w: &w,
        wg: &wg,
        fires: Fires::new(SEED),
    };
    let cow = mob_by_key("paramo_cow").unwrap();

    // De día aparecen pacíficas cerca.
    let mut wild = Mobs::new(SEED);
    g.run(&mut wild, &me, 0.0, &day, 30.0);
    assert!(
        wild.list
            .iter()
            .any(|m| m.def().category == Category::Passive),
        "sin animales de día"
    );

    // Dos vacas comen plátano y nace una cría.
    let mut farm = Mobs::new(SEED ^ 1);
    let a = farm.spawn(cow, feet + DVec3::new(2.0, 0.0, 0.0), false);
    let b = farm.spawn(cow, feet + DVec3::new(3.5, 0.0, 0.0), false);
    let platano = item_by_key("platano").unwrap();
    assert!(farm.feed(a, platano) && farm.feed(b, platano));
    let calm = PlayerView {
        alive: false,
        ..me.clone()
    };
    let ev = g.run(&mut farm, &calm, 0.0, &day, 20.0);
    assert!(
        ev.iter().any(|e| matches!(e, MobEvent::Born { .. })),
        "sin cría"
    );
    assert_eq!(farm.list.iter().filter(|m| m.kind == cow).count(), 3);

    // Con el machete se mata otra vaca y su carne se asa en el horno.
    let machete = item_by_key("machete_iron").unwrap();
    let mut meat = Vec::new();
    let mut hunt = Mobs::new(SEED ^ 2);
    let target = hunt.spawn(cow, feet + DVec3::new(1.0, 0.0, 0.0), false);
    for _ in 0..20 {
        if let Some(m) = hunt.get_mut(target) {
            m.hurt_t = 0.0;
        }
        for e in hunt.hit(target, attack_damage(Some(machete)), feet, 0) {
            if let MobEvent::Died { drops, .. } = e {
                meat = drops;
            }
        }
    }
    let raw = item_by_key("beef_raw").unwrap();
    let n = meat
        .iter()
        .filter(|s| s.item == raw)
        .map(|s| s.count)
        .sum::<u16>();
    assert!(n >= 1, "la vaca no soltó carne");
    let mut oven = Furnace {
        input: Some(ItemStack::new(raw, n)),
        fuel: Some(ItemStack::new(item_by_key("coal").unwrap(), 2)),
        ..Default::default()
    };
    for _ in 0..40 {
        oven.tick(1.0);
    }
    let (out, _) = oven.take_output();
    assert_eq!(out.unwrap().item, item_by_key("beef_cooked").unwrap());

    // De noche aparece un hostil y ataca.
    let mut night = Mobs::new(SEED ^ 3);
    let mut vitals = Vitals::default();
    let mut attacked = false;
    for _ in 0..60 {
        for e in g.run(&mut night, &me, 1.0, &dark, 1.0) {
            if let MobEvent::AttackPlayer { damage, .. } = e {
                vitals.damage(damage, me.mode);
                attacked = true;
            }
        }
        // El jugador se acerca a la hostil más cercana.
        if let Some(h) = night
            .list
            .iter()
            .find(|m| m.def().category == Category::Hostile)
        {
            me.feet = h.pos + DVec3::new(1.0, 0.0, 0.0);
        }
        if attacked {
            break;
        }
    }
    assert!(attacked, "ninguna hostil atacó de noche");
    assert!(vitals.health < 20.0);

    // Tormenta: cae un rayo y prende fuego sobre un árbol.
    let mut weather = Weather::new(SEED);
    weather.set(Sky::Storm);
    let mut struck = false;
    for _ in 0..(120 * 20) {
        if weather.tick(0.05) {
            struck = true;
            break;
        }
    }
    assert!(struck, "la tormenta no lanzó rayos");
    let tree_top = w
        .values()
        .flat_map(|c| {
            let o = c.pos.origin();
            (0..16).flat_map(move |x| (0..16).map(move |z| (o.x + x, o.z + z)))
        })
        .find_map(|(x, z)| {
            // Primer bloque desde arriba: si es copa o tronco, el aire de encima.
            let y = (40..250)
                .rev()
                .find(|y| w.block_at(BlockPos::new(x, *y, z)) != Some(AIR))?;
            let top = w.block_at(BlockPos::new(x, y, z));
            (top == Some(LEAVES) || top == Some(LOG)).then_some(BlockPos::new(x, y + 1, z))
        })
        .expect("un árbol");
    let mut fires = Fires::new(SEED);
    assert_eq!(w.block_at(tree_top), Some(AIR));
    assert!(
        fires.ignite(&w, tree_top).is_some(),
        "el rayo no prendió el árbol"
    );

    // La vereda tiene un baúl con botín.
    let chest_pos = plan.houses.iter().find_map(|h| h.chest).unwrap();
    assert!(wg.is_village_chest(chest_pos));
    let mut be = BlockEntities::default();
    let e = be
        .open_or_loot(chest_pos, |p| wg.is_village_chest(p), SEED)
        .clone();
    let BlockEntity::Chest(chest) = e else {
        panic!("no es baúl")
    };
    assert!(!chest.slots.is_empty());

    // Guardar y cargar conserva las vacas.
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("region")).unwrap();
    save_all_extras(d.path(), &be, &GroundItems::default(), &farm).unwrap();
    let r = survivalforest_sim::persist::region_of(BlockPos::new(feet.x as i32, 0, feet.z as i32));
    let mut back = Vec::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            back.extend(try_load_extras(d.path(), (r.0 + dx, r.1 + dz)).unwrap().2);
        }
    }
    assert_eq!(back.iter().filter(|m| m.kind == cow).count(), 3);
}

//! Especies de criaturas (`data/mobs.ron`): vida, movimiento, comportamiento, aparición,
//! botín, cuerpo de bloques y sonido. Las reglas que las mueven están en `survivalforest-sim`.

use crate::item::Drop;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Claves de los biomas, en el orden de `Biome::ALL` de `survivalforest-world` (una prueba
/// de ese crate comprueba que coinciden).
pub const BIOME_KEYS: [&str; 11] = [
    "coffee_mountain",
    "paramo",
    "rainforest",
    "bamboo_valley",
    "savanna",
    "red_desert",
    "snow_peak",
    "coast",
    "ocean",
    "mangrove",
    "cloud_forest",
];

/// Especie. Se guarda por su clave, como los objetos.
#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, PartialOrd, Ord)]
pub struct MobKind(pub u16);

impl Serialize for MobKind {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&mob_kind(*self).key)
    }
}

impl<'de> Deserialize<'de> for MobKind {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let k = String::deserialize(d)?;
        mob_by_key(&k).ok_or_else(|| serde::de::Error::custom(format!("criatura desconocida: {k}")))
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Deserialize)]
pub enum Category {
    Passive,
    Neutral,
    Hostile,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Deserialize)]
pub enum Movement {
    Walk,
    Fly,
    Swim,
    Climb,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug, Deserialize)]
pub enum When {
    Day,
    Night,
    Always,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Attack {
    pub damage: f32,
    pub reach: f32,
    pub cooldown: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Spawn {
    /// Claves de bioma (`BIOME_KEYS`). Vacío: cualquiera.
    pub biomes: Vec<String>,
    pub when: When,
    #[serde(default)]
    pub max_light: Option<u8>,
    #[serde(default)]
    pub underground: bool,
    /// Solo junto a este bloque (por clave), por ejemplo las abejas junto a la colmena.
    #[serde(default)]
    pub near_block: Option<String>,
    pub group: (u8, u8),
    pub weight: f32,
}

/// Cómo se mueve una parte del cuerpo al animar.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Deserialize)]
pub enum Joint {
    Fixed,
    Head,
    LegFront,
    LegBack,
    Wing,
    Tail,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BodyPart {
    pub name: String,
    /// Ancho (x), alto (y) y largo (z) en bloques.
    pub size: [f32; 3],
    /// Centro de la parte respecto a los pies, mirando hacia +z.
    pub offset: [f32; 3],
    pub color: [u8; 3],
    pub joint: Joint,
}

/// Rasgo pintado sobre una parte.
#[derive(Copy, Clone, Eq, PartialEq, Debug, Deserialize)]
pub enum MarkKind {
    Eyes,
    GlowEyes,
    Spots,
    Stripes,
    Glasses,
    Beak,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Mark {
    pub part: String,
    pub kind: MarkKind,
    pub color: [u8; 3],
}

/// Llamada sintetizada: forma de onda y tono base en Hz.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Call {
    pub wave: String,
    pub pitch: f32,
    pub secs: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MobDef {
    #[serde(skip_deserializing, default = "zero_kind")]
    pub kind: MobKind,
    pub key: String,
    pub name_es: String,
    pub category: Category,
    pub health: f32,
    pub speed: f32,
    pub run_speed: f32,
    /// Caja de colisión: ancho, alto y largo.
    pub size: [f32; 3],
    pub eye: f32,
    pub movement: Movement,
    pub sight: f32,
    #[serde(default)]
    pub attack: Option<Attack>,
    /// Comida que la tienta y con la que se cría (claves de objeto).
    #[serde(default)]
    pub food: Vec<String>,
    #[serde(default)]
    pub breeds: bool,
    pub spawn: Spawn,
    #[serde(default)]
    pub drops: Vec<Drop>,
    pub xp: f32,
    pub body: Vec<BodyPart>,
    #[serde(default)]
    pub marks: Vec<Mark>,
    pub call: Call,
    /// Cada cuántos segundos (de media) suena su llamada.
    pub call_every: f32,
}

fn zero_kind() -> MobKind {
    MobKind(0)
}

struct Registry {
    defs: Vec<MobDef>,
    by_key: HashMap<String, MobKind>,
}

fn registry() -> &'static Registry {
    static R: OnceLock<Registry> = OnceLock::new();
    R.get_or_init(|| {
        let mut defs: Vec<MobDef> = ron::from_str(include_str!("../data/mobs.ron"))
            .unwrap_or_else(|e| panic!("data/mobs.ron: {e}"));
        for (i, d) in defs.iter_mut().enumerate() {
            d.kind = MobKind(i as u16);
        }
        let by_key = defs.iter().map(|d| (d.key.clone(), d.kind)).collect();
        Registry { defs, by_key }
    })
}

pub fn mob_kinds() -> &'static [MobDef] {
    &registry().defs
}

pub fn mob_kind(k: MobKind) -> &'static MobDef {
    &registry().defs[k.0 as usize]
}

pub fn mob_by_key(key: &str) -> Option<MobKind> {
    registry().by_key.get(key).copied()
}

impl MobKind {
    pub fn def(self) -> &'static MobDef {
        mob_kind(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::by_key;
    use crate::item::item_by_key;

    const ALL: [(&str, Category); 12] = [
        ("paramo_cow", Category::Passive),
        ("hen", Category::Passive),
        ("goat", Category::Passive),
        ("macaw", Category::Passive),
        ("turtle", Category::Passive),
        ("spectacled_bear", Category::Neutral),
        ("jaguar", Category::Neutral),
        ("bees", Category::Neutral),
        ("ghost", Category::Hostile),
        ("wendigo", Category::Hostile),
        ("espanto", Category::Hostile),
        ("giant_spider", Category::Hostile),
    ];

    #[test]
    fn twelve_species_from_the_owner_list() {
        assert_eq!(mob_kinds().len(), 12);
        for (k, _) in ALL {
            assert!(mob_by_key(k).is_some(), "{k}");
        }
    }

    #[test]
    fn categories_match_design() {
        for (k, c) in ALL {
            assert_eq!(mob_by_key(k).unwrap().def().category, c, "{k}");
        }
    }

    #[test]
    fn drops_and_food_resolve_to_items() {
        for d in mob_kinds() {
            for dr in &d.drops {
                assert!(item_by_key(&dr.item).is_some(), "{}: {}", d.key, dr.item);
                assert!(dr.min <= dr.max && (0.0..=1.0).contains(&dr.chance));
            }
            for f in &d.food {
                assert!(item_by_key(f).is_some(), "{}: {f}", d.key);
            }
            if d.breeds {
                assert!(!d.food.is_empty(), "{} se cría sin comida", d.key);
            }
        }
    }

    #[test]
    fn spawn_biomes_and_blocks_exist() {
        for d in mob_kinds() {
            for b in &d.spawn.biomes {
                assert!(BIOME_KEYS.contains(&b.as_str()), "{}: {b}", d.key);
            }
            if let Some(b) = &d.spawn.near_block {
                assert!(by_key(b).is_some(), "{}: {b}", d.key);
            }
            assert!(d.spawn.group.0 >= 1 && d.spawn.group.0 <= d.spawn.group.1);
        }
    }

    #[test]
    fn no_minecraft_names() {
        for d in mob_kinds() {
            for bad in [
                "creeper",
                "zombie",
                "zombi",
                "enderman",
                "skeleton",
                "esqueleto",
            ] {
                assert!(!d.key.contains(bad), "{}", d.key);
                assert!(!d.name_es.to_lowercase().contains(bad), "{}", d.name_es);
            }
        }
    }

    #[test]
    fn bodies_have_a_head_and_legs_or_wings() {
        for d in mob_kinds() {
            assert!(
                d.body.iter().any(|p| p.joint == Joint::Head),
                "{} sin cabeza",
                d.key
            );
            let limbs = d
                .body
                .iter()
                .any(|p| matches!(p.joint, Joint::LegFront | Joint::Wing));
            assert!(limbs || d.key == "ghost", "{} sin patas ni alas", d.key);
            for m in &d.marks {
                assert!(
                    d.body.iter().any(|p| p.name == m.part),
                    "{}: rasgo en {}",
                    d.key,
                    m.part
                );
            }
        }
    }

    #[test]
    fn hostiles_attack_and_neutrals_can() {
        for d in mob_kinds() {
            match d.category {
                Category::Hostile | Category::Neutral => {
                    assert!(d.attack.is_some(), "{} sin ataque", d.key)
                }
                Category::Passive => assert!(d.attack.is_none(), "{} ataca", d.key),
            }
        }
    }

    #[test]
    fn kind_serializes_as_key() {
        let k = mob_by_key("hen").unwrap();
        let t = ron::to_string(&k).unwrap();
        assert_eq!(t, "\"hen\"");
        assert_eq!(ron::from_str::<MobKind>(&t).unwrap(), k);
    }
}

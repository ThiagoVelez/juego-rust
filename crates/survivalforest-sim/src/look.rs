//! Panel «qué estoy mirando»: textos para un bloque o una criatura.

use crate::inventory::ItemStack;
use crate::mining::tool_ok;
use crate::mobs::Mob;
use survivalforest_core::GameMode;
use survivalforest_core::block::{BlockId, block};
use survivalforest_core::item::{ToolClass, block_rules};
use survivalforest_core::mob::Category;

/// Mod de origen de todo lo que trae el juego base.
pub const ORIGIN: &str = "SurvivalForest";

/// Lo que dibuja el panel: título, líneas (la marca dice si va en rojo) y una barra.
#[derive(Clone, Debug, PartialEq)]
pub struct LookInfo {
    pub title: String,
    pub lines: Vec<(String, bool)>,
    /// Valor actual y máximo (vida de la criatura o lo que le queda al bloque).
    pub bar: Option<(f32, f32)>,
    pub origin: &'static str,
}

fn class_es(c: ToolClass) -> &'static str {
    match c {
        ToolClass::Pickaxe => "Pico",
        ToolClass::Axe => "Hacha",
        ToolClass::Shovel => "Pala",
        ToolClass::Machete => "Machete",
    }
}

fn tier_es(t: u8) -> &'static str {
    match t {
        0 | 1 => "madera",
        2 => "piedra",
        3 => "cobre",
        _ => "hierro",
    }
}

/// Bloque: con qué se rompe y, mientras se pica, lo que le falta (`progress` de 0 a 1).
pub fn describe_block(
    b: BlockId,
    held: Option<&ItemStack>,
    mode: GameMode,
    progress: Option<f32>,
) -> LookInfo {
    let def = block(b);
    let r = block_rules(b);
    let mut lines = Vec::new();
    if !def.breakable {
        lines.push(("No se puede romper".to_string(), false));
    } else {
        match r.tool {
            Some(c) if r.min_tier > 0 => {
                let ok = mode == GameMode::Creative || tool_ok(b, held);
                lines.push((
                    format!(
                        "Se rompe con: {} ({} o mejor)",
                        class_es(c),
                        tier_es(r.min_tier)
                    ),
                    !ok,
                ));
            }
            Some(c) if r.needs_tool_to_drop => {
                let ok = mode == GameMode::Creative || tool_ok(b, held);
                lines.push((format!("Se rompe con: {}", class_es(c)), !ok));
            }
            Some(c) => {
                lines.push(("Se rompe con la mano".to_string(), false));
                lines.push((format!("Más rápido con: {}", class_es(c)), false));
            }
            None => lines.push(("Se rompe con la mano".to_string(), false)),
        }
    }
    LookInfo {
        title: def.name_es.to_string(),
        lines,
        bar: progress
            .filter(|_| mode == GameMode::Survival)
            .map(|p| (1.0 - p.clamp(0.0, 1.0), 1.0)),
        origin: ORIGIN,
    }
}

/// Criatura: nombre, vida y categoría.
pub fn describe_mob(m: &Mob) -> LookInfo {
    let d = m.def();
    let cat = match d.category {
        Category::Passive => "Pacífica",
        Category::Neutral => "Neutral",
        Category::Hostile => "Hostil",
    };
    let title = if m.baby() {
        format!("{} (cría)", d.name_es)
    } else {
        d.name_es.to_string()
    };
    LookInfo {
        title,
        lines: vec![(cat.to_string(), false)],
        bar: Some((m.health.max(0.0), d.health)),
        origin: ORIGIN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use survivalforest_core::block::by_key;
    use survivalforest_core::item::item_by_key;
    use survivalforest_core::mob::mob_by_key;

    fn b(k: &str) -> BlockId {
        by_key(k).unwrap()
    }

    #[test]
    fn stone_needs_pickaxe() {
        let i = describe_block(b("stone"), None, GameMode::Survival, None);
        assert_eq!(i.title, "Piedra");
        assert!(
            i.lines
                .contains(&("Se rompe con: Pico (madera o mejor)".into(), true)),
            "{:?}",
            i.lines
        );
        let pick = ItemStack::new(item_by_key("pick_wood").unwrap(), 1);
        let i = describe_block(b("stone"), Some(&pick), GameMode::Survival, None);
        assert!(
            i.lines
                .contains(&("Se rompe con: Pico (madera o mejor)".into(), false))
        );
        assert_eq!(i.origin, ORIGIN);
    }

    #[test]
    fn dirt_by_hand() {
        let i = describe_block(b("red_soil"), None, GameMode::Survival, None);
        assert!(i.lines.iter().any(|(l, _)| l == "Se rompe con la mano"));
    }

    #[test]
    fn bedrock_unbreakable() {
        let i = describe_block(b("bedrock_floor"), None, GameMode::Survival, None);
        assert_eq!(i.lines, vec![("No se puede romper".to_string(), false)]);
    }

    #[test]
    fn mining_progress_is_a_bar() {
        let i = describe_block(b("stone"), None, GameMode::Survival, Some(0.25));
        assert_eq!(i.bar, Some((0.75, 1.0)));
    }

    #[test]
    fn mob_shows_health() {
        let mut mobs = crate::mobs::Mobs::new(1);
        let id = mobs.spawn(mob_by_key("jaguar").unwrap(), DVec3::ZERO, false);
        let m = mobs.get_mut(id).unwrap();
        m.health -= 2.0;
        let i = describe_mob(m);
        assert_eq!(i.title, "Jaguar");
        assert_eq!(i.bar, Some((m.health, m.def().health)));
        assert!(i.lines.iter().any(|(l, _)| l == "Neutral"));
    }
}

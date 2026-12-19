//! Categorías de los objetos para la lista del modo creativo (pestañas).
//! Por defecto: herramienta → Herramientas, comida → Comida, bloque → Construcción y el resto
//! → Materiales. Las excepciones están en `data/categories.ron`.

use crate::item::{ItemId, item, items};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Serialize, Deserialize, PartialOrd, Ord)]
pub enum ItemCategory {
    Construction,
    Nature,
    Utility,
    Tools,
    Food,
    Materials,
}

impl ItemCategory {
    pub const ALL: [ItemCategory; 6] = [
        ItemCategory::Construction,
        ItemCategory::Nature,
        ItemCategory::Utility,
        ItemCategory::Tools,
        ItemCategory::Food,
        ItemCategory::Materials,
    ];

    pub fn name_es(self) -> &'static str {
        match self {
            ItemCategory::Construction => "Construcción",
            ItemCategory::Nature => "Naturaleza",
            ItemCategory::Utility => "Útiles",
            ItemCategory::Tools => "Herramientas",
            ItemCategory::Food => "Comida",
            ItemCategory::Materials => "Materiales",
        }
    }

    /// Objeto cuyo icono representa la pestaña.
    pub fn icon_key(self) -> &'static str {
        match self {
            ItemCategory::Construction => "bricks",
            ItemCategory::Nature => "grass",
            ItemCategory::Utility => "crafting_table",
            ItemCategory::Tools => "pick_iron",
            ItemCategory::Food => "platano",
            ItemCategory::Materials => "iron_ingot",
        }
    }
}

fn overrides() -> &'static HashMap<String, ItemCategory> {
    static O: OnceLock<HashMap<String, ItemCategory>> = OnceLock::new();
    O.get_or_init(|| {
        crate::modding::mark_built();
        let mut o: HashMap<String, ItemCategory> =
            ron::from_str(include_str!("../data/categories.ron"))
                .unwrap_or_else(|e| panic!("data/categories.ron: {e}"));
        for m in crate::modding::active_mods() {
            o.extend(m.categories.iter().map(|(k, v)| (k.clone(), *v)));
        }
        o
    })
}

pub fn category(id: ItemId) -> ItemCategory {
    let it = item(id);
    if let Some(c) = overrides().get(&it.key) {
        return *c;
    }
    if it.tool.is_some() {
        ItemCategory::Tools
    } else if it.food.is_some() {
        ItemCategory::Food
    } else if it.places.is_some() {
        ItemCategory::Construction
    } else {
        ItemCategory::Materials
    }
}

/// Objetos de una categoría, en el orden del registro.
pub fn items_in(c: ItemCategory) -> Vec<ItemId> {
    items()
        .iter()
        .filter(|i| category(i.id) == c)
        .map(|i| i.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{item_by_key, items};

    fn cat(k: &str) -> ItemCategory {
        category(item_by_key(k).unwrap_or_else(|| panic!("{k}")))
    }

    #[test]
    fn known_items_land_in_expected_tabs() {
        assert_eq!(cat("log"), ItemCategory::Nature);
        assert_eq!(cat("grass"), ItemCategory::Nature);
        assert_eq!(cat("iron_ore"), ItemCategory::Nature);
        assert_eq!(cat("planks"), ItemCategory::Construction);
        assert_eq!(cat("bricks"), ItemCategory::Construction);
        assert_eq!(cat("crafting_table"), ItemCategory::Utility);
        assert_eq!(cat("torch"), ItemCategory::Utility);
        assert_eq!(cat("pick_wood"), ItemCategory::Tools);
        assert_eq!(cat("machete_iron"), ItemCategory::Tools);
        assert_eq!(cat("beef_cooked"), ItemCategory::Food);
        assert_eq!(cat("platano"), ItemCategory::Food);
        assert_eq!(cat("iron_ingot"), ItemCategory::Materials);
        assert_eq!(cat("stick"), ItemCategory::Materials);
    }

    #[test]
    fn every_item_in_exactly_one_tab_and_none_empty() {
        let total: usize = ItemCategory::ALL.iter().map(|c| items_in(*c).len()).sum();
        assert_eq!(total, items().len());
        for c in ItemCategory::ALL {
            assert!(!items_in(c).is_empty(), "{c:?} vacía");
            assert!(!c.name_es().is_empty());
            assert_eq!(cat(c.icon_key()), c, "el icono de {c:?} es de su pestaña");
        }
    }

    #[test]
    fn categories_file_only_names_real_items() {
        for k in overrides().keys() {
            assert!(
                item_by_key(k).is_some(),
                "data/categories.ron: {k} no existe"
            );
        }
    }
}

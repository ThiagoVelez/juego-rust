//! Libro de recetas: buscar objetos, ver cómo se hacen y para qué sirven.

use survivalforest_core::item::{ItemId, item, items};
use survivalforest_core::recipe::{Recipe, SmeltRecipe, recipes, smelt_recipes};

/// Una receta de crafteo o de horno.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Craft(&'static Recipe),
    Smelt(&'static SmeltRecipe),
}

/// Minúsculas y sin tildes, para buscar.
pub fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Objetos cuyo nombre contiene el texto (vacío: todos), en el orden de la lista.
pub fn search(q: &str) -> Vec<ItemId> {
    let q = fold(q.trim());
    let mut found: Vec<ItemId> = items()
        .iter()
        .filter(|d| q.is_empty() || fold(&d.name_es).contains(&q))
        .map(|d| d.id)
        .collect();
    // Agrupados por pestaña, como la lista creativa (orden estable dentro de cada una).
    found.sort_by_key(|i| survivalforest_core::category::category(*i));
    found
}

/// Cómo se hace un objeto: recetas de crafteo y de horno que lo dan.
pub fn recipes_for(it: ItemId) -> Vec<Source> {
    let key = item(it).key.as_str();
    let craft = recipes()
        .iter()
        .filter(|r| r.output.0 == key)
        .map(Source::Craft);
    let smelt = smelt_recipes()
        .iter()
        .filter(|r| r.output == key)
        .map(Source::Smelt);
    craft.chain(smelt).collect()
}

/// Recetas en que el objeto es ingrediente (cada receta una sola vez).
pub fn uses_of(it: ItemId) -> Vec<Source> {
    let key = item(it).key.as_str();
    let craft = recipes()
        .iter()
        .filter(|r| r.ingredients().contains(&key))
        .map(Source::Craft);
    let smelt = smelt_recipes()
        .iter()
        .filter(|r| r.input == key)
        .map(Source::Smelt);
    craft.chain(smelt).collect()
}

pub fn is_fuel(it: ItemId) -> bool {
    item(it).fuel_smelts.is_some()
}

/// Dónde se hace: la rejilla de 2×2 del inventario, la mesa o el horno.
pub fn station(s: &Source) -> &'static str {
    match s {
        Source::Smelt(_) => "Horno",
        Source::Craft(r) => {
            let (w, h) = r.size();
            if w <= 2 && h <= 2 {
                "Inventario"
            } else {
                "Mesa de trabajo"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn search_lists_items_grouped_by_category() {
        use survivalforest_core::category::category;
        let all = search("");
        let cats: Vec<_> = all.iter().map(|i| category(*i)).collect();
        assert!(
            cats.windows(2).all(|w| w[0] <= w[1]),
            "agrupados por pestaña"
        );
        assert_eq!(all.len(), survivalforest_core::item::items().len());
    }

    use super::*;
    use survivalforest_core::item::item_by_key;

    fn i(k: &str) -> ItemId {
        item_by_key(k).unwrap()
    }

    #[test]
    fn fold_strips_accents() {
        assert_eq!(fold("Plátano ASADO"), "platano asado");
        assert_eq!(fold("Árbol Ñandú"), "arbol nandu");
    }

    #[test]
    fn search_ignores_accents() {
        let r = search("platano");
        assert!(r.contains(&i("platano")) && r.contains(&i("platano_asado")));
        assert!(!r.contains(&i("stick")));
        assert_eq!(search("").len(), survivalforest_core::item::items().len());
    }

    #[test]
    fn recipes_for_planks_is_craft() {
        let r = recipes_for(i("planks"));
        assert!(
            r.iter()
                .any(|s| matches!(s, Source::Craft(c) if c.id == "planks"))
        );
    }

    #[test]
    fn recipes_for_iron_ingot_is_smelt() {
        let r = recipes_for(i("iron_ingot"));
        assert!(r.iter().any(|s| matches!(s, Source::Smelt(_))));
    }

    #[test]
    fn uses_of_stick_includes_pick() {
        let u = uses_of(i("stick"));
        assert!(
            u.iter()
                .any(|s| matches!(s, Source::Craft(c) if c.output.0 == "pick_wood"))
        );
        // Sin repetir una receta por llevar el ingrediente varias veces.
        let n = u
            .iter()
            .filter(|s| matches!(s, Source::Craft(c) if c.output.0 == "pick_wood"))
            .count();
        assert_eq!(n, 1);
    }

    #[test]
    fn coal_is_fuel() {
        assert!(is_fuel(i("coal")));
        assert!(!is_fuel(i("iron_ingot")));
    }

    #[test]
    fn station_by_size() {
        let planks = recipes_for(i("planks"))[0];
        assert_eq!(station(&planks), "Inventario");
        let pick = recipes_for(i("pick_wood"))[0];
        assert_eq!(station(&pick), "Mesa de trabajo");
        let ingot = recipes_for(i("iron_ingot"))[0];
        assert_eq!(station(&ingot), "Horno");
    }
}

//! Instala el mod de ejemplo en un proceso propio (los registros se arman una sola vez).

use survivalforest_core::category::{ItemCategory, category};
use survivalforest_core::item::{core_item_keys, item, item_by_key, items};
use survivalforest_core::modding::{ModFiles, check_mods, fingerprint, install, parse_mod};
use survivalforest_core::recipe::{recipes, smelt_recipes};

#[test]
fn example_mod_joins_the_registries_after_the_game() {
    let m = parse_mod(&ModFiles {
        manifest: include_str!("../../../docs/mods/ejemplo/mod.ron"),
        items: Some(include_str!("../../../docs/mods/ejemplo/items.ron")),
        recipes: Some(include_str!("../../../docs/mods/ejemplo/recipes.ron")),
        categories: Some(include_str!("../../../docs/mods/ejemplo/categories.ron")),
    })
    .unwrap();
    let ok: Vec<_> = check_mods(vec![m])
        .into_iter()
        .filter_map(|(_, r)| r.ok())
        .collect();
    assert_eq!(ok.len(), 1);
    assert!(install(ok));
    let core = core_item_keys().len();
    let patacon = item_by_key("ejemplo:patacon").expect("objeto del mod");
    assert!(
        patacon.0 as usize >= core,
        "los del mod van después del juego"
    );
    assert_eq!(items().len(), core + 4);
    assert_eq!(item(patacon).name_es, "Patacón");
    assert_eq!(category(patacon), ItemCategory::Food);
    assert_eq!(
        category(item_by_key("ejemplo:masa").unwrap()),
        ItemCategory::Materials
    );
    assert_eq!(
        category(item_by_key("ejemplo:machete_oro").unwrap()),
        ItemCategory::Tools
    );
    assert!(recipes().iter().any(|r| r.id == "ejemplo:machete_oro"));
    assert!(smelt_recipes().iter().any(|s| s.output == "ejemplo:arepa"));
    assert_eq!(fingerprint(), vec!["ejemplo@1.0".to_string()]);
    assert!(!install(vec![]), "no se instala dos veces");
}

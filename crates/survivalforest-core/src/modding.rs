//! Mods de datos: objetos, recetas y pestañas que se añaden a los del juego al arrancar.
//! No ejecutan código. Ver `docs/mods/ejemplo/` y el diseño de la etapa 5.

use crate::category::ItemCategory;
use crate::item::ItemRon;
use crate::recipe::{Recipe, SmeltRecipe};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ModManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
}

impl ModManifest {
    /// «id@versión», lo que se compara en LAN y se guarda en los mundos.
    pub fn tag(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }
}

#[derive(Clone, Debug)]
pub struct ModData {
    pub manifest: ModManifest,
    pub items: Vec<ItemRon>,
    pub crafting: Vec<Recipe>,
    pub smelting: Vec<SmeltRecipe>,
    pub categories: HashMap<String, ItemCategory>,
}

/// Textos de los archivos de un mod (los que falten van en `None`).
#[derive(Default)]
pub struct ModFiles<'a> {
    pub manifest: &'a str,
    pub items: Option<&'a str>,
    pub recipes: Option<&'a str>,
    pub categories: Option<&'a str>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

#[derive(Deserialize, Default)]
struct RecipesFile {
    #[serde(default)]
    crafting: Vec<Recipe>,
    #[serde(default)]
    smelting: Vec<SmeltRecipe>,
}

/// RON con `Some(...)` opcional, como los datos del juego.
fn ron_lenient<T: serde::de::DeserializeOwned>(t: &str) -> Result<T, ron::error::SpannedError> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(t)
}

/// Lee y revisa los archivos de un mod (sin compararlo todavía con el juego).
pub fn parse_mod(f: &ModFiles) -> Result<ModData, String> {
    let manifest: ModManifest =
        ron_lenient(f.manifest).map_err(|e| format!("mod.ron no se entiende: {e}"))?;
    if !valid_id(&manifest.id) {
        return Err(format!(
            "mod.ron: el id «{}» debe tener solo minúsculas, cifras y _ (hasta 32)",
            manifest.id
        ));
    }
    let prefix = format!("{}:", manifest.id);
    let items: Vec<ItemRon> = match f.items {
        Some(t) => ron_lenient(t).map_err(|e| format!("items.ron no se entiende: {e}"))?,
        None => vec![],
    };
    let mut seen = std::collections::HashSet::new();
    for it in &items {
        let rest = it.key.strip_prefix(&prefix).unwrap_or("");
        if rest.is_empty() || !valid_id(rest) {
            return Err(format!(
                "items.ron: la clave «{}» debe ser «{prefix}nombre» (minúsculas, cifras y _)",
                it.key
            ));
        }
        if !seen.insert(it.key.as_str()) {
            return Err(format!("items.ron: la clave «{}» está repetida", it.key));
        }
        if it.name_es.as_deref().is_none_or(|n| n.trim().is_empty()) {
            return Err(format!("items.ron: «{}» no tiene name_es", it.key));
        }
    }
    let recipes: RecipesFile = match f.recipes {
        Some(t) => ron_lenient(t).map_err(|e| format!("recipes.ron no se entiende: {e}"))?,
        None => RecipesFile::default(),
    };
    let categories: HashMap<String, ItemCategory> = match f.categories {
        Some(t) => ron_lenient(t).map_err(|e| format!("categories.ron no se entiende: {e}"))?,
        None => HashMap::new(),
    };
    for k in categories.keys() {
        if !seen.contains(k.as_str()) {
            return Err(format!("categories.ron: «{k}» no es un objeto de este mod"));
        }
    }
    Ok(ModData {
        manifest,
        items,
        crafting: recipes.crafting,
        smelting: recipes.smelting,
        categories,
    })
}

/// Comprueba un grupo de mods contra el juego: ids repetidos y recetas con objetos que no
/// existen. Devuelve, en el mismo orden, el mod listo o el motivo por el que no se carga.
pub fn check_mods(mods: Vec<ModData>) -> Vec<(ModManifest, Result<ModData, String>)> {
    let core = crate::item::core_item_keys();
    let mut ids = std::collections::HashSet::new();
    mods.into_iter()
        .map(|m| {
            let man = m.manifest.clone();
            if !ids.insert(m.manifest.id.clone()) {
                return (
                    man,
                    Err(format!("ya hay otro mod con el id «{}»", m.manifest.id)),
                );
            }
            let own: std::collections::HashSet<&str> =
                m.items.iter().map(|i| i.key.as_str()).collect();
            let known = |k: &str| core.contains(k) || own.contains(k);
            for r in &m.crafting {
                for k in r.ingredients().into_iter().chain([r.output.0.as_str()]) {
                    if !known(k) {
                        return (
                            man,
                            Err(format!(
                                "recipes.ron: la receta «{}» usa «{k}», que no existe",
                                r.id
                            )),
                        );
                    }
                }
                if r.output.1 == 0 {
                    return (
                        man,
                        Err(format!("recipes.ron: la receta «{}» da 0 objetos", r.id)),
                    );
                }
            }
            for s in &m.smelting {
                for k in [s.input.as_str(), s.output.as_str()] {
                    if !known(k) {
                        return (
                            man,
                            Err(format!(
                                "recipes.ron: la fundición de «{}» usa «{k}», que no existe",
                                s.input
                            )),
                        );
                    }
                }
            }
            (man, Ok(m))
        })
        .collect()
}

static ACTIVE: OnceLock<Vec<ModData>> = OnceLock::new();
/// Se marca cuando se arma un registro (objetos, recetas o pestañas): después ya no se
/// pueden instalar mods.
pub(crate) static BUILT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn mark_built() {
    BUILT.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Instala los mods. Debe llamarse al arrancar, antes de usar objetos o recetas.
/// Devuelve `false` si ya había mods instalados o los registros ya estaban armados.
pub fn install(mods: Vec<ModData>) -> bool {
    if BUILT.load(std::sync::atomic::Ordering::SeqCst) {
        return false;
    }
    ACTIVE.set(mods).is_ok()
}

/// Mods instalados (vacío si no se instaló ninguno).
pub fn active_mods() -> &'static [ModData] {
    ACTIVE.get().map(|v| v.as_slice()).unwrap_or(&[])
}

/// «id@versión» de los mods instalados, ordenados.
pub fn fingerprint() -> Vec<String> {
    let mut v: Vec<String> = active_mods().iter().map(|m| m.manifest.tag()).collect();
    v.sort();
    v
}

/// Mods que pide un mundo o un anfitrión y que aquí faltan (o tienen otra versión).
pub fn missing(wanted: &[String], have: &[String]) -> Vec<String> {
    wanted
        .iter()
        .filter(|w| !have.contains(w))
        .cloned()
        .collect()
}

/// Ids de los mods que pide un mundo y que aquí no están activos (la versión no importa).
pub fn missing_ids(wanted: &[String], have: &[String]) -> Vec<String> {
    let id = |t: &String| t.split('@').next().unwrap_or("").to_string();
    let have: Vec<String> = have.iter().map(id).collect();
    wanted
        .iter()
        .map(id)
        .filter(|w| !have.contains(w))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EX_MOD: &str = include_str!("../../../docs/mods/ejemplo/mod.ron");
    const EX_ITEMS: &str = include_str!("../../../docs/mods/ejemplo/items.ron");
    const EX_RECIPES: &str = include_str!("../../../docs/mods/ejemplo/recipes.ron");
    const EX_CATS: &str = include_str!("../../../docs/mods/ejemplo/categories.ron");

    fn example() -> ModData {
        parse_mod(&ModFiles {
            manifest: EX_MOD,
            items: Some(EX_ITEMS),
            recipes: Some(EX_RECIPES),
            categories: Some(EX_CATS),
        })
        .expect("el ejemplo carga")
    }

    fn tiny(id: &str, items: &str) -> Result<ModData, String> {
        let m = format!("(id: \"{id}\", name: \"X\")");
        parse_mod(&ModFiles {
            manifest: &m,
            items: Some(items),
            ..Default::default()
        })
    }

    #[test]
    fn example_mod_parses_and_passes_checks() {
        let m = example();
        assert_eq!(m.manifest.id, "ejemplo");
        assert_eq!(m.manifest.tag(), "ejemplo@1.0");
        assert_eq!(m.items.len(), 4);
        assert_eq!(m.crafting.len(), 2);
        assert_eq!(m.smelting.len(), 2);
        let checked = check_mods(vec![m]);
        assert!(checked[0].1.is_ok(), "{:?}", checked[0].1.as_ref().err());
    }

    #[test]
    fn bad_ids_and_unprefixed_keys_are_rejected() {
        assert!(tiny("Mal Id", "[]").is_err());
        assert!(tiny("", "[]").is_err());
        let e = tiny("bueno", r#"[(key: "espada", name_es: "Espada")]"#).unwrap_err();
        assert!(e.contains("bueno:"), "explica el prefijo: {e}");
        let e = tiny("bueno", r#"[(key: "otro:espada", name_es: "Espada")]"#).unwrap_err();
        assert!(e.contains("bueno:"));
        let e = tiny(
            "bueno",
            r#"[(key: "bueno:a", name_es: "A"), (key: "bueno:a", name_es: "B")]"#,
        )
        .unwrap_err();
        assert!(e.contains("repetid"), "{e}");
        assert!(tiny("bueno", r#"[(key: "bueno:sin_nombre")]"#).is_err());
        let e = tiny("bueno", "[ esto no es ron").unwrap_err();
        assert!(e.contains("items.ron"), "dice qué archivo falla: {e}");
        assert!(
            parse_mod(&ModFiles {
                manifest: "(name: \"X\")",
                ..Default::default()
            })
            .is_err()
        );
    }

    #[test]
    fn categories_only_for_own_items() {
        let m = "(id: \"bueno\", name: \"X\")";
        let r = parse_mod(&ModFiles {
            manifest: m,
            items: Some(r#"[(key: "bueno:a", name_es: "A")]"#),
            categories: Some(r#"{ "stick": Tools }"#),
            ..Default::default()
        });
        assert!(r.unwrap_err().contains("stick"));
    }

    #[test]
    fn recipes_must_use_existing_items_and_ids_unique() {
        let m = "(id: \"bueno\", name: \"X\")";
        let bad = parse_mod(&ModFiles {
            manifest: m,
            items: Some(r#"[(key: "bueno:a", name_es: "A")]"#),
            recipes: Some(
                r#"(crafting: [(id: "bueno:a", kind: Shapeless(["no_existe"]), output: ("bueno:a", 1))], smelting: [])"#,
            ),
            ..Default::default()
        })
        .unwrap();
        let good = example();
        let dup = example();
        let out = check_mods(vec![bad, good, dup]);
        assert!(out[0].1.as_ref().unwrap_err().contains("no_existe"));
        assert!(out[1].1.is_ok());
        assert!(
            out[2].1.as_ref().unwrap_err().contains("ejemplo"),
            "id repetido"
        );
    }

    #[test]
    fn missing_ids_ignores_versions() {
        let have = vec!["a@2".to_string()];
        assert!(missing_ids(&["a@1".into()], &have).is_empty());
        assert_eq!(missing_ids(&["b@1".into()], &have), vec!["b"]);
    }

    #[test]
    fn missing_compares_tags() {
        let have = vec!["a@1".to_string(), "b@2".to_string()];
        assert!(missing(&["a@1".into()], &have).is_empty());
        assert_eq!(
            missing(&["a@2".into(), "c@1".into()], &have),
            vec!["a@2", "c@1"]
        );
        assert!(missing(&[], &have).is_empty());
    }
}

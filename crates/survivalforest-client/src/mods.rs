//! Carga de los mods de datos desde `<datos>/mods/<carpeta>/` al arrancar.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use survivalforest_core::modding::{ModData, ModFiles, check_mods, parse_mod};

#[derive(Clone, Debug, PartialEq)]
pub enum ModState {
    Active,
    Disabled,
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModStatus {
    pub folder: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub state: ModState,
}

/// Lo encontrado al arrancar: estado de cada carpeta y dónde están los iconos de cada mod.
#[derive(bevy::prelude::Resource, Clone, Debug, Default)]
pub struct ModList {
    pub mods: Vec<ModStatus>,
    pub dirs: HashMap<String, PathBuf>,
}

pub fn mods_dir() -> PathBuf {
    survivalforest_world::save::data_dir().join("mods")
}

/// Lee todas las carpetas de mods: devuelve los mods que se pueden instalar (revisados contra
/// el juego) y el estado de cada carpeta para la pantalla «Mods».
pub fn scan(dir: &Path, disabled: &[String]) -> (Vec<ModData>, ModList) {
    let mut folders: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
                .collect()
        })
        .unwrap_or_default();
    folders.sort();
    let read = |p: &Path, f: &str| std::fs::read_to_string(p.join(f)).ok();
    let mut list = ModList::default();
    let mut parsed: Vec<(usize, ModData, PathBuf)> = vec![];
    for (folder, path) in folders {
        let mut st = ModStatus {
            folder: folder.clone(),
            name: folder.clone(),
            version: String::new(),
            description: String::new(),
            state: ModState::Active,
        };
        match read(&path, "mod.ron") {
            None => st.state = ModState::Error("falta mod.ron".into()),
            Some(manifest) => {
                let (items, recipes, cats) = (
                    read(&path, "items.ron"),
                    read(&path, "recipes.ron"),
                    read(&path, "categories.ron"),
                );
                match parse_mod(&ModFiles {
                    manifest: &manifest,
                    items: items.as_deref(),
                    recipes: recipes.as_deref(),
                    categories: cats.as_deref(),
                }) {
                    Err(e) => st.state = ModState::Error(e),
                    Ok(m) => {
                        st.name = m.manifest.name.clone();
                        st.version = m.manifest.version.clone();
                        st.description = m.manifest.description.clone();
                        if disabled.contains(&folder) {
                            st.state = ModState::Disabled;
                        } else {
                            parsed.push((list.mods.len(), m, path.clone()));
                        }
                    }
                }
            }
        }
        list.mods.push(st);
    }
    let (idx, rest): (Vec<(usize, PathBuf)>, Vec<ModData>) =
        parsed.into_iter().map(|(i, m, p)| ((i, p), m)).unzip();
    let mut ready = vec![];
    for ((i, path), (_, r)) in idx.into_iter().zip(check_mods(rest)) {
        match r {
            Ok(m) => {
                list.dirs.insert(m.manifest.id.clone(), path);
                ready.push(m);
            }
            Err(e) => list.mods[i].state = ModState::Error(e),
        }
    }
    (ready, list)
}

impl ModList {
    /// PNG del icono de un objeto de mod (`id:nombre` → `<carpeta>/items/nombre.png`).
    pub fn icon_path(&self, key: &str) -> Option<PathBuf> {
        let (id, name) = key.split_once(':')?;
        Some(self.dirs.get(id)?.join("items").join(format!("{name}.png")))
    }
}

/// Crea la carpeta de mods y su `LEEME.txt` si aún no existe.
pub fn ensure_readme(dir: &Path) {
    let file = dir.join("LEEME.txt");
    if file.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(
        file,
        "Mods de SurvivalForest\n\
         ======================\n\n\
         Cada mod es una carpeta dentro de esta. Los mods son solo datos: no ejecutan programas.\n\n\
         - mod.ron: (id: \"mimod\", name: \"Mi mod\", version: \"1.0\", description: \"...\")\n\
         \x20 El id usa minúsculas, cifras y _.\n\
         - items.ron: objetos nuevos, con claves \"mimod:nombre\" (herramientas, comida, materiales).\n\
         - recipes.ron: (crafting: [...], smelting: [...]) con objetos del juego y del mod.\n\
         - categories.ron: pestaña de la lista creativa de cada objeto (opcional).\n\
         - items/nombre.png: icono de mimod:nombre (PNG de 32x32 o 16x16, opcional).\n\n\
         Hay un mod de ejemplo completo en docs/mods/ejemplo del código del juego.\n\
         Los mods se activan y desactivan en el menú principal > Mods y se aplican al reiniciar.\n\
         Un mundo guardado con un mod solo se abre si ese mod está activo.\n\
         En LAN, todos deben tener los mismos mods y versiones.\n",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(dir: &Path, name: &str, text: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
    }

    fn example(dir: &Path) {
        put(
            dir,
            "mod.ron",
            include_str!("../../../docs/mods/ejemplo/mod.ron"),
        );
        put(
            dir,
            "items.ron",
            include_str!("../../../docs/mods/ejemplo/items.ron"),
        );
        put(
            dir,
            "recipes.ron",
            include_str!("../../../docs/mods/ejemplo/recipes.ron"),
        );
        put(
            dir,
            "categories.ron",
            include_str!("../../../docs/mods/ejemplo/categories.ron"),
        );
    }

    #[test]
    fn scan_loads_good_reports_bad_and_skips_disabled() {
        let d = tempfile::tempdir().unwrap();
        example(&d.path().join("ejemplo"));
        put(
            &d.path().join("roto"),
            "mod.ron",
            "(id: \"roto\", name: \"Roto\")",
        );
        put(&d.path().join("roto"), "items.ron", "[ no es ron");
        std::fs::create_dir_all(d.path().join("vacio")).unwrap();
        put(
            &d.path().join("apagado"),
            "mod.ron",
            "(id: \"apagado\", name: \"Apagado\")",
        );
        std::fs::write(d.path().join("LEEME.txt"), "x").unwrap();

        let (data, list) = scan(d.path(), &["apagado".to_string()]);
        assert_eq!(data.len(), 1);
        assert_eq!(data[0].manifest.id, "ejemplo");
        let st = |f: &str| list.mods.iter().find(|m| m.folder == f).unwrap().clone();
        assert_eq!(list.mods.len(), 4);
        assert_eq!(st("ejemplo").state, ModState::Active);
        assert_eq!(st("ejemplo").name, "Mod de ejemplo");
        assert_eq!(st("apagado").state, ModState::Disabled);
        assert!(matches!(st("roto").state, ModState::Error(ref e) if e.contains("items.ron")));
        assert!(matches!(st("vacio").state, ModState::Error(ref e) if e.contains("mod.ron")));
        assert_eq!(
            list.icon_path("ejemplo:patacon"),
            Some(d.path().join("ejemplo").join("items").join("patacon.png"))
        );
        assert_eq!(list.icon_path("roto:x"), None);
        assert_eq!(list.icon_path("stick"), None);
        assert!(scan(&d.path().join("no-existe"), &[]).1.mods.is_empty());
    }

    #[test]
    fn readme_is_written_once() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("mods");
        ensure_readme(&dir);
        let t = std::fs::read_to_string(dir.join("LEEME.txt")).unwrap();
        assert!(t.contains("mod.ron") && t.contains("items.ron") && t.contains("recipes.ron"));
        std::fs::write(dir.join("LEEME.txt"), "mío").unwrap();
        ensure_readme(&dir);
        assert_eq!(
            std::fs::read_to_string(dir.join("LEEME.txt")).unwrap(),
            "mío"
        );
    }
}

//! TexturePacks: carpetas en `<datos>/texturepacks/` con `blocks/<textura>.png`,
//! `items/<clave>.png` y un `pack.ron` opcional `(name: "...", description: "...")`.
//! Lo que falta o no encaja (32×32, o 16×16 ampliado) usa la textura original.

use crate::textures::Tile;
use std::path::{Path, PathBuf};

/// Un paquete encontrado en la carpeta.
#[derive(Clone, Debug, PartialEq)]
pub struct PackInfo {
    pub folder: String,
    pub name: String,
    pub description: String,
}

pub fn packs_dir() -> PathBuf {
    survivalforest_world::save::data_dir().join("texturepacks")
}

#[derive(serde::Deserialize)]
struct PackRon {
    #[serde(default)]
    name: String,
    #[serde(default)]
    description: String,
}

/// Paquetes de la carpeta (subcarpetas), ordenados por nombre.
pub fn list_packs(dir: &Path) -> Vec<PackInfo> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut out: Vec<PackInfo> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let folder = e.file_name().to_str()?.to_string();
            let meta = std::fs::read_to_string(e.path().join("pack.ron"))
                .ok()
                .and_then(|t| ron::from_str::<PackRon>(&t).ok());
            let (name, description) = meta
                .map(|m| (m.name.trim().to_string(), m.description))
                .unwrap_or_default();
            Some(PackInfo {
                name: if name.is_empty() {
                    folder.clone()
                } else {
                    name
                },
                description,
                folder,
            })
        })
        .collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

/// Carpeta de un paquete dentro de `dir`, si existe. Rechaza nombres con rutas.
pub fn pack_path_in(dir: &Path, folder: Option<&str>) -> Option<PathBuf> {
    let f = folder?;
    if f.is_empty() || f.contains(['/', '\\']) || f == ".." || f == "." {
        return None;
    }
    let p = dir.join(f);
    p.is_dir().then_some(p)
}

/// Carpeta del paquete elegido en los ajustes.
pub fn pack_path(folder: Option<&str>) -> Option<PathBuf> {
    pack_path_in(&packs_dir(), folder)
}

/// Siguiente paquete al pulsar una flecha: la lista es Original (`None`) y luego los paquetes.
pub fn next_pack(current: Option<&str>, packs: &[PackInfo], step: i32) -> Option<String> {
    let n = packs.len() as i32 + 1;
    let at = current
        .and_then(|c| packs.iter().position(|p| p.folder == c))
        .map(|i| i as i32 + 1)
        .unwrap_or(0);
    let next = (at + step.signum()).rem_euclid(n);
    (next > 0).then(|| packs[next as usize - 1].folder.clone())
}

/// PNG de un paquete ajustado a 32×32; `None` si no existe o no encaja.
pub fn load_png_tile(path: &Path) -> Option<Tile> {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{CompressedImageFormats, Image, ImageSampler, ImageType};
    use bevy::render::render_resource::TextureFormat;
    let bytes = std::fs::read(path).ok()?;
    let img = Image::from_buffer(
        &bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::nearest(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .ok()?;
    let rgba = img.convert(TextureFormat::Rgba8UnormSrgb)?;
    if rgba.width() != rgba.height() {
        return None;
    }
    crate::textures::fit_tile(rgba.data.as_ref()?, rgba.width() as usize)
}

/// Texturas de bloques: las pintadas, luego `assets/textures/` y luego las del paquete.
pub fn tiles_for(pack: Option<&Path>) -> Vec<Tile> {
    use survivalforest_core::block::TILE_NAMES;
    let mut tiles = crate::textures::paint_tiles();
    for (i, t) in tiles.iter_mut().enumerate() {
        let file = format!("{}.png", TILE_NAMES[i]);
        let mut found = load_png_tile(&Path::new("assets/textures").join(&file));
        if let Some(p) = pack
            && let Some(px) = load_png_tile(&p.join("blocks").join(&file))
        {
            found = Some(px);
        }
        if let Some(px) = found {
            *t = px;
        }
    }
    tiles
}

/// Icono de un objeto dado por el paquete (`items/<clave>.png`).
pub fn item_override(pack: Option<&Path>, key: &str) -> Option<Tile> {
    load_png_tile(&pack?.join("items").join(format!("{key}.png")))
}

/// Crea la carpeta y su `LEEME.txt` si aún no existe (no pisa uno que el jugador cambió).
pub fn ensure_readme(dir: &Path) {
    let file = dir.join("LEEME.txt");
    if file.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(dir);
    let names = survivalforest_core::block::TILE_NAMES.join("\n  ");
    let text = format!(
        "Paquetes de texturas de SurvivalForest\n\
         ======================================\n\n\
         Cada paquete es una carpeta dentro de esta. Dentro puede tener:\n\n\
         - pack.ron (opcional): (name: \"Mi paquete\", description: \"Lo que cambia\")\n\
         - blocks/<textura>.png: texturas de bloques\n\
         - items/<clave>.png: iconos de objetos (por ejemplo items/stick.png)\n\n\
         Las imágenes son PNG de 32x32, o de 16x16 (se amplían sin suavizar).\n\
         Lo que falte usa la textura original. El paquete se elige en Ajustes > Texturas.\n\n\
         Nombres de las texturas de bloques:\n  {names}\n"
    );
    let _ = std::fs::write(file, text);
}

/// Aplica al momento el paquete elegido en Ajustes: bloques e iconos.
pub fn apply_texture_pack(
    settings: bevy::prelude::Res<crate::settings::Settings>,
    mut last: bevy::prelude::Local<Option<Option<String>>>,
    mats: Option<bevy::prelude::Res<crate::render::BlockMaterials>>,
    mut block_mats: bevy::prelude::ResMut<bevy::prelude::Assets<crate::render::BlockMaterial>>,
    mut images: bevy::prelude::ResMut<bevy::prelude::Assets<bevy::prelude::Image>>,
    icons: Option<bevy::prelude::ResMut<crate::hud::ItemIcons>>,
    mods: Option<bevy::prelude::Res<crate::mods::ModList>>,
) {
    let now = settings.texture_pack.clone();
    let Some(prev) = last.replace(now.clone()) else {
        return;
    };
    if prev == now {
        return;
    }
    let pack = pack_path(now.as_deref());
    if let Some(m) = mats {
        if let Some(mut img) = images.get_mut(&m.tiles) {
            *img = crate::render::tiles_image(pack.as_deref());
        }
        for h in [&m.opaque, &m.cutout, &m.water] {
            let _ = block_mats.get_mut(h);
        }
    }
    if let Some(mut icons) = icons {
        icons.0 = crate::hud::item_icon_map(&mut images, pack.as_deref(), mods.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::textures::{T, paint_tiles};
    use survivalforest_core::block::TILE_NAMES;

    fn write_png(path: &Path, size: u32, rgba: [u8; 4]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let f = std::fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), size, size);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        let data: Vec<u8> = (0..size * size).flat_map(|_| rgba).collect();
        w.write_image_data(&data).unwrap();
    }

    fn info(folder: &str) -> PackInfo {
        PackInfo {
            folder: folder.into(),
            name: folder.into(),
            description: String::new(),
        }
    }

    #[test]
    fn list_packs_reads_name_or_uses_folder() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("zeta")).unwrap();
        std::fs::create_dir_all(d.path().join("alfa")).unwrap();
        std::fs::write(
            d.path().join("zeta/pack.ron"),
            r#"(name: "Bonito", description: "Colores pastel")"#,
        )
        .unwrap();
        std::fs::write(d.path().join("LEEME.txt"), "no es un paquete").unwrap();
        let p = list_packs(d.path());
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].folder, "alfa");
        assert_eq!(p[0].name, "alfa");
        assert_eq!(p[1].name, "Bonito");
        assert_eq!(p[1].description, "Colores pastel");
        assert!(list_packs(&d.path().join("no-existe")).is_empty());
    }

    #[test]
    fn pack_path_rejects_paths_and_missing() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("bueno")).unwrap();
        assert!(pack_path_in(d.path(), Some("bueno")).is_some());
        assert!(pack_path_in(d.path(), Some("falta")).is_none());
        assert!(pack_path_in(d.path(), Some("..")).is_none());
        assert!(pack_path_in(d.path(), Some("../bueno")).is_none());
        assert!(pack_path_in(d.path(), None).is_none());
    }

    #[test]
    fn next_pack_cycles_through_original() {
        let packs = [info("a"), info("b")];
        assert_eq!(next_pack(None, &packs, 1).as_deref(), Some("a"));
        assert_eq!(next_pack(Some("a"), &packs, 1).as_deref(), Some("b"));
        assert_eq!(next_pack(Some("b"), &packs, 1), None);
        assert_eq!(next_pack(None, &packs, -1).as_deref(), Some("b"));
        assert_eq!(next_pack(Some("a"), &packs, -1), None);
        assert_eq!(next_pack(Some("borrado"), &packs, 1).as_deref(), Some("a"));
        assert_eq!(next_pack(None, &[], 1), None);
    }

    #[test]
    fn pack_overrides_only_its_tiles() {
        let d = tempfile::tempdir().unwrap();
        write_png(&d.path().join("blocks/stone.png"), 16, [200, 10, 10, 255]);
        write_png(&d.path().join("blocks/sand.png"), 20, [0, 0, 200, 255]);
        let tiles = tiles_for(Some(d.path()));
        let base = paint_tiles();
        assert_eq!(tiles.len(), TILE_NAMES.len());
        let stone = TILE_NAMES.iter().position(|n| *n == "stone").unwrap();
        let sand = TILE_NAMES.iter().position(|n| *n == "sand").unwrap();
        assert_eq!(tiles[stone].len(), T * T * 4);
        assert!(tiles[stone].chunks(4).all(|p| p == [200, 10, 10, 255]));
        assert_eq!(tiles[sand], base[sand], "un tamaño que no encaja se ignora");
        assert_eq!(tiles[0], base[0]);
        assert_eq!(tiles_for(None), base);
    }

    #[test]
    fn item_override_reads_items_folder() {
        let d = tempfile::tempdir().unwrap();
        write_png(&d.path().join("items/stick.png"), 32, [1, 2, 3, 255]);
        let t = item_override(Some(d.path()), "stick").expect("hay icono");
        assert!(t.chunks(4).all(|p| p == [1, 2, 3, 255]));
        assert!(item_override(Some(d.path()), "coal").is_none());
        assert!(item_override(None, "stick").is_none());
    }

    #[test]
    fn readme_lists_texture_names_once() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("texturepacks");
        ensure_readme(&dir);
        let t = std::fs::read_to_string(dir.join("LEEME.txt")).unwrap();
        assert!(t.contains("blocks/") && t.contains("items/") && t.contains("pack.ron"));
        assert!(TILE_NAMES.iter().all(|n| t.contains(n)));
        std::fs::write(dir.join("LEEME.txt"), "mío").unwrap();
        ensure_readme(&dir);
        assert_eq!(
            std::fs::read_to_string(dir.join("LEEME.txt")).unwrap(),
            "mío"
        );
    }
}

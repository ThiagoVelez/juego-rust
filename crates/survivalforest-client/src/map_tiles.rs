//! Colores del mapa: una tesela de 16×16 por chunk, a partir de la superficie.

use crate::textures::Tile;
use std::collections::HashMap;
use std::path::Path;
use survivalforest_core::LocalPos;
use survivalforest_core::block::{AIR, WATER};
use survivalforest_core::coords::MIN_Y;
use survivalforest_world::chunk::ChunkColumn;

/// Color medio de cada capa de textura.
pub struct Palette(pub Vec<[u8; 3]>);

impl Palette {
    pub fn from_tiles(tiles: &[Tile]) -> Palette {
        Palette(
            tiles
                .iter()
                .map(|t| {
                    let (mut sum, mut n) = ([0u64; 3], 0u64);
                    for px in t.chunks_exact(4).filter(|p| p[3] > 0) {
                        for k in 0..3 {
                            sum[k] += px[k] as u64;
                        }
                        n += 1;
                    }
                    let n = n.max(1);
                    [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]
                })
                .collect(),
        )
    }
}

const WATER_RGB: [f32; 3] = [52.0, 104.0, 205.0];

/// Superficie de (x, z): y local del bloque visible más alto y el bloque.
fn surface(col: &ChunkColumn, x: u8, z: u8) -> Option<(i32, survivalforest_core::BlockId)> {
    let top = col.sections.iter().rposition(|s| !s.is_empty())?;
    let mut y = (top as i32 + 1) * 16 - 1;
    while y >= 0 {
        let b = col.get(LocalPos::new(x, y as u16, z));
        if b != AIR {
            return Some((y, b));
        }
        y -= 1;
    }
    None
}

fn shade(c: [u8; 3], f: f32) -> [u8; 3] {
    c.map(|v| (v as f32 * f).round().clamp(0.0, 255.0) as u8)
}

/// Colores RGB de las 256 columnas (`z*16+x`): color de la cara de arriba, el agua
/// más oscura cuanto más honda y el relieve según la altura respecto al vecino del norte.
pub fn tile_colors(col: &ChunkColumn, north: Option<&ChunkColumn>, pal: &Palette) -> Vec<u8> {
    let mut heights = [[MIN_Y - 1; 16]; 16];
    let mut out = vec![0u8; 256 * 3];
    for z in 0..16u8 {
        for x in 0..16u8 {
            let Some((y, b)) = surface(col, x, z) else {
                continue;
            };
            heights[z as usize][x as usize] = y;
            let rgb = if b == WATER {
                let mut depth = 0;
                let mut k = y;
                while k >= 0 && depth < 8 && col.get(LocalPos::new(x, k as u16, z)) == WATER {
                    depth += 1;
                    k -= 1;
                }
                let f = 0.55 + 0.45 * (1.0 - depth.min(8) as f32 / 8.0);
                WATER_RGB.map(|v| (v * f).round() as u8)
            } else {
                let base = pal
                    .0
                    .get(b.def().tex[0] as usize)
                    .copied()
                    .unwrap_or([128, 128, 128]);
                let hn = if z > 0 {
                    heights[z as usize - 1][x as usize]
                } else {
                    north
                        .and_then(|n| surface(n, x, 15))
                        .map(|(y, _)| y)
                        .unwrap_or(y)
                };
                let f = (1.0 + 0.08 * (y - hn) as f32).clamp(0.7, 1.3);
                shade(base, f)
            };
            let i = (z as usize * 16 + x as usize) * 3;
            out[i..i + 3].copy_from_slice(&rgb);
        }
    }
    out
}

/// Teselas exploradas, guardadas en `map.bin` (postcard + lz4).
#[derive(Default, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MapCache {
    pub tiles: HashMap<(i32, i32), Vec<u8>>,
}

impl MapCache {
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let raw = postcard::to_stdvec(self).map_err(std::io::Error::other)?;
        let data = lz4_flex::compress_prepend_size(&raw);
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join("map.bin.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(tmp, dir.join("map.bin"))
    }
    /// Si falta o está dañado, un mapa vacío.
    pub fn load(dir: &Path) -> MapCache {
        std::fs::read(dir.join("map.bin"))
            .ok()
            .and_then(|d| lz4_flex::decompress_size_prepended(&d).ok())
            .and_then(|r| postcard::from_bytes(&r).ok())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use survivalforest_core::ChunkPos;
    use survivalforest_core::block::{GRASS, STONE};

    fn pal() -> Palette {
        Palette(vec![[100, 150, 100]; 64])
    }

    fn ground(h: i32) -> ChunkColumn {
        let mut c = ChunkColumn::new(ChunkPos::new(0, 0));
        for z in 0..16u8 {
            for x in 0..16u8 {
                for y in 0..=(h - MIN_Y) {
                    c.set(LocalPos::new(x, y as u16, z), STONE);
                }
                c.set(LocalPos::new(x, (h - MIN_Y) as u16, z), GRASS);
            }
        }
        c
    }

    fn px(t: &[u8], x: usize, z: usize) -> [u8; 3] {
        let i = (z * 16 + x) * 3;
        [t[i], t[i + 1], t[i + 2]]
    }

    #[test]
    fn higher_than_north_is_lighter() {
        let mut c = ground(10);
        // Un escalón: de z = 8 en adelante, 2 bloques más alto.
        for z in 8..16u8 {
            for x in 0..16u8 {
                for y in 11..=12 {
                    c.set(LocalPos::new(x, (y - MIN_Y) as u16, z), GRASS);
                }
            }
        }
        let t = tile_colors(&c, None, &pal());
        let flat = px(&t, 3, 4);
        let step = px(&t, 3, 8);
        assert!(step[1] > flat[1], "{step:?} {flat:?}");
        let after = px(&t, 3, 9);
        assert_eq!(after, flat, "llano tras el escalón");
    }

    #[test]
    fn water_darker_when_deeper() {
        let mut c = ground(0);
        for y in 1..=2 {
            c.set(LocalPos::new(1, (y - MIN_Y) as u16, 1), WATER);
        }
        for y in 1..=8 {
            c.set(LocalPos::new(5, (y - MIN_Y) as u16, 5), WATER);
        }
        let t = tile_colors(&c, None, &pal());
        let shallow = px(&t, 1, 1);
        let deep = px(&t, 5, 5);
        assert!(shallow[2] > deep[2] && deep[2] > 0, "{shallow:?} {deep:?}");
        assert!(shallow[2] > shallow[0], "el agua es azul");
    }

    #[test]
    fn map_cache_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let mut m = MapCache::default();
        m.tiles.insert((3, -4), vec![7; 768]);
        m.save(d.path()).unwrap();
        assert_eq!(MapCache::load(d.path()), m);
    }

    #[test]
    fn corrupt_map_cache_is_empty() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("map.bin"), b"basura").unwrap();
        assert_eq!(MapCache::load(d.path()), MapCache::default());
        assert_eq!(
            MapCache::load(&d.path().join("no-existe")),
            MapCache::default()
        );
    }
}

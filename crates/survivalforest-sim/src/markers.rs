//! Marcadores del mapa: nombre, color e icono, guardados en `markers.ron`.

use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const NAME_MAX: usize = 24;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkerColor {
    #[default]
    Blanco,
    Verde,
    Amarillo,
    Naranja,
    Rojo,
    Morado,
    Azul,
    Cian,
}

impl MarkerColor {
    pub const ALL: [MarkerColor; 8] = [
        Self::Blanco,
        Self::Verde,
        Self::Amarillo,
        Self::Naranja,
        Self::Rojo,
        Self::Morado,
        Self::Azul,
        Self::Cian,
    ];
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Blanco => [245, 245, 240],
            Self::Verde => [70, 200, 90],
            Self::Amarillo => [250, 215, 60],
            Self::Naranja => [245, 140, 40],
            Self::Rojo => [225, 55, 50],
            Self::Morado => [160, 90, 210],
            Self::Azul => [60, 110, 230],
            Self::Cian => [60, 205, 215],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkerIcon {
    Casa,
    Cueva,
    Estrella,
    #[default]
    Bandera,
    Calavera,
    Arbol,
    Pico,
    Corazon,
}

impl MarkerIcon {
    pub const ALL: [MarkerIcon; 8] = [
        Self::Casa,
        Self::Cueva,
        Self::Estrella,
        Self::Bandera,
        Self::Calavera,
        Self::Arbol,
        Self::Pico,
        Self::Corazon,
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub id: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub color: MarkerColor,
    pub icon: MarkerIcon,
    /// El marcador de la última muerte (solo hay uno).
    #[serde(default)]
    pub death: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Markers {
    pub list: Vec<Marker>,
    pub next_id: u32,
    /// Para numerar los marcadores rápidos.
    #[serde(default)]
    pub quick_n: u32,
}

impl Markers {
    pub fn add(&mut self, name: &str, pos: [i32; 3], color: MarkerColor, icon: MarkerIcon) -> u32 {
        self.next_id += 1;
        let id = self.next_id;
        self.list.push(Marker {
            id,
            name: clean(name),
            x: pos[0],
            y: pos[1],
            z: pos[2],
            color,
            icon,
            death: false,
        });
        id
    }
    pub fn edit(&mut self, id: u32, name: &str, color: MarkerColor, icon: MarkerIcon) {
        if let Some(m) = self.list.iter_mut().find(|m| m.id == id) {
            m.name = clean(name);
            m.color = color;
            m.icon = icon;
        }
    }
    pub fn remove(&mut self, id: u32) {
        self.list.retain(|m| m.id != id);
    }
    /// «Marcador N» con bandera blanca en los pies del jugador.
    pub fn quick(&mut self, pos: [i32; 3]) -> u32 {
        self.quick_n += 1;
        let name = format!("Marcador {}", self.quick_n);
        self.add(&name, pos, MarkerColor::Blanco, MarkerIcon::Bandera)
    }
    /// Crea o mueve el único marcador «Muerte».
    pub fn set_death(&mut self, pos: [i32; 3]) {
        self.list.retain(|m| !m.death);
        let id = self.add("Muerte", pos, MarkerColor::Rojo, MarkerIcon::Calavera);
        if let Some(m) = self.list.iter_mut().find(|m| m.id == id) {
            m.death = true;
        }
    }
    pub fn get(&self, id: u32) -> Option<&Marker> {
        self.list.iter().find(|m| m.id == id)
    }
}

fn clean(name: &str) -> String {
    let n: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME_MAX)
        .collect();
    if n.is_empty() { "Marcador".into() } else { n }
}

const FILE: &str = "markers.ron";

/// Lee los marcadores; si no hay archivo o está dañado, ninguno.
pub fn load(dir: &Path) -> Markers {
    std::fs::read_to_string(dir.join(FILE))
        .ok()
        .and_then(|t| ron::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save(dir: &Path, m: &Markers) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let text = ron::ser::to_string_pretty(m, Default::default()).map_err(std::io::Error::other)?;
    let tmp = dir.join("markers.ron.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, dir.join(FILE))
}

/// Posición en el minimapa (relativa al centro): si cae fuera del cuadrado de medio lado
/// `half`, se pega al borde en su dirección.
pub fn edge_clamp(rel: Vec2, half: f32) -> (Vec2, bool) {
    let m = rel.x.abs().max(rel.y.abs());
    if m <= half {
        (rel, false)
    } else {
        (rel * (half / m), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_capped_24() {
        let mut m = Markers::default();
        let id = m.add(
            &"x".repeat(40),
            [0, 0, 0],
            MarkerColor::Rojo,
            MarkerIcon::Casa,
        );
        assert_eq!(m.get(id).unwrap().name.chars().count(), NAME_MAX);
        m.edit(id, "  Casa  ", MarkerColor::Azul, MarkerIcon::Cueva);
        let k = m.get(id).unwrap();
        assert_eq!(
            (k.name.as_str(), k.color, k.icon),
            ("Casa", MarkerColor::Azul, MarkerIcon::Cueva)
        );
    }

    #[test]
    fn empty_name_gets_default() {
        let mut m = Markers::default();
        let id = m.add("   ", [0, 0, 0], MarkerColor::Rojo, MarkerIcon::Casa);
        assert_eq!(m.get(id).unwrap().name, "Marcador");
    }

    #[test]
    fn quick_numbers_increase() {
        let mut m = Markers::default();
        let a = m.quick([1, 2, 3]);
        let b = m.quick([4, 5, 6]);
        assert_eq!(m.get(a).unwrap().name, "Marcador 1");
        assert_eq!(m.get(b).unwrap().name, "Marcador 2");
        assert_eq!(m.get(b).unwrap().icon, MarkerIcon::Bandera);
        assert_ne!(a, b);
        m.remove(a);
        assert!(m.get(a).is_none());
    }

    #[test]
    fn single_death_marker_moves() {
        let mut m = Markers::default();
        m.set_death([1, 2, 3]);
        m.set_death([9, 8, 7]);
        let d: Vec<_> = m.list.iter().filter(|k| k.death).collect();
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].x, d[0].y, d[0].z), (9, 8, 7));
        assert_eq!(
            (d[0].name.as_str(), d[0].icon, d[0].color),
            ("Muerte", MarkerIcon::Calavera, MarkerColor::Rojo)
        );
    }

    #[test]
    fn markers_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path()), Markers::default());
        let mut m = Markers::default();
        m.add("Casa", [10, 70, -5], MarkerColor::Verde, MarkerIcon::Casa);
        m.set_death([1, 2, 3]);
        save(d.path(), &m).unwrap();
        assert_eq!(load(d.path()), m);
    }

    #[test]
    fn edge_clamp_outside() {
        assert_eq!(
            edge_clamp(Vec2::new(10.0, -5.0), 80.0),
            (Vec2::new(10.0, -5.0), false)
        );
        let (p, out) = edge_clamp(Vec2::new(200.0, 100.0), 80.0);
        assert!(out);
        assert!((p.x - 80.0).abs() < 1e-4 && (p.y - 40.0).abs() < 1e-4);
    }
}

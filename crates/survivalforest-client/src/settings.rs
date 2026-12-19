//! Ajustes del jugador (RON junto a las partidas) y semillas a partir de texto.

use serde::{Deserialize, Serialize};

#[derive(bevy::prelude::Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Chunks (4..=32).
    pub view_distance: u32,
    /// Grados (60..=110).
    pub fov: f32,
    /// 0,1..=4.
    pub sensitivity: f32,
    pub language: String,
    /// Volumen general (0..=1).
    #[serde(default = "default_volume")]
    pub volume: f32,
    /// Panel «qué estoy mirando».
    #[serde(default = "yes")]
    pub info_panel: bool,
    /// Nombre en las partidas LAN (hasta 16 caracteres).
    #[serde(default = "default_name")]
    pub player_name: String,
    /// Carpeta del TexturePack elegido (`None` = texturas originales).
    #[serde(default)]
    pub texture_pack: Option<String>,
    /// Efectos gráficos: 0 Apagados, 1 Suaves, 2 Completos.
    #[serde(default = "default_effects")]
    pub effects: u8,
    /// Carpetas de mods desactivadas (se aplica al reiniciar).
    #[serde(default)]
    pub disabled_mods: Vec<String>,
    /// Brújula arriba en el centro.
    #[serde(default = "yes")]
    pub compass: bool,
}

fn default_effects() -> u8 {
    1
}

pub const MAX_NAME: usize = 16;

/// «Jugador» y tres cifras al azar (se guardan con los ajustes).
pub fn default_name() -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() ^ d.as_secs() as u32)
        .unwrap_or(0);
    format!("Jugador{:03}", n % 1000)
}

/// Nombre de jugador usable: solo letras, cifras, espacio, `_` y `-`, sin espacios a los lados
/// y de hasta 16 caracteres. Si no queda nada, uno al azar.
pub fn valid_name(s: &str) -> String {
    let kept: String = s
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '_' || *c == '-')
        .collect();
    let t: String = kept.trim().chars().take(MAX_NAME).collect();
    let t = t.trim_end().to_string();
    if t.is_empty() { default_name() } else { t }
}

fn yes() -> bool {
    true
}

fn default_volume() -> f32 {
    0.8
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            view_distance: 12,
            fov: 75.0,
            sensitivity: 1.0,
            language: "es".into(),
            volume: default_volume(),
            info_panel: true,
            player_name: default_name(),
            texture_pack: None,
            effects: default_effects(),
            disabled_mods: vec![],
            compass: true,
        }
    }
}

impl Settings {
    pub fn clamped(mut self) -> Self {
        self.view_distance = self.view_distance.clamp(4, 32);
        self.fov = self.fov.clamp(60.0, 110.0);
        self.sensitivity = self.sensitivity.clamp(0.1, 4.0);
        self.volume = self.volume.clamp(0.0, 1.0);
        self.player_name = valid_name(&self.player_name);
        self.effects = self.effects.min(2);
        self
    }

    fn path() -> std::path::PathBuf {
        survivalforest_world::save::data_dir().join("settings.ron")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|t| ron::from_str::<Settings>(&t).ok())
            .unwrap_or_default()
            .clamped()
    }

    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(t) = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()) {
            let _ = std::fs::write(p, t);
        }
    }
}

/// Semilla a partir de lo que escribe el jugador: un número tal cual o un texto
/// convertido con FNV-1a. Vacío = `None` (semilla aleatoria).
pub fn seed_from_text(text: &str) -> Option<u64> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(n) = t.parse::<u64>() {
        return Some(n);
    }
    Some(t.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    }))
}

/// Semilla aleatoria (reloj del sistema mezclado).
pub fn random_seed() -> u64 {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(1);
    seed_from_text(&format!("sf-{n}")).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_from_text_is_stable() {
        assert_eq!(seed_from_text("cafetal"), seed_from_text("cafetal"));
        assert_ne!(seed_from_text("cafetal"), seed_from_text("Cafetal"));
        assert_eq!(seed_from_text("12345"), Some(12345));
        assert_eq!(seed_from_text("  "), None);
    }

    #[test]
    fn settings_clamp() {
        let s = Settings {
            view_distance: 99,
            fov: 300.0,
            sensitivity: -1.0,
            language: "es".into(),
            volume: 3.0,
            info_panel: true,
            player_name: "  ".into(),
            texture_pack: None,
            effects: 7,
            disabled_mods: vec![],
            compass: true,
        }
        .clamped();
        assert_eq!(s.effects, 2);
        assert_eq!(s.volume, 1.0);
        assert_eq!(s.view_distance, 32);
        assert_eq!(s.fov, 110.0);
        assert!(s.sensitivity >= 0.1);
        assert!(
            s.player_name.starts_with("Jugador"),
            "un nombre vacío se cambia"
        );
        assert_eq!(Settings::default().view_distance, 12);
    }

    #[test]
    fn old_settings_file_gets_default_volume() {
        let s: Settings =
            ron::from_str("(view_distance: 10, fov: 80.0, sensitivity: 1.0, language: \"es\")")
                .unwrap();
        assert_eq!(s.volume, 0.8);
        assert!(s.info_panel, "los ajustes viejos traen el panel encendido");
        assert!(s.compass, "los ajustes viejos traen la brújula encendida");
        assert!(s.player_name.starts_with("Jugador") && s.player_name.chars().count() == 10);
        assert_eq!(
            s.texture_pack, None,
            "los ajustes viejos usan las texturas originales"
        );
    }

    #[test]
    fn texture_pack_survives_save_format() {
        let s = Settings {
            texture_pack: Some("pastel".into()),
            ..Settings::default()
        };
        let t = ron::ser::to_string(&s).unwrap();
        let back: Settings = ron::from_str(&t).unwrap();
        assert_eq!(back.texture_pack.as_deref(), Some("pastel"));
    }

    #[test]
    fn name_trimmed_16() {
        assert_eq!(valid_name(" Ana "), "Ana");
        assert_eq!(valid_name("abcdefghijklmnopqrst"), "abcdefghijklmnop");
        assert_eq!(valid_name("../A\tna/"), "Ana");
        assert_eq!(valid_name("Ñoño_2"), "Ñoño_2");
        assert!(
            valid_name("  ").starts_with("Jugador"),
            "vacío: uno al azar"
        );
    }

    #[test]
    fn old_settings_get_a_name() {
        let s: Settings =
            ron::from_str("(view_distance: 8, fov: 70.0, sensitivity: 1.0, language: \"es\")")
                .unwrap();
        assert_eq!(valid_name(&s.player_name), s.player_name);
        assert!(s.player_name.starts_with("Jugador"));
    }
}

//! Efectos gráficos del shader de bloques. Ajuste de tres niveles:
//! 0 Apagados, 1 Suaves (hojas que se mecen, agua que ondula), 2 Completos (además brillo del
//! sol en el agua y colores algo más vivos).

/// Bits que lee `blocks.wesl` en `params.effects`.
pub const SWAY: u32 = 1;
pub const WAVES: u32 = 2;
pub const GLINT: u32 = 4;
pub const VIVID: u32 = 8;

/// Texturas que se mecen con el viento (hojas y plantas; nunca vidrio, antorchas ni fuego).
pub const SWAYING_TILES: &[&str] = &[
    "leaves",
    "guava_leaves",
    "coffee_bush",
    "frailejon",
    "platanera",
    "blackberry_bush",
];

pub const LEVELS: u8 = 3;

pub fn level_name(level: u8) -> &'static str {
    match level {
        0 => "Apagados",
        1 => "Suaves",
        _ => "Completos",
    }
}

pub fn effect_bits(level: u8) -> u32 {
    match level {
        0 => 0,
        1 => SWAY | WAVES,
        _ => SWAY | WAVES | GLINT | VIVID,
    }
}

/// Máscara de 64 bits (baja, alta) con las capas de textura que se mecen.
pub fn sway_mask() -> (u32, u32) {
    let mut m = 0u64;
    for (i, n) in survivalforest_core::block::TILE_NAMES.iter().enumerate() {
        if i < 64 && SWAYING_TILES.contains(n) {
            m |= 1 << i;
        }
    }
    (m as u32, (m >> 32) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use survivalforest_core::block::TILE_NAMES;

    fn sways(name: &str) -> bool {
        let i = TILE_NAMES.iter().position(|n| *n == name).unwrap();
        let (lo, hi) = sway_mask();
        if i < 32 {
            lo >> i & 1 == 1
        } else {
            hi >> (i - 32) & 1 == 1
        }
    }

    #[test]
    fn levels_turn_effects_on_in_steps() {
        assert_eq!(effect_bits(0), 0);
        assert_eq!(effect_bits(1), SWAY | WAVES);
        assert_eq!(effect_bits(2), SWAY | WAVES | GLINT | VIVID);
        assert_eq!(effect_bits(9), effect_bits(2), "un valor raro es el máximo");
        assert_eq!(level_name(0), "Apagados");
        assert_eq!(level_name(1), "Suaves");
        assert_eq!(level_name(2), "Completos");
    }

    #[test]
    fn only_leaves_and_plants_sway() {
        assert!(TILE_NAMES.len() <= 64, "la máscara cabe en 64 bits");
        assert!(sways("leaves") && sways("guava_leaves") && sways("platanera"));
        for n in ["glass", "torch", "fire", "water", "stone", "log_side"] {
            assert!(!sways(n), "{n} no se mece");
        }
        for n in SWAYING_TILES {
            assert!(TILE_NAMES.contains(n), "{n} existe");
        }
    }
}

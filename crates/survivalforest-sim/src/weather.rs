//! Clima del mundo: despejado, lluvia y tormenta, con duraciones aleatorias deterministas.
//! La precipitación depende del bioma: nieve en las alturas frías, nada en los secos.

use crate::rng::SimRng;
use serde::{Deserialize, Serialize};
use survivalforest_core::BlockPos;
use survivalforest_core::tuning::tuning;
use survivalforest_world::{Biome, ChunkAccess};

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sky {
    #[default]
    Clear,
    Rain,
    Storm,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Precip {
    None,
    Rain,
    Snow,
}

/// Estado del clima. `rain` y `thunder` (0..1) cambian poco a poco para que la lluvia
/// empiece y termine suave.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub sky: Sky,
    /// Segundos hasta el próximo cambio de cielo.
    pub remaining: f32,
    pub rain: f32,
    pub thunder: f32,
    /// Segundos hasta el próximo rayo (solo cuenta en tormenta).
    pub lightning_in: f32,
    rng: SimRng,
}

impl Default for Weather {
    fn default() -> Self {
        Weather::new(0)
    }
}

/// Lo que cambian por segundo los niveles de lluvia y trueno.
const RAMP: f32 = 0.1;

impl Weather {
    pub fn new(seed: u64) -> Self {
        let mut rng = SimRng::new(seed ^ 0x57EA_7E12);
        let t = tuning();
        let remaining = rng.range(t.weather_clear_secs[0], t.weather_clear_secs[1]);
        let lightning_in = rng.range(t.lightning_every_secs[0], t.lightning_every_secs[1]);
        Weather {
            sky: Sky::Clear,
            remaining,
            rain: 0.0,
            thunder: 0.0,
            lightning_in,
            rng,
        }
    }

    /// Fuerza un cielo (depuración y pruebas) con una duración nueva.
    pub fn set(&mut self, sky: Sky) {
        self.sky = sky;
        self.remaining = self.duration(sky);
    }

    fn duration(&mut self, sky: Sky) -> f32 {
        let t = tuning();
        let r = match sky {
            Sky::Clear => t.weather_clear_secs,
            Sky::Rain | Sky::Storm => t.weather_rain_secs,
        };
        self.rng.range(r[0], r[1])
    }

    /// Avanza `dt` segundos. Devuelve `true` cuando toca caer un rayo.
    pub fn tick(&mut self, dt: f32) -> bool {
        self.remaining -= dt;
        if self.remaining <= 0.0 {
            let next = match self.sky {
                Sky::Clear => {
                    if self.rng.chance(tuning().storm_chance) {
                        Sky::Storm
                    } else {
                        Sky::Rain
                    }
                }
                Sky::Rain | Sky::Storm => Sky::Clear,
            };
            self.set(next);
        }
        let (rain_to, thunder_to) = match self.sky {
            Sky::Clear => (0.0, 0.0),
            Sky::Rain => (1.0, 0.0),
            Sky::Storm => (1.0, 1.0),
        };
        let step = |v: f32, to: f32| v + (to - v).clamp(-RAMP * dt, RAMP * dt);
        self.rain = step(self.rain, rain_to);
        self.thunder = step(self.thunder, thunder_to);
        if self.sky == Sky::Storm && self.thunder > 0.5 {
            self.lightning_in -= dt;
            if self.lightning_in <= 0.0 {
                let r = tuning().lightning_every_secs;
                self.lightning_in = self.rng.range(r[0], r[1]);
                return true;
            }
        }
        false
    }

    /// Cuánto oscurece el cielo y baja la luz del sol (0..0,7).
    pub fn darkness(&self) -> f32 {
        self.rain * 0.35 + self.thunder * 0.35
    }

    /// ¿Llueve (o nieva) de verdad ahora? Para apagar fuegos y elegir sonidos.
    pub fn raining(&self) -> bool {
        self.rain > 0.3
    }

    pub fn rng(&mut self) -> &mut SimRng {
        &mut self.rng
    }
}

/// Qué cae del cielo en este bioma y a esta altura.
pub fn precipitation(biome: Biome, y: i32) -> Precip {
    match biome {
        Biome::SnowPeak => Precip::Snow,
        Biome::Paramo if y >= 110 => Precip::Snow,
        Biome::RedDesert | Biome::Savanna => Precip::None,
        _ => Precip::Rain,
    }
}

/// Elige dónde cae un rayo: encima del bloque más alto de una columna cargada a menos de
/// 48 bloques. None si la columna elegida no está cargada.
pub fn strike_point(w: &impl ChunkAccess, around: BlockPos, rng: &mut SimRng) -> Option<BlockPos> {
    let x = around.x + rng.range_i(-48, 48);
    let z = around.z + rng.range_i(-48, 48);
    let p = BlockPos::new(x, 0, z);
    let col = w.column(p.chunk())?;
    let l = p.local();
    Some(BlockPos::new(x, col.height(l.x, l.z) + 1, z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use survivalforest_core::ChunkPos;
    use survivalforest_world::ChunkColumn;

    fn run(w: &mut Weather, secs: u32) -> (Vec<Sky>, u32) {
        let mut seq = vec![];
        let mut bolts = 0;
        for _ in 0..secs * 20 {
            if w.tick(0.05) {
                bolts += 1;
            }
            if seq.last() != Some(&w.sky) {
                seq.push(w.sky);
            }
        }
        (seq, bolts)
    }

    #[test]
    fn same_seed_same_weather() {
        let (a, _) = run(&mut Weather::new(7), 3 * 3600);
        let (b, _) = run(&mut Weather::new(7), 3 * 3600);
        assert_eq!(a, b);
        assert!(a.len() > 2, "el clima cambia en 3 horas: {a:?}");
    }

    #[test]
    fn rain_level_ramps_smoothly() {
        let mut w = Weather::new(1);
        w.set(Sky::Rain);
        let mut last = w.rain;
        for _ in 0..200 {
            w.tick(0.05);
            assert!(w.rain - last <= 0.1 * 0.05 + 1e-6);
            last = w.rain;
        }
        assert!(w.rain > 0.0);
    }

    #[test]
    fn lightning_only_in_storms() {
        let mut w = Weather::new(3);
        w.set(Sky::Rain);
        w.remaining = 1e9;
        assert_eq!(run(&mut w, 3600).1, 0);
        w.set(Sky::Storm);
        w.remaining = 1e9;
        assert!(run(&mut w, 600).1 > 5);
    }

    #[test]
    fn darkness_grows_with_storm() {
        let mut w = Weather::new(3);
        assert_eq!(w.darkness(), 0.0);
        w.set(Sky::Storm);
        w.remaining = 1e9;
        run(&mut w, 60);
        assert!(w.darkness() > 0.5);
    }

    #[test]
    fn precipitation_by_biome() {
        assert_eq!(precipitation(Biome::SnowPeak, 150), Precip::Snow);
        assert_eq!(precipitation(Biome::Paramo, 80), Precip::Rain);
        assert_eq!(precipitation(Biome::Paramo, 130), Precip::Snow);
        assert_eq!(precipitation(Biome::RedDesert, 80), Precip::None);
        assert_eq!(precipitation(Biome::Savanna, 80), Precip::None);
        assert_eq!(precipitation(Biome::Rainforest, 80), Precip::Rain);
    }

    #[test]
    fn strike_point_lands_on_loaded_surface() {
        let mut w: HashMap<ChunkPos, ChunkColumn> = HashMap::new();
        let mut c = ChunkColumn::new(ChunkPos::new(0, 0));
        for x in 0..16 {
            for z in 0..16 {
                c.set(
                    survivalforest_core::LocalPos::new(
                        x,
                        (64 - survivalforest_core::MIN_Y) as u16,
                        z,
                    ),
                    survivalforest_core::block::GRASS,
                );
            }
        }
        c.rebuild_heightmap();
        w.insert(ChunkPos::new(0, 0), c);
        let mut rng = SimRng::new(9);
        for _ in 0..50 {
            if let Some(p) = strike_point(&w, BlockPos::new(8, 64, 8), &mut rng) {
                assert_eq!(p.y, 65);
                assert!((0..16).contains(&p.x) && (0..16).contains(&p.z));
            }
        }
    }
}

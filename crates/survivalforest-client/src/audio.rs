//! Sonido sintetizado por código: llamadas de cada especie, golpes, truenos, fuego y bucles
//! de lluvia y viento. Ningún archivo de audio: las muestras se calculan al arrancar.

use crate::player::{Player, WorldPos};
use crate::settings::Settings;
use crate::survival::WorldExtras;
use bevy::audio::{AddAudioSource, ChannelCount, Decodable, Sample, SampleRate, Source, Volume};
use bevy::math::DVec3;
use bevy::prelude::*;
use std::collections::HashMap;
use std::num::NonZero;
use std::sync::Arc;
use std::time::Duration;
use survivalforest_core::mob::{MobKind, mob_kind};

const RATE: u32 = 22_050;
/// Distancia a la que un sonido deja de oírse.
const HEAR: f64 = 32.0;
const SOUND_SPEED: f64 = 340.0;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Sfx {
    Call(MobKind),
    MobHurt(MobKind),
    MobDeath(MobKind),
    PlayerHurt,
    Thunder,
    Fire,
}

/// Pide un sonido; `pos` es dónde suena (sin posición: en la cabeza del jugador).
#[derive(Message, Copy, Clone, Debug)]
pub struct PlaySound {
    pub what: Sfx,
    pub pos: Option<DVec3>,
}

/// Forma de onda de un sonido sintetizado.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Wave {
    Sine,
    Square,
    Saw,
    Noise,
    Buzz,
}

impl Wave {
    fn from_key(k: &str) -> Wave {
        match k {
            "square" => Wave::Square,
            "saw" => Wave::Saw,
            "noise" => Wave::Noise,
            "buzz" => Wave::Buzz,
            _ => Wave::Sine,
        }
    }
}

/// Receta de un sonido: onda, tono (Hz), duración, cambio de tono al final (factor) y vibrato.
#[derive(Clone, Debug, PartialEq)]
pub struct SynthSpec {
    pub wave: Wave,
    pub pitch: f32,
    pub secs: f32,
    pub sweep: f32,
    pub vibrato: f32,
}

fn noise(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    (*state as f32 / u32::MAX as f32) * 2.0 - 1.0
}

/// Muestras de 16 bits del sonido, con ataque corto y caída suave, sin saturar.
pub fn synth(spec: &SynthSpec, rate: u32) -> Vec<i16> {
    let n = (spec.secs * rate as f32).round() as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut rng = 0x1234_5678u32 ^ spec.pitch.to_bits();
    let mut lp = 0.0f32;
    // El ruido se filtra más o menos según el tono: grave = retumbo, agudo = siseo.
    let cutoff = (spec.pitch / 1200.0).clamp(0.02, 0.9);
    let mut raw = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / rate as f32;
        let u = t / spec.secs.max(1e-3);
        let f = spec.pitch
            * (1.0 + (spec.sweep - 1.0) * u)
            * (1.0 + spec.vibrato * (t * 7.0 * std::f32::consts::TAU).sin());
        phase = (phase + f / rate as f32).fract();
        let v = match spec.wave {
            Wave::Sine => (phase * std::f32::consts::TAU).sin(),
            Wave::Square => {
                if phase < 0.5 {
                    0.6
                } else {
                    -0.6
                }
            }
            Wave::Saw => (phase * 2.0 - 1.0) * 0.7,
            Wave::Buzz => {
                let s = (phase * std::f32::consts::TAU).sin();
                (s * 3.0).tanh() * 0.6 + noise(&mut rng) * 0.08
            }
            Wave::Noise => {
                lp += (noise(&mut rng) - lp) * cutoff;
                lp
            }
        };
        let attack = (t / 0.012).min(1.0);
        let release = (1.0 - u).max(0.0).powf(1.6);
        raw.push(v * attack * release);
    }
    let peak = raw.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-6);
    let gain = 0.8 / peak;
    for v in raw {
        out.push((v * gain * 32_767.0).round().clamp(-32_767.0, 32_767.0) as i16);
    }
    out
}

/// Archivo WAV (PCM de 16 bits, mono) con esas muestras.
pub fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let data = samples.len() * 2;
    let mut b = Vec::with_capacity(44 + data);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&((36 + data) as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data as u32).to_le_bytes());
    for s in samples {
        b.extend_from_slice(&s.to_le_bytes());
    }
    b
}

/// Llamada de una especie, de sus datos.
pub fn call_spec(kind: MobKind) -> SynthSpec {
    let c = &mob_kind(kind).call;
    let wave = Wave::from_key(&c.wave);
    SynthSpec {
        wave,
        pitch: c.pitch,
        secs: c.secs,
        sweep: if wave == Wave::Noise { 1.0 } else { 0.85 },
        vibrato: if wave == Wave::Sine { 0.03 } else { 0.01 },
    }
}

fn spec_for(what: Sfx) -> SynthSpec {
    match what {
        Sfx::Call(k) => call_spec(k),
        Sfx::MobHurt(k) => SynthSpec {
            pitch: call_spec(k).pitch * 1.35,
            secs: 0.18,
            sweep: 0.7,
            vibrato: 0.0,
            ..call_spec(k)
        },
        Sfx::MobDeath(k) => SynthSpec {
            pitch: call_spec(k).pitch * 0.9,
            secs: 0.7,
            sweep: 0.45,
            vibrato: 0.02,
            ..call_spec(k)
        },
        Sfx::PlayerHurt => SynthSpec {
            wave: Wave::Sine,
            pitch: 180.0,
            secs: 0.2,
            sweep: 0.6,
            vibrato: 0.0,
        },
        Sfx::Thunder => SynthSpec {
            wave: Wave::Noise,
            pitch: 40.0,
            secs: 2.6,
            sweep: 1.0,
            vibrato: 0.0,
        },
        Sfx::Fire => SynthSpec {
            wave: Wave::Noise,
            pitch: 1000.0,
            secs: 0.35,
            sweep: 1.0,
            vibrato: 0.0,
        },
    }
}

/// `--exportar-sonidos <carpeta>`: escribe cada sonido como WAV para escucharlo.
pub fn export_all(dir: &std::path::Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(dir)?;
    let mut list: Vec<(String, Sfx)> = vec![
        ("jugador_golpe".into(), Sfx::PlayerHurt),
        ("trueno".into(), Sfx::Thunder),
        ("fuego".into(), Sfx::Fire),
    ];
    for def in survivalforest_core::mob::mob_kinds() {
        list.push((format!("{}_llamada", def.key), Sfx::Call(def.kind)));
        list.push((format!("{}_golpe", def.key), Sfx::MobHurt(def.kind)));
        list.push((format!("{}_muerte", def.key), Sfx::MobDeath(def.kind)));
    }
    for (name, what) in &list {
        std::fs::write(
            dir.join(format!("{name}.wav")),
            wav(&synth(&spec_for(*what), RATE), RATE),
        )?;
    }
    Ok(list.len())
}

/// Sonido ya calculado, listo para reproducirse con Bevy.
#[derive(Asset, TypePath, Clone)]
pub struct SynthSound {
    data: Arc<[f32]>,
}

impl SynthSound {
    fn from_i16(s: &[i16]) -> Self {
        SynthSound {
            data: s.iter().map(|v| *v as f32 / 32_768.0).collect(),
        }
    }
}

pub struct SynthDecoder {
    data: Arc<[f32]>,
    i: usize,
}

impl Iterator for SynthDecoder {
    type Item = Sample;
    fn next(&mut self) -> Option<Sample> {
        let v = self.data.get(self.i).copied();
        self.i += 1;
        v
    }
}

impl Source for SynthDecoder {
    fn current_span_len(&self) -> Option<usize> {
        Some(self.data.len().saturating_sub(self.i))
    }
    fn channels(&self) -> ChannelCount {
        NonZero::new(1).expect("mono")
    }
    fn sample_rate(&self) -> SampleRate {
        NonZero::new(RATE).expect("frecuencia")
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f32(
            self.data.len() as f32 / RATE as f32,
        ))
    }
}

impl Decodable for SynthSound {
    type Decoder = SynthDecoder;
    fn decoder(&self) -> SynthDecoder {
        SynthDecoder {
            data: self.data.clone(),
            i: 0,
        }
    }
}

pub fn register(app: &mut App) {
    app.add_audio_source::<SynthSound>()
        .add_message::<PlaySound>()
        .init_resource::<SoundBank>();
}

#[derive(Resource, Default)]
pub struct SoundBank(HashMap<Sfx, Handle<SynthSound>>);

/// Volumen por distancia: lineal hasta `HEAR` bloques.
pub fn distance_volume(master: f32, dist: f64) -> f32 {
    master * (1.0 - (dist / HEAR) as f32).clamp(0.0, 1.0)
}

/// Reproduce los sonidos pedidos (el trueno llega con el retardo de la distancia).
pub fn play_sounds(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<Settings>,
    mut reader: MessageReader<PlaySound>,
    mut bank: ResMut<SoundBank>,
    mut sounds: ResMut<Assets<SynthSound>>,
    me: Option<Single<&WorldPos, With<Player>>>,
    mut delayed: Local<Vec<(f32, PlaySound)>>,
) {
    let now = time.elapsed_secs();
    let feet = me.map(|m| m.pos).unwrap_or_default();
    for s in reader.read() {
        let delay = match (s.what, s.pos) {
            (Sfx::Thunder, Some(p)) => (p.distance(feet) / SOUND_SPEED) as f32,
            _ => 0.0,
        };
        delayed.push((now + delay, *s));
    }
    let (due, later): (Vec<_>, Vec<_>) = delayed.drain(..).partition(|(t, _)| *t <= now);
    *delayed = later;
    for (_, s) in due {
        let dist = s.pos.map_or(0.0, |p| p.distance(feet));
        let hear = if s.what == Sfx::Thunder { 4.0 } else { 1.0 };
        let v = distance_volume(settings.volume, dist / hear);
        if v <= 0.01 {
            continue;
        }
        let h = bank
            .0
            .entry(s.what)
            .or_insert_with(|| sounds.add(SynthSound::from_i16(&synth(&spec_for(s.what), RATE))))
            .clone();
        commands.spawn((
            AudioPlayer::<SynthSound>(h),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(v)),
        ));
    }
}

#[derive(Component)]
pub struct WeatherLoop {
    rain: bool,
}

/// Bucles de lluvia y viento (se crean al entrar en el mundo).
pub fn spawn_loops(mut commands: Commands, mut sounds: ResMut<Assets<SynthSound>>) {
    for rain in [true, false] {
        let spec = SynthSpec {
            wave: Wave::Noise,
            pitch: if rain { 900.0 } else { 70.0 },
            secs: 4.0,
            sweep: 1.0,
            vibrato: 0.0,
        };
        // Bucle sin envolvente: se quita la caída para que empalme.
        let mut s = synth(&spec, RATE);
        let flat = synth(
            &SynthSpec {
                secs: 4.0,
                ..spec.clone()
            },
            RATE,
        );
        let n = s.len();
        for i in 0..n {
            let fade = ((i.min(n - i)) as f32 / (RATE as f32 * 0.25)).min(1.0);
            s[i] = (flat[i] as f32 * fade + flat[(i + n / 2) % n] as f32 * (1.0 - fade)) as i16;
        }
        let h = sounds.add(SynthSound::from_i16(&s));
        commands.spawn((
            WeatherLoop { rain },
            AudioPlayer::<SynthSound>(h),
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
        ));
    }
}

pub fn despawn_loops(mut commands: Commands, q: Query<Entity, With<WeatherLoop>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

pub fn update_loops(
    settings: Res<Settings>,
    ex: Option<Res<WorldExtras>>,
    me: Option<Single<&WorldPos, With<Player>>>,
    mut q: Query<(&WeatherLoop, &mut AudioSink)>,
) {
    let (Some(ex), Some(me)) = (ex, me) else {
        return;
    };
    let high = ((me.pos.y - 120.0) / 80.0).clamp(0.0, 1.0) as f32;
    for (l, mut sink) in &mut q {
        let v = if l.rain {
            ex.weather.rain * 0.45
        } else {
            (ex.weather.thunder * 0.4 + high * 0.25).min(0.5)
        };
        sink.set_volume(Volume::Linear(v * settings.volume));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use survivalforest_core::mob::{mob_by_key, mob_kind};

    #[test]
    fn wav_header_is_valid() {
        let s = vec![0i16, 1000, -1000, 32767];
        let b = wav(&s, 22_050);
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(&b[8..12], b"WAVE");
        assert_eq!(&b[12..16], b"fmt ");
        assert_eq!(&b[36..40], b"data");
        assert_eq!(b.len(), 44 + s.len() * 2);
        assert_eq!(
            u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize,
            b.len() - 8
        );
        assert_eq!(
            u32::from_le_bytes(b[40..44].try_into().unwrap()) as usize,
            s.len() * 2
        );
        assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 22_050);
    }

    #[test]
    fn call_lasts_as_specified_and_does_not_clip() {
        for def in survivalforest_core::mob::mob_kinds() {
            let spec = call_spec(def.kind);
            let s = synth(&spec, 22_050);
            assert_eq!(
                s.len(),
                (spec.secs * 22_050.0).round() as usize,
                "{}",
                def.key
            );
            let clipped = s.iter().filter(|v| v.unsigned_abs() >= 32_767).count();
            assert!(clipped * 100 <= s.len(), "{} satura", def.key);
            assert!(
                s.iter().any(|v| v.unsigned_abs() > 3000),
                "{} se oye",
                def.key
            );
        }
    }

    #[test]
    fn species_sound_different() {
        let a = synth(&call_spec(mob_by_key("paramo_cow").unwrap()), 22_050);
        let b = synth(&call_spec(mob_by_key("hen").unwrap()), 22_050);
        assert_ne!(a, b);
        assert_eq!(mob_kind(mob_by_key("hen").unwrap()).call.wave, "square");
    }
}

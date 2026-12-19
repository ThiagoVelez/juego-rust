//! Reglas puras del multijugador por LAN: préstamo de baúles y hornos, validación de
//! ediciones de los clientes, recogida de objetos y guardado de los jugadores remotos.

use crate::drops::GroundItems;
use crate::edit::{can_break, can_place};
use crate::inventory::ItemStack;
use crate::persist::SurvivalSave;
use crate::physics::{Aabb, EYE_HEIGHT};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use survivalforest_core::block::BlockId;
use survivalforest_core::item::ItemId;
use survivalforest_core::{BlockPos, ChunkPos, GameMode};
use survivalforest_world::ChunkAccess;
use survivalforest_world::save::{PlayerSave, ron_read, ron_write};

/// Identificador de una conexión (el mismo número que usa el crate de red).
pub type Conn = u32;

/// Alcance de un jugador para romper o poner, en bloques, desde los ojos al centro del bloque.
pub const REACH: f64 = 6.0;
/// Distancia máxima para recoger un objeto del suelo por la red.
pub const PICKUP_RANGE: f64 = 2.0;

/// Baúles y hornos prestados: quién tiene abierto cada uno.
#[derive(Clone, Debug, Default)]
pub struct ContainerLocks(HashMap<BlockPos, Conn>);

impl ContainerLocks {
    /// Lo toma prestado si está libre o ya era suyo.
    pub fn try_open(&mut self, pos: BlockPos, conn: Conn) -> bool {
        match self.0.get(&pos) {
            Some(&c) if c != conn => false,
            _ => {
                self.0.insert(pos, conn);
                true
            }
        }
    }

    /// Lo devuelve. Solo cuenta si lo tenía esa conexión.
    pub fn close(&mut self, pos: BlockPos, conn: Conn) -> bool {
        if self.0.get(&pos) == Some(&conn) {
            self.0.remove(&pos);
            true
        } else {
            false
        }
    }

    /// Una conexión se fue: libera todo lo que tenía y dice qué era.
    pub fn drop_conn(&mut self, conn: Conn) -> Vec<BlockPos> {
        let freed: Vec<BlockPos> = self
            .0
            .iter()
            .filter(|&(_, &c)| c == conn)
            .map(|(&p, _)| p)
            .collect();
        for p in &freed {
            self.0.remove(p);
        }
        freed
    }

    pub fn holder(&self, pos: BlockPos) -> Option<Conn> {
        self.0.get(&pos).copied()
    }

    /// Un bloque prestado se rompió: se olvida el préstamo.
    pub fn forget(&mut self, pos: BlockPos) {
        self.0.remove(&pos);
    }
}

/// ¿Puede un jugador remoto con los pies en `player` romper (o poner, si `place`) en `pos`?
/// Alcance de hasta 6 bloques, columna cargada y las mismas reglas que el jugador local.
pub fn validate_edit(player: DVec3, pos: BlockPos, place: bool, w: &impl ChunkAccess) -> bool {
    let eye = player + DVec3::Y * EYE_HEIGHT;
    let center = DVec3::new(pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5);
    if eye.distance(center) > REACH {
        return false;
    }
    if place {
        let body = Aabb::sized(player, 0.6, 1.8);
        can_place(w, pos, &body).is_ok()
    } else {
        can_break(w, pos).is_ok()
    }
}

/// Saca del suelo el objeto `id` si está a menos de 2 bloques de `at`. Solo lo recibe el
/// primero que lo pide: después ya no existe.
pub fn pickup(items: &mut GroundItems, id: u64, at: DVec3) -> Option<ItemStack> {
    let i = items.0.iter().position(|it| it.id == id)?;
    let it = &items.0[i];
    if it.stack.is_none() || it.pos.distance(at).min(it.pos.distance(at + DVec3::Y)) > PICKUP_RANGE
    {
        return None;
    }
    items.0.remove(i).stack
}

/// Un jugador remoto, como lo ve el anfitrión.
#[derive(Clone, Debug)]
pub struct RemotePlayer {
    pub conn: Conn,
    pub id: u32,
    pub name: String,
    pub pos: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    pub held: Option<ItemId>,
    pub mode: GameMode,
    pub flying: bool,
    pub alive: bool,
    pub last_save: PlayerSaveFull,
}

/// Lo guardado de un jugador remoto: lo mismo que el jugador local más su supervivencia.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerSaveFull {
    pub player: PlayerSave,
    #[serde(default)]
    pub survival: SurvivalSave,
}

/// `players/<nombre>.ron`, o None si el nombre no sirve como archivo.
fn remote_path(dir: &Path, name: &str) -> Option<PathBuf> {
    let ok = !name.is_empty()
        && name.chars().count() <= 16
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '_' || c == '-');
    ok.then(|| dir.join("players").join(format!("{name}.ron")))
}

pub fn save_remote(dir: &Path, name: &str, s: &PlayerSaveFull) -> io::Result<()> {
    let path = remote_path(dir, name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "nombre de jugador"))?;
    std::fs::create_dir_all(dir.join("players"))?;
    ron_write(&path, s)
}

pub fn load_remote(dir: &Path, name: &str) -> Option<PlayerSaveFull> {
    ron_read(&remote_path(dir, name)?).ok()
}

/// Ediciones que llegan (en `Blocks`) para una columna ya pedida al anfitrión pero aún no
/// recibida. Se guardan y se aplican al insertarla, para no perder ninguna.
#[derive(Clone, Debug, Default)]
pub struct PendingEdits {
    waiting: HashMap<ChunkPos, Vec<(BlockPos, BlockId)>>,
}

impl PendingEdits {
    /// Se pidió la columna `c`: desde ahora sus ediciones se guardan hasta que llegue.
    pub fn requested(&mut self, c: ChunkPos) {
        self.waiting.entry(c).or_default();
    }

    /// `true` si la edición se guardó (su columna está pedida y sin recibir).
    pub fn edit(&mut self, pos: BlockPos, b: BlockId) -> bool {
        match self.waiting.get_mut(&pos.chunk()) {
            Some(v) => {
                v.retain(|(p, _)| *p != pos);
                v.push((pos, b));
                true
            }
            None => false,
        }
    }

    /// Llegó la columna: devuelve sus ediciones guardadas y deja de esperarla.
    pub fn take(&mut self, c: ChunkPos) -> Vec<(BlockPos, BlockId)> {
        self.waiting.remove(&c).unwrap_or_default()
    }

    pub fn waiting_count(&self) -> usize {
        self.waiting.len()
    }

    pub fn is_waiting(&self, c: ChunkPos) -> bool {
        self.waiting.contains_key(&c)
    }

    /// La columna se descargó antes de llegar: se olvida.
    pub fn forget(&mut self, c: ChunkPos) {
        self.waiting.remove(&c);
    }
}

/// Algo que se puede mezclar entre dos instantáneas.
pub trait Lerp: Clone {
    fn lerp(&self, o: &Self, t: f64) -> Self;
}

impl Lerp for DVec3 {
    fn lerp(&self, o: &Self, t: f64) -> Self {
        DVec3::lerp(*self, *o, t)
    }
}

/// Retraso con el que se dibujan las cosas remotas, en segundos.
pub const INTERP_DELAY: f64 = 0.1;
const INTERP_KEEP: usize = 8;

/// Interpolación entre instantáneas, dibujando 100 ms en el pasado.
#[derive(Clone, Debug)]
pub struct Interp<T> {
    snaps: std::collections::VecDeque<(f64, T)>,
}

impl<T> Default for Interp<T> {
    fn default() -> Self {
        Interp {
            snaps: std::collections::VecDeque::new(),
        }
    }
}

impl<T: Lerp> Interp<T> {
    pub fn push(&mut self, t: f64, v: T) {
        if self.snaps.back().is_some_and(|(last, _)| t < *last) {
            return;
        }
        self.snaps.push_back((t, v));
        while self.snaps.len() > INTERP_KEEP {
            self.snaps.pop_front();
        }
    }

    pub fn len(&self) -> usize {
        self.snaps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.snaps.is_empty()
    }

    /// Valor en `now - 0,1 s`. Antes de la primera instantánea, la primera; después de la
    /// última, la última.
    pub fn sample(&self, now: f64) -> Option<T> {
        let t = now - INTERP_DELAY;
        let (t0, first) = self.snaps.front()?;
        if t <= *t0 {
            return Some(first.clone());
        }
        for w in self.snaps.iter().collect::<Vec<_>>().windows(2) {
            let ((ta, a), (tb, b)) = (w[0], w[1]);
            if t <= *tb {
                let span = (tb - ta).max(1e-9);
                return Some(a.lerp(b, ((t - ta) / span).clamp(0.0, 1.0)));
            }
        }
        self.snaps.back().map(|(_, v)| v.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drops::GroundItems;
    use crate::inventory::ItemStack;
    use crate::persist::SurvivalSave;
    use crate::testworld::{flat, put};
    use glam::DVec3;
    use survivalforest_core::block::{AIR, STONE};
    use survivalforest_core::item::item_by_key;
    use survivalforest_core::{BlockPos, ChunkPos};
    use survivalforest_world::save::PlayerSave;

    #[test]
    fn container_lock_exclusive() {
        let mut l = ContainerLocks::default();
        let p = BlockPos::new(1, 2, 3);
        assert!(l.try_open(p, 1));
        assert!(!l.try_open(p, 2), "otro jugador no lo puede abrir");
        assert!(l.try_open(p, 1), "quien lo tiene puede volver a abrirlo");
        assert!(!l.close(p, 2), "solo lo cierra quien lo tiene");
        assert!(l.close(p, 1));
        assert!(l.try_open(p, 2));
    }

    #[test]
    fn dropped_conn_releases_locks() {
        let mut l = ContainerLocks::default();
        let a = BlockPos::new(0, 61, 0);
        let b = BlockPos::new(5, 61, 5);
        let c = BlockPos::new(9, 61, 9);
        assert!(l.try_open(a, 7));
        assert!(l.try_open(b, 7));
        assert!(l.try_open(c, 8));
        let mut freed = l.drop_conn(7);
        freed.sort_by_key(|p| p.x);
        assert_eq!(freed, vec![a, b]);
        assert!(l.try_open(a, 8));
        assert!(!l.try_open(c, 9), "lo de otro jugador sigue prestado");
    }

    #[test]
    fn edit_too_far_rejected() {
        let w = flat(1, 60, STONE);
        let player = DVec3::new(0.5, 61.0, 0.5);
        assert!(validate_edit(player, BlockPos::new(3, 60, 0), false, &w));
        assert!(!validate_edit(player, BlockPos::new(9, 60, 0), false, &w));
        assert!(
            !validate_edit(player, BlockPos::new(100, 60, 0), false, &w),
            "columna sin cargar"
        );
    }

    #[test]
    fn place_into_occupied_rejected() {
        let mut w = flat(1, 60, STONE);
        let player = DVec3::new(0.5, 61.0, 0.5);
        assert!(validate_edit(player, BlockPos::new(3, 61, 0), true, &w));
        put(&mut w, 3, 61, 0, STONE);
        assert!(!validate_edit(player, BlockPos::new(3, 61, 0), true, &w));
        assert!(
            !validate_edit(player, BlockPos::new(0, 61, 0), true, &w),
            "dentro del propio jugador"
        );
    }

    fn coal() -> ItemStack {
        ItemStack::new(item_by_key("coal").unwrap(), 3)
    }

    #[test]
    fn pickup_only_once() {
        let mut g = GroundItems::default();
        g.spawn(DVec3::new(1.0, 61.0, 1.0), coal(), 300.0);
        let id = g.0[0].id;
        let at = DVec3::new(1.5, 61.0, 1.0);
        assert_eq!(pickup(&mut g, id, at), Some(coal()));
        assert_eq!(pickup(&mut g, id, at), None, "el segundo no lo recibe");
        assert!(g.0.is_empty());
    }

    #[test]
    fn pickup_too_far_ignored() {
        let mut g = GroundItems::default();
        g.spawn(DVec3::new(1.0, 61.0, 1.0), coal(), 300.0);
        let id = g.0[0].id;
        assert_eq!(pickup(&mut g, id, DVec3::new(5.0, 61.0, 1.0)), None);
        assert_eq!(g.0.len(), 1, "sigue en el suelo");
        assert_eq!(pickup(&mut g, id + 999, DVec3::new(1.0, 61.0, 1.0)), None);
    }

    #[test]
    fn edit_before_column_is_kept() {
        let mut pe = PendingEdits::default();
        let c = ChunkPos::new(2, -1);
        pe.requested(c);
        let a = BlockPos::new(33, 70, -5);
        let b = BlockPos::new(34, 71, -6);
        assert!(pe.edit(a, STONE));
        assert!(pe.edit(b, AIR));
        assert!(pe.edit(a, AIR), "la última edición del mismo bloque manda");
        let got = pe.take(c);
        assert_eq!(got, vec![(b, AIR), (a, AIR)]);
        assert!(pe.take(c).is_empty(), "solo se entregan una vez");
    }

    #[test]
    fn edit_after_column_not_buffered() {
        let mut pe = PendingEdits::default();
        let c = ChunkPos::new(0, 0);
        pe.requested(c);
        assert!(pe.take(c).is_empty());
        assert!(
            !pe.edit(BlockPos::new(1, 70, 1), STONE),
            "ya recibida: se aplica directo"
        );
        assert!(
            !pe.edit(BlockPos::new(500, 70, 1), STONE),
            "columna no pedida: se ignora"
        );
    }

    #[test]
    fn interp_between_snapshots() {
        let mut i = Interp::default();
        assert_eq!(i.sample(1.0), None);
        i.push(1.0, DVec3::ZERO);
        i.push(1.1, DVec3::new(10.0, 0.0, 0.0));
        let v = i.sample(1.15).unwrap();
        assert!((v.x - 5.0).abs() < 1e-9, "{v}");
        let v = i.sample(1.05).unwrap();
        assert_eq!(v, DVec3::ZERO, "antes de la primera se queda en la primera");
    }

    #[test]
    fn interp_holds_last() {
        let mut i = Interp::default();
        for k in 0..20 {
            i.push(k as f64 * 0.1, DVec3::new(k as f64, 0.0, 0.0));
        }
        assert_eq!(i.sample(50.0), Some(DVec3::new(19.0, 0.0, 0.0)));
        assert!(i.len() <= 8, "guarda pocas instantáneas");
    }

    #[test]
    fn remote_save_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load_remote(d.path(), "Ana"), None);
        let mut s = PlayerSaveFull {
            player: PlayerSave {
                pos: [1.5, 70.0, -2.0],
                yaw: 0.3,
                pitch: -0.1,
                flying: false,
            },
            survival: SurvivalSave::default(),
        };
        s.survival.inventory.add(coal());
        save_remote(d.path(), "Ana", &s).unwrap();
        assert!(d.path().join("players").join("Ana.ron").exists());
        assert_eq!(load_remote(d.path(), "Ana"), Some(s));
        assert_eq!(
            load_remote(d.path(), "../Ana"),
            None,
            "nombres raros no salen de la carpeta"
        );
    }
}

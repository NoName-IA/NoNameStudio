//! Biblioteca de canciones de MixEngine: recuerda el tempo, la tonalidad y la duración de cada
//! canción ya analizada (en `biblioteca.json`, dentro de la carpeta de datos), y analiza en
//! segundo plano las canciones de una carpeta que todavía no se conocen.
//!
//! Cada entrada guarda también el tamaño y la fecha del archivo: si la canción cambió en el disco,
//! la entrada ya no vale y se vuelve a analizar.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

use serde::{Deserialize, Serialize};

/// Nombre del archivo donde se guarda la biblioteca.
pub const ARCHIVO: &str = "biblioteca.json";

/// Lo que se sabe de una canción.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Ficha {
    pub bpm: f32,
    /// tonalidad, por ejemplo «La menor · 8A» («—» si no se pudo saber)
    pub tono: String,
    /// segundos
    pub dur: f64,
    /// tamaño en bytes y fecha de modificación (segundos) del archivo cuando se analizó
    pub tam: u64,
    pub fecha: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Biblioteca {
    fichas: HashMap<String, Ficha>,
    #[serde(skip)]
    sucia: bool,
}

/// Tamaño y fecha de un archivo (None si no existe).
fn huella(ruta: &Path) -> Option<(u64, u64)> {
    let m = std::fs::metadata(ruta).ok()?;
    let fecha = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    Some((m.len(), fecha))
}

impl Biblioteca {
    /// Lee la biblioteca de la carpeta de datos (vacía si no hay o está dañada).
    pub fn abrir(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join(ARCHIVO)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    /// La escribe si cambió desde la última vez.
    pub fn guardar(&mut self, dir: &Path) {
        if !self.sucia {
            return;
        }
        if let Ok(s) = serde_json::to_string(self) {
            let _ = std::fs::create_dir_all(dir);
            let tmp = dir.join(format!("{ARCHIVO}.tmp"));
            if std::fs::write(&tmp, s).is_ok() && std::fs::rename(&tmp, dir.join(ARCHIVO)).is_ok() {
                self.sucia = false;
            }
        }
    }

    /// La ficha de una canción, si sigue siendo el mismo archivo que se analizó.
    pub fn ficha(&self, ruta: &Path) -> Option<&Ficha> {
        let f = self.fichas.get(&ruta.to_string_lossy().to_string())?;
        let (tam, fecha) = huella(ruta)?;
        (f.tam == tam && f.fecha == fecha).then_some(f)
    }

    /// Anota lo que se sabe de una canción (se ignora si el archivo no existe).
    pub fn anotar(&mut self, ruta: &Path, bpm: f32, tono: &str, dur: f64) {
        let Some((tam, fecha)) = huella(ruta) else { return };
        let f = Ficha { bpm, tono: tono.to_string(), dur, tam, fecha };
        let k = ruta.to_string_lossy().to_string();
        if self.fichas.get(&k) != Some(&f) {
            self.fichas.insert(k, f);
            self.sucia = true;
        }
    }

    pub fn len(&self) -> usize {
        self.fichas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fichas.is_empty()
    }
}

/// Resultado del análisis en segundo plano de una canción.
pub struct Analizada {
    pub ruta: PathBuf,
    pub bpm: f32,
    pub tono: String,
    pub dur: f64,
}

/// Trabajo en segundo plano que analiza una lista de canciones de a una. Se cancela solo al
/// soltarlo (por ejemplo al cambiar de carpeta).
pub struct Analizador {
    pub rx: mpsc::Receiver<Analizada>,
    pub carpeta: PathBuf,
    pub total: usize,
    pub hechas: usize,
    cancelar: Arc<AtomicBool>,
}

impl Drop for Analizador {
    fn drop(&mut self) {
        self.cancelar.store(true, Ordering::Relaxed);
    }
}

/// Tempo y tonalidad (sin la onda, que solo hace falta en un plato).
pub fn tempo_y_tono(b: &crate::media::Buf) -> (f32, String) {
    let bpm = crate::analisis::detectar_tempo(b).unwrap_or(120.0);
    let tono = crate::analisis::detectar_tono(b).map(|(t, m, _)| crate::dj::nombre_tono(t, m)).unwrap_or_else(|| "—".into());
    (bpm, tono)
}

/// Arranca el análisis de `rutas` (las de `carpeta`) en un hilo aparte, con poca prioridad: una
/// canción a la vez y una pausa corta entre canción y canción.
pub fn analizar_en_fondo(carpeta: PathBuf, rutas: Vec<PathBuf>) -> Analizador {
    let (tx, rx) = mpsc::channel();
    let cancelar = Arc::new(AtomicBool::new(false));
    let c2 = cancelar.clone();
    let total = rutas.len();
    std::thread::spawn(move || {
        for ruta in rutas {
            if c2.load(Ordering::Relaxed) {
                return;
            }
            if let Ok(b) = crate::media::decode(&ruta) {
                if c2.load(Ordering::Relaxed) {
                    return;
                }
                let (bpm, tono) = tempo_y_tono(&b);
                let dur = b.secs() as f64;
                if tx.send(Analizada { ruta, bpm, tono, dur }).is_err() {
                    return;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    });
    Analizador { rx, carpeta, total, hechas: 0, cancelar }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn recuerda_y_olvida_si_cambia_el_archivo() {
        let dir = std::env::temp_dir().join(format!("nns_biblio_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cancion = dir.join("cancion.wav");
        std::fs::write(&cancion, b"uno").unwrap();
        let mut b = Biblioteca::default();
        b.anotar(&cancion, 124.0, "La menor · 8A", 200.0);
        b.guardar(&dir);
        let b2 = Biblioteca::abrir(&dir);
        assert_eq!(b2.ficha(&cancion).map(|f| f.bpm), Some(124.0));
        // otro tamaño: ya no vale
        std::fs::write(&cancion, b"otro contenido").unwrap();
        assert!(b2.ficha(&cancion).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

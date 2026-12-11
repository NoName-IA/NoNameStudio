//! NN Banco: 128 instrumentos reales más una batería, del banco General MIDI «GeneralUser GS»
//! (S. Christian Collins, licencia que permite usarlo e incluirlo en programas: ver
//! `assets/banco/LICENCIA-GeneralUser-GS.txt`), tocados con rustysynth.
//!
//! El banco va dentro de la app (funciona sin internet) y se lee la primera vez que hace falta, en
//! otro hilo: el hilo de audio nunca lo lee.
use crate::engine::Ev;
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::sync::{Arc, OnceLock};

static BANCO: &[u8] = include_bytes!("../../../assets/banco/GeneralUser-GS.sf2");
static FUENTE: OnceLock<Option<Arc<SoundFont>>> = OnceLock::new();

/// El banco, leyéndolo si todavía no se leyó (tarda un momento: no llamar en el hilo de audio).
pub fn fuente() -> Option<Arc<SoundFont>> {
    FUENTE.get_or_init(|| SoundFont::new(&mut std::io::Cursor::new(BANCO)).ok().map(Arc::new)).clone()
}

/// El banco si ya está leído (para el hilo de audio).
pub fn lista() -> Option<Arc<SoundFont>> {
    FUENTE.get().cloned().flatten()
}

/// Empieza a leer el banco en otro hilo (si no está leído).
pub fn cargar_de_fondo() {
    if FUENTE.get().is_none() {
        std::thread::spawn(|| {
            fuente();
        });
    }
}

/// Programa de la batería (canal 10 de General MIDI).
pub const KIT: u16 = 128;

/// Nombres de los instrumentos (los 128 de General MIDI y la batería).
pub const NOMBRES: [&str; 129] = [
    "Piano de cola", "Piano brillante", "Piano eléctrico de cola", "Piano de bar", "Piano eléctrico (Rhodes)", "Piano eléctrico FM", "Clavecín", "Clavinet",
    "Celesta", "Glockenspiel", "Caja de música", "Vibráfono", "Marimba", "Xilófono", "Campanas tubulares", "Dulcémele",
    "Órgano Hammond", "Órgano de percusión", "Órgano de rock", "Órgano de iglesia", "Armonio", "Acordeón", "Armónica", "Bandoneón",
    "Guitarra de nylon", "Guitarra acústica", "Guitarra eléctrica de jazz", "Guitarra eléctrica limpia", "Guitarra eléctrica apagada", "Guitarra saturada", "Guitarra distorsionada", "Armónicos de guitarra",
    "Bajo acústico", "Bajo eléctrico (dedos)", "Bajo eléctrico (púa)", "Bajo sin trastes", "Bajo slap 1", "Bajo slap 2", "Bajo sintetizado 1", "Bajo sintetizado 2",
    "Violín", "Viola", "Violonchelo", "Contrabajo", "Cuerdas en trémolo", "Cuerdas en pizzicato", "Arpa", "Timbales de orquesta",
    "Cuerdas", "Cuerdas lentas", "Cuerdas sintetizadas 1", "Cuerdas sintetizadas 2", "Coro «aah»", "Voces «uuh»", "Voz sintetizada", "Golpe de orquesta",
    "Trompeta", "Trombón", "Tuba", "Trompeta con sordina", "Corno francés", "Sección de metales", "Metales sintetizados 1", "Metales sintetizados 2",
    "Saxo soprano", "Saxo alto", "Saxo tenor", "Saxo barítono", "Oboe", "Corno inglés", "Fagot", "Clarinete",
    "Flautín", "Flauta", "Flauta dulce", "Flauta de pan", "Botella soplada", "Shakuhachi", "Silbido", "Ocarina",
    "Melodía cuadrada", "Melodía de sierra", "Melodía de calíope", "Melodía soplada", "Melodía de charango", "Melodía de voz", "Melodía en quintas", "Melodía con bajo",
    "Pad new age", "Pad cálido", "Pad polifónico", "Pad de coro", "Pad de arco", "Pad metálico", "Pad de halo", "Pad de barrido",
    "Lluvia", "Banda sonora", "Cristal", "Atmósfera", "Brillo", "Duendes", "Ecos", "Ciencia ficción",
    "Sitar", "Banjo", "Shamisen", "Koto", "Kalimba", "Gaita", "Violín folk", "Shehnai",
    "Campanilla", "Agogó", "Tambor de acero", "Caja china", "Taiko", "Tom melódico", "Tambor sintetizado", "Platillo al revés",
    "Ruido de trastes", "Respiración", "Olas del mar", "Pájaros", "Teléfono", "Helicóptero", "Aplausos", "Disparo",
    "Batería",
];

/// Familias (de 8 en 8) para el menú.
pub const FAMILIAS: [&str; 16] = [
    "Pianos", "Percusión afinada", "Órganos", "Guitarras", "Bajos", "Cuerdas solistas", "Cuerdas y coros", "Metales",
    "Saxos y maderas", "Flautas", "Melodías de sintetizador", "Pads", "Efectos de sintetizador", "Del mundo", "Percusión", "Efectos de sonido",
];

pub fn nombre(p: u16) -> &'static str {
    NOMBRES.get(p as usize).copied().unwrap_or("Piano de cola")
}

/// Un instrumento del banco sonando en un canal.
pub struct Banco {
    s: Synthesizer,
    pub prog: u16,
}

impl Banco {
    /// None si el banco todavía no está leído.
    pub fn new(sr: f32, prog: u16) -> Option<Self> {
        Self::con_voces(sr, prog, 64)
    }

    /// Como `new`, con más voces (el piano en vivo con «Mantener» deja muchas notas sonando).
    pub fn con_voces(sr: f32, prog: u16, voces: usize) -> Option<Self> {
        let f = lista()?;
        let mut st = SynthesizerSettings::new(sr.round() as i32);
        // la reverb y el coro los pone el canal (envíos del mixer)
        st.enable_reverb_and_chorus = false;
        st.maximum_polyphony = voces;
        let mut s = Synthesizer::new(&f, &st).ok()?;
        // sale bajo (unos −17 dB de pico): se sube al nivel de los otros instrumentos
        s.set_master_volume(1.4);
        let mut b = Banco { s, prog: u16::MAX };
        b.programa(prog);
        Some(b)
    }

    fn canal(&self) -> i32 {
        if self.prog >= KIT {
            9
        } else {
            0
        }
    }

    /// Cambia de instrumento (suelta lo que suena).
    pub fn programa(&mut self, p: u16) {
        let p = p.min(KIT);
        if p == self.prog {
            return;
        }
        self.s.note_off_all(true);
        self.prog = p;
        if p < KIT {
            self.s.process_midi_message(0, 0xC0, p as i32, 0);
        }
    }

    fn evento(&mut self, e: &Ev) {
        let ch = self.canal();
        if e.on {
            let v = (e.vel.clamp(0.0, 1.0) * 127.0).round().max(1.0) as i32;
            self.s.note_on(ch, e.note as i32, v);
        } else {
            self.s.note_off(ch, e.note as i32);
        }
    }

    /// Escribe `l` y `r` (llegan en cero) tocando los eventos en su lugar dentro del bloque.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], ev: &[Ev]) {
        let n = l.len().min(r.len());
        let mut hecho = 0usize;
        for e in ev {
            let at = (e.at as usize).min(n);
            if at > hecho {
                self.s.render(&mut l[hecho..at], &mut r[hecho..at]);
                hecho = at;
            }
            self.evento(e);
        }
        if hecho < n {
            self.s.render(&mut l[hecho..n], &mut r[hecho..n]);
        }
    }

    /// Suelta todo (al parar).
    pub fn soltar(&mut self) {
        self.s.note_off_all(false);
    }
}

/// Toca unas notas fuera de tiempo real (para elegir el instrumento que más se parece a una pista).
/// `notas`: (segundo de inicio, segundo de fin, nota MIDI, fuerza 0..1). Devuelve audio mono.
pub fn tocar(prog: u16, notas: &[(f32, f32, u8, f32)], dur: f32, sr: f32) -> Option<Vec<f32>> {
    fuente()?;
    let mut b = Banco::new(sr, prog)?;
    let total = (dur * sr) as usize;
    let mut ev: Vec<(usize, Ev)> = vec![];
    for &(t0, t1, m, v) in notas {
        let a = (t0.max(0.0) * sr) as usize;
        let z = ((t1.max(t0 + 0.02)) * sr) as usize;
        if a >= total {
            continue;
        }
        ev.push((a, Ev { at: 0, on: true, note: m, vel: v }));
        ev.push((z.min(total), Ev { at: 0, on: false, note: m, vel: 0.0 }));
    }
    ev.sort_by_key(|e| (e.0, e.1.on));
    let mut l = vec![0f32; total];
    let mut r = vec![0f32; total];
    let mut hecho = 0;
    for (at, e) in &ev {
        let at = (*at).min(total);
        if at > hecho {
            b.s.render(&mut l[hecho..at], &mut r[hecho..at]);
            hecho = at;
        }
        b.evento(e);
    }
    if hecho < total {
        b.s.render(&mut l[hecho..], &mut r[hecho..]);
    }
    Some(l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect())
}

//! MixEngine: el motor de dos platos para mezclar canciones en vivo. Corre en el hilo de audio,
//! después del estudio, y suma lo suyo a la salida. La interfaz le habla con `enviar(DjCmd)` y lee
//! posiciones y niveles de `estado()`; nunca toma el candado del motor (solo el hilo de audio lo usa),
//! así el sonido no se corta aunque la interfaz esté ocupada. El motor vive aparte del de la canción:
//! si el audio se reconecta, los platos siguen cargados.
use crate::dsp::{Biquad, FType, Reverb};
use crate::media::Buf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

pub const PLATOS: usize = 2;
/// efectos por plato
pub const EFECTOS: [&str; 10] = ["Eco", "Flanger", "Filtro", "Cortar", "Reverb", "Crusher", "Phaser", "Ping-pong", "Wah", "Ruido"];
pub const N_FX: usize = EFECTOS.len();
/// Patrones de scratch de los pads: (nombre, patrón). En el patrón cada punto separa un tiempo; las
/// letras son a qué distancia del punto de partida va la mano (A = el punto, B = 1/8 de tiempo, C =
/// 2/8…), repartidas parejo dentro del tiempo; mayúscula = crossfader abierto (suena), minúscula =
/// cerrado; un menos delante va hacia atrás del punto. Un tiempo vacío sigue sonando normal.
pub const PATRONES: [(&str, &str); 16] = [
    ("BABY SCR 1", "CADA.EAEA"),
    ("BABY SCR 2", "DADA.EaDA"),
    ("1x Flares", "DgKGdA.DgKGdA"),
    ("BACKSPIN", ".-Z"),
    ("SCR 1", "CgFGFaCc.DgFaCeDE"),
    ("SCR 2", "DaDa.CeDbCbCa"),
    ("SCR 3", "EcED.FgFdEhGe"),
    ("SCR 4", "CeCaCeba.DfaEga"),
    ("BABY SCR 3", "CADa.CADA"),
    ("BABY SCR 4", "DADA.cADA"),
    ("2x Flares", "DfIkN.JhFdA"),
    ("CUTS", "DeBaDeBa.DeBaDeBa"),
    ("SCR 5", "CdFD.FcDbDaCa"),
    ("SCR 6", "CaDa.EaDA."),
    ("DISCO", "EAaa.EAaa.EAaa.EAaa"),
    ("CHIRP FLARE", "dAeA.DgJGdA.DgJGdA.DaEa"),
];
/// Un tramo de un patrón de scratch: de `t0` a `t1` (en tiempos) la mano va de `a` a `b` (en tiempos
/// desde el punto de partida); `abierto` = se oye.
#[derive(Clone, Copy, Debug)]
pub struct Tramo {
    pub t0: f64,
    pub t1: f64,
    pub a: f64,
    pub b: f64,
    pub abierto: bool,
}
/// Lee un patrón de scratch (ver `PATRONES`).
/// Pautas de la cuadrícula: el compás se parte en 16 trozos de 1/4 de tiempo y cada trozo suena
/// desde este lugar del compás (en tiempos). Así la canción se reordena a sí misma al ritmo.
pub const PAUTAS: [[f32; 16]; 4] = [
    [0.0, 0.25, 0.5, 0.25, 1.0, 1.25, 1.5, 1.75, 1.25, 2.25, 2.25, 2.75, 2.25, 3.25, 3.5, 3.25],
    [0.0, 0.25, 0.0, 0.0, 1.0, 1.0, 1.5, 1.25, 2.0, 2.25, 2.5, 2.0, 3.0, 3.25, 3.5, 3.25],
    [0.0, 0.0, 0.0, 0.0, 1.0, 1.25, 1.0, 1.75, 2.0, 2.25, 2.0, 2.0, 3.0, 3.25, 3.0, 3.75],
    [0.0, 0.25, 0.5, 0.0, 1.0, 1.25, 1.0, 1.0, 2.0, 2.25, 2.0, 2.75, 2.5, 3.0, 3.0, 3.0],
];

pub fn leer_patron(s: &str) -> Vec<Tramo> {
    const PASO: f64 = 1.0 / 8.0;
    let mut v = Vec::new();
    let mut donde = 0.0f64;
    for (beat, parte) in s.split('.').enumerate() {
        let t = beat as f64;
        // marcas de este tiempo: (distancia, se oye)
        let mut marcas = Vec::new();
        let mut menos = false;
        for c in parte.chars() {
            if c == '-' {
                menos = true;
            } else if c.is_ascii_alphabetic() {
                let d = (c.to_ascii_uppercase() as u8 - b'A') as f64 * PASO;
                marcas.push((if menos { -d } else { d }, c.is_ascii_uppercase()));
                menos = false;
            }
        }
        if marcas.is_empty() {
            // tiempo vacío: la canción sigue normal
            v.push(Tramo { t0: t, t1: t + 1.0, a: donde, b: donde + 1.0, abierto: true });
            donde += 1.0;
            continue;
        }
        let n = marcas.len() as f64;
        for (k, (d, abierto)) in marcas.into_iter().enumerate() {
            v.push(Tramo { t0: t + k as f64 / n, t1: t + (k + 1) as f64 / n, a: donde, b: d, abierto });
            donde = d;
        }
    }
    v
}
/// sonidos del sampler (se arman al encender el motor)
pub const SAMPLES: [&str; 8] = ["Bocina", "Sirena", "Láser", "Impacto", "Bombo", "Aplauso", "Platillo", "Subida"];
pub const N_SAMPLES: usize = SAMPLES.len();
/// partes de una canción separada (en este orden)
pub const PARTES: [&str; 4] = ["Voz", "Batería", "Bajo", "Otros"];

/// Perillas de un plato (la interfaz manda el juego entero cuando cambia algo).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Perillas {
    /// volumen del canal (0..1): 0.5 = la canción como viene, 1 = el doble (ver `ganancia_vol`)
    pub vol: f32,
    /// ganancia de entrada (lineal, 1 = igual)
    pub gain: f32,
    /// ecualizador: graves, medios, agudos en dB (-26..+6)
    pub eq: [f32; 3],
    /// cortes del ecualizador (kill)
    pub corte: [bool; 3],
    /// filtro de una perilla: -1 = solo graves (pasa bajos), 0 = apagado, +1 = solo agudos
    pub filtro: f32,
    /// velocidad (1 = original; 1.08 = +8 %)
    pub tempo: f32,
    /// tono fijo aunque cambie la velocidad
    pub tono_fijo: bool,
    /// cambio de tono en semitonos
    pub semitonos: f32,
    /// pre-escucha por los audífonos
    pub pfl: bool,
    /// efectos encendidos y su cantidad
    pub fx: [bool; N_FX],
    pub fx_cant: [f32; N_FX],
    /// partes separadas silenciadas (voz, batería, bajo, otros)
    pub mudo: [bool; 4],
    /// slip: lo que haces encima (bucle, scratch, cue) no corre la canción; al soltar vuelve a donde iba
    pub slip: bool,
    /// tempo de la canción (para que los efectos y los bucles vayan al ritmo)
    pub bpm: f32,
    /// segundo del primer golpe (para que «Cortar» caiga en los tiempos de la canción)
    pub primer_beat: f32,
    /// al terminar la canción vuelve a empezar
    pub repetir: bool,
}
/// Lo que multiplica el volumen del canal: a la mitad la canción suena como viene; de ahí para arriba
/// sube hasta el doble (+6 dB) y para abajo baja en curva, como un fader de mezclador.
pub fn ganancia_vol(v: f32) -> f32 {
    let v = (v * 2.0).clamp(0.0, 2.0);
    if v <= 1.0 { v * v } else { v }
}

impl Default for Perillas {
    fn default() -> Self {
        Perillas { vol: 0.5, gain: 1.0, eq: [0.0; 3], corte: [false; 3], filtro: 0.0, tempo: 1.0, tono_fijo: true, semitonos: 0.0, pfl: false, fx: [false; N_FX], fx_cant: [0.5; N_FX], mudo: [false; 4], slip: false, bpm: 120.0, primer_beat: 0.0, repetir: false }
    }
}

/// Lo de la mezcla general.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mezcla {
    /// crossfader: -1 = solo el plato A, +1 = solo el B
    pub cruce: f32,
    /// curva del crossfader: 0 = suave (mezclar), 1 = corte (scratch)
    pub curva: u8,
    pub master: f32,
    /// audífonos: 0 = solo pre-escucha, 1 = solo master
    pub cue_mix: f32,
    pub audifonos: f32,
    /// una sola salida: master por la izquierda y pre-escucha por la derecha (para un cable en Y)
    pub dividir: bool,
}
impl Default for Mezcla {
    fn default() -> Self {
        Mezcla { cruce: 0.0, curva: 0, master: 0.9, cue_mix: 0.3, audifonos: 0.8, dividir: false }
    }
}

pub enum DjCmd {
    /// canción nueva en un plato (None = vaciarlo)
    Cargar { p: usize, buf: Option<Arc<Buf>> },
    /// partes separadas de la canción del plato (voz, batería, bajo, otros)
    Partes { p: usize, partes: Option<Arc<Vec<Buf>>> },
    Perillas { p: usize, k: Perillas },
    Mezcla(Mezcla),
    Tocar { p: usize, on: bool },
    /// ir a un punto (en segundos de la canción)
    Ir { p: usize, s: f64 },
    /// bucle entre dos puntos (segundos); None = quitarlo
    Bucle { p: usize, b: Option<(f64, f64)> },
    /// scratch: velocidad de la mano (1 = normal, 0 = quieto, negativo = hacia atrás); None = soltar
    Scratch { p: usize, v: Option<f32> },
    /// empujón suave al tempo (pitch bend), por ejemplo +0.04
    Empujar { p: usize, d: f32 },
    /// freno de tocadiscos (se detiene despacio)
    Frenar { p: usize },
    /// la canción suena al revés mientras esté puesto
    Reversa { p: usize, on: bool },
    /// patrón de scratch (índice de `PATRONES`): suena una vez y la canción sigue donde habría ido
    Patron { p: usize, n: u8 },
    /// pauta de la cuadrícula (índice de `PAUTAS`); None = la canción vuelve a sonar normal
    Pauta { p: usize, n: Option<u8> },
    /// pad del sampler: si está callado suena desde el principio; si suena, se calla
    Sample(usize),
    /// pone otro sonido en un pad del sampler
    AsignarSample { n: usize, buf: Arc<Buf> },
    /// escucha previa de una canción de la lista (None = callarla); suena aparte de los platos
    Previa(Option<Arc<Buf>>),
    /// grabar la mezcla
    Grabar(bool),
    /// apagar el motor (salir de MixEngine sin nada sonando)
    Dormir,
}

/// Lo que la interfaz lee del motor.
pub struct DjStatus {
    pos: [AtomicU64; PLATOS],
    pub sonando: [AtomicBool; PLATOS],
    /// patrón de scratch que está sonando en cada plato (-1 = ninguno)
    pub patron: [std::sync::atomic::AtomicI32; PLATOS],
    /// pauta de la cuadrícula puesta en cada plato (-1 = ninguna)
    pub pauta: [std::sync::atomic::AtomicI32; PLATOS],
    /// pads del sampler que están sonando
    pub sample_sonando: [AtomicBool; N_SAMPLES],
    nivel: [AtomicU32; PLATOS],
    master: [AtomicU32; 2],
    /// lo grabado se deja aquí al terminar
    pub grabado: Mutex<Option<(Vec<f32>, u32)>>,
    pub grabando: AtomicBool,
    /// segundos grabados hasta ahora
    grab_s: AtomicU32,
    /// escucha previa: segundos por donde va (negativo = callada)
    previa: AtomicU64,
}
impl DjStatus {
    pub fn pos(&self, p: usize) -> f64 {
        f64::from_bits(self.pos[p].load(Ordering::Relaxed))
    }
    /// nivel del plato (pico desde la última lectura)
    pub fn nivel(&self, p: usize) -> f32 {
        f32::from_bits(self.nivel[p].swap(0, Ordering::Relaxed))
    }
    pub fn master(&self) -> [f32; 2] {
        [f32::from_bits(self.master[0].swap(0, Ordering::Relaxed)), f32::from_bits(self.master[1].swap(0, Ordering::Relaxed))]
    }
    /// Segundos por donde va la escucha previa (None = no está sonando).
    pub fn previa(&self) -> Option<f64> {
        let s = f64::from_bits(self.previa.load(Ordering::Relaxed));
        (s >= 0.0).then_some(s)
    }
    pub fn segundos_grabados(&self) -> f32 {
        f32::from_bits(self.grab_s.load(Ordering::Relaxed))
    }
}

struct Canal {
    tx: Mutex<Sender<DjCmd>>,
    rx: Mutex<Option<Receiver<DjCmd>>>,
    motor: Mutex<Option<Motor>>,
    activo: AtomicBool,
    estado: DjStatus,
}

fn canal() -> &'static Canal {
    static C: OnceLock<Canal> = OnceLock::new();
    C.get_or_init(|| {
        let (tx, rx) = channel();
        Canal {
            tx: Mutex::new(tx),
            rx: Mutex::new(Some(rx)),
            motor: Mutex::new(None),
            activo: AtomicBool::new(false),
            estado: DjStatus {
                pos: Default::default(),
                sonando: Default::default(),
                patron: Default::default(),
                pauta: Default::default(),
                sample_sonando: Default::default(),
                nivel: Default::default(),
                master: Default::default(),
                grabado: Mutex::new(None),
                grabando: AtomicBool::new(false),
                grab_s: AtomicU32::new(0),
                previa: AtomicU64::new((-1f64).to_bits()),
            },
        }
    })
}

/// Manda una orden al motor (lo despierta si dormía).
pub fn enviar(c: DjCmd) {
    let k = canal();
    if !matches!(c, DjCmd::Dormir) {
        k.activo.store(true, Ordering::Relaxed);
    }
    if let Ok(tx) = k.tx.lock() {
        let _ = tx.send(c);
    }
}

pub fn estado() -> &'static DjStatus {
    &canal().estado
}

/// Suma el sonido de MixEngine a `out` (estéreo intercalado). La llama el hilo de audio después
/// de mezclar el estudio. Sin MixEngine en uso no hace nada.
pub fn mezclar(out: &mut [f32], sr: f32) {
    let k = canal();
    if !k.activo.load(Ordering::Relaxed) {
        return;
    }
    let Ok(mut g) = k.motor.try_lock() else { return };
    if g.as_ref().is_none_or(|m| (m.sr - sr).abs() > 0.5) {
        // primera vez (o cambió la frecuencia de la salida): motor nuevo con las órdenes de siempre
        let rx = match g.take() {
            Some(m) => Some(m.rx),
            None => k.rx.lock().ok().and_then(|mut r| r.take()),
        };
        let Some(rx) = rx else { return };
        *g = Some(Motor::new(sr, rx));
    }
    let Some(m) = g.as_mut() else { return };
    if m.ordenes(&k.estado) {
        // dormir: nada suena, se suelta todo
        k.activo.store(false, Ordering::Relaxed);
        return;
    }
    m.render(out, &k.estado);
}

/// Cambia el tono sin cambiar la velocidad: dos lecturas de una línea de retardo que se cruzan con
/// ventanas suaves (sin² + cos² = 1, el volumen no cambia).
struct Tono {
    buf: Vec<[f32; 2]>,
    w: usize,
    fase: f32,
    ventana: f32,
}
impl Tono {
    fn new(sr: f32) -> Tono {
        let n = (sr * 0.12) as usize;
        Tono { buf: vec![[0.0; 2]; n.next_power_of_two()], w: 0, fase: 0.0, ventana: sr * 0.045 }
    }
    fn leer(&self, d: f32) -> [f32; 2] {
        let n = self.buf.len();
        let pos = self.w as f32 - 1.0 - d;
        let pos = pos.rem_euclid(n as f32);
        let i = pos as usize;
        let f = pos - i as f32;
        let a = self.buf[i % n];
        let b = self.buf[(i + 1) % n];
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    }
    fn run(&mut self, x: [f32; 2], factor: f32) -> [f32; 2] {
        let n = self.buf.len();
        self.buf[self.w] = x;
        self.w = (self.w + 1) % n;
        self.fase = (self.fase + (1.0 - factor) / self.ventana).rem_euclid(1.0);
        let f2 = (self.fase + 0.5) % 1.0;
        let a = self.leer(self.fase * self.ventana);
        let b = self.leer(f2 * self.ventana);
        let ga = (std::f32::consts::PI * self.fase).sin().powi(2);
        let gb = 1.0 - ga;
        [a[0] * ga + b[0] * gb, a[1] * ga + b[1] * gb]
    }
}

/// Efectos de un plato.
struct Fx {
    eco: Vec<[f32; 2]>,
    eco_w: usize,
    flanger: Vec<[f32; 2]>,
    fl_w: usize,
    fl_fase: f32,
    reverb: Reverb,
    crush: [f32; 2],
    crush_n: u32,
    /// filtro que barre al ritmo
    barrido: [Biquad; 2],
    barrido_fase: f64,
    barrido_n: u32,
    /// volumen de «Cortar» (se acerca suave a abierto o cerrado)
    corte_g: f32,
    /// phaser: 4 pasatodos por canal y su vaivén (una vuelta cada 8 tiempos)
    ph_z: [[f32; 4]; 2],
    ph_y: [f32; 2],
    ph_fase: f64,
    /// ping-pong: eco que rebota de un lado al otro
    pp: Vec<[f32; 2]>,
    pp_w: usize,
    /// wah: pasabanda que sube y baja al ritmo
    wah: [Biquad; 2],
    wah_fase: f64,
    wah_n: u32,
    /// ruido: barrido de ruido blanco para las subidas (sube en 8 tiempos y vuelve a empezar)
    ruido_filtro: [Biquad; 2],
    ruido_fase: f64,
    ruido_semilla: u32,
    ruido_n: u32,
    /// encendido suave de cada efecto (sin clics)
    mezcla: [f32; N_FX],
}
impl Fx {
    fn new(sr: f32) -> Fx {
        Fx { eco: vec![[0.0; 2]; (sr * 2.5) as usize], eco_w: 0, flanger: vec![[0.0; 2]; (sr * 0.02) as usize + 2], fl_w: 0, fl_fase: 0.0, reverb: Reverb::new(sr), crush: [0.0; 2], crush_n: 0, barrido: [Biquad::default(); 2], barrido_fase: 0.0, barrido_n: 0, corte_g: 1.0, ph_z: [[0.0; 4]; 2], ph_y: [0.0; 2], ph_fase: 0.0, pp: vec![[0.0; 2]; (sr * 2.5) as usize], pp_w: 0, wah: [Biquad::default(); 2], wah_fase: 0.0, wah_n: 0, ruido_filtro: [Biquad::default(); 2], ruido_fase: 0.0, ruido_semilla: 22222, ruido_n: 0, mezcla: [0.0; N_FX] }
    }
}

struct Plato {
    buf: Option<Arc<Buf>>,
    partes: Option<Arc<Vec<Buf>>>,
    k: Perillas,
    /// posición en cuadros del archivo
    pos: f64,
    /// donde estaría si no hubieras tocado nada (slip)
    fantasma: f64,
    sonando: bool,
    bucle: Option<(f64, f64)>,
    scratch: Option<f32>,
    scratch_suave: f32,
    empujon: f32,
    freno: Option<f32>,
    reversa: bool,
    eq: [[Biquad; 2]; 3],
    eq_puesto: [f32; 3],
    filtro: [Biquad; 2],
    filtro_puesto: f32,
    tono: Tono,
    fx: Fx,
    /// volumen que suena ahora (se acerca al pedido sin saltos)
    g_actual: f32,
    /// patrón de scratch puesto: (cuál, fase en tiempos desde que empezó)
    patron: Option<(u8, f64, f64)>,
    /// volumen del patrón (los cortes del crossfader de Chirp, Transformer…), suavizado
    patron_g: f32,
    /// pauta de la cuadrícula puesta
    pauta: Option<u8>,
}
impl Plato {
    fn new(sr: f32) -> Plato {
        Plato {
            buf: None,
            partes: None,
            k: Perillas::default(),
            pos: 0.0,
            fantasma: 0.0,
            sonando: false,
            bucle: None,
            scratch: None,
            scratch_suave: 0.0,
            empujon: 0.0,
            freno: None,
            reversa: false,
            eq: [[Biquad::default(); 2]; 3],
            eq_puesto: [f32::NAN; 3],
            filtro: [Biquad::default(); 2],
            filtro_puesto: f32::NAN,
            tono: Tono::new(sr),
            fx: Fx::new(sr),
            g_actual: 0.0,
            patron: None,
            patron_g: 1.0,
            pauta: None,
        }
    }
    fn fsr(&self) -> f64 {
        self.buf.as_ref().map(|b| b.sr as f64).unwrap_or(44100.0)
    }
    fn ajustar_filtros(&mut self, sr: f32) {
        let frec = [(FType::LowShelf, 220.0), (FType::Peak, 1000.0), (FType::HighShelf, 4200.0)];
        for b in 0..3 {
            let db = if self.k.corte[b] { -48.0 } else { self.k.eq[b] };
            if db != self.eq_puesto[b] {
                for c in 0..2 {
                    let z = self.eq[b][c];
                    self.eq[b][c].set(frec[b].0, frec[b].1, if b == 1 { 0.7 } else { 0.6 }, db, sr);
                    self.eq[b][c].copy_state(&z);
                }
                self.eq_puesto[b] = db;
            }
        }
        let f = self.k.filtro;
        if f != self.filtro_puesto {
            for c in 0..2 {
                let z = self.filtro[c];
                if f < -0.02 {
                    // a la izquierda se van cerrando los agudos: de 20 kHz a 120 Hz
                    let hz = 20000.0 * (120.0f32 / 20000.0).powf(-f);
                    self.filtro[c].set(FType::Low, hz, 1.1, 0.0, sr);
                } else if f > 0.02 {
                    // a la derecha se van los graves: de 20 Hz a 7 kHz
                    let hz = 20.0 * (7000.0f32 / 20.0).powf(f);
                    self.filtro[c].set(FType::High, hz, 1.1, 0.0, sr);
                }
                self.filtro[c].copy_state(&z);
            }
            self.filtro_puesto = f;
        }
    }
    /// Una muestra de la canción en `pos` (con las partes separadas, sin las silenciadas).
    fn leer(&self, pos: f64) -> [f32; 2] {
        if let Some(ps) = &self.partes {
            if self.k.mudo.iter().any(|m| *m) {
                let mut s = [0.0f32; 2];
                for (i, b) in ps.iter().enumerate().take(4) {
                    if !self.k.mudo[i] {
                        let (l, r) = b.lerp(pos);
                        s[0] += l;
                        s[1] += r;
                    }
                }
                return s;
            }
        }
        match &self.buf {
            Some(b) => {
                let (l, r) = b.lerp(pos);
                [l, r]
            }
            None => [0.0; 2],
        }
    }
}

struct Motor {
    sr: f32,
    rx: Receiver<DjCmd>,
    p: [Plato; PLATOS],
    mezcla: Mezcla,
    grabacion: Option<Vec<f32>>,
    /// sonidos del sampler (mono) y por dónde va cada uno (None = callado)
    samples: Vec<Arc<Buf>>,
    sonando_sample: [Option<f64>; N_SAMPLES],
    /// los patrones de scratch ya leídos (para no armar nada en el hilo de audio)
    tramos: Vec<Vec<Tramo>>,
    /// escucha previa: la canción y por dónde va (en cuadros del archivo)
    previa: Option<(Arc<Buf>, f64)>,
}

impl Motor {
    fn new(sr: f32, rx: Receiver<DjCmd>) -> Motor {
        Motor { sr, rx, p: [Plato::new(sr), Plato::new(sr)], mezcla: Mezcla::default(), grabacion: None, samples: armar_samples(sr), sonando_sample: [None; N_SAMPLES], tramos: PATRONES.iter().map(|(_, s)| leer_patron(s)).collect(), previa: None }
    }

    /// Lee las órdenes pendientes. Devuelve true si hay que dormir.
    fn ordenes(&mut self, st: &DjStatus) -> bool {
        let mut dormir = false;
        while let Ok(c) = self.rx.try_recv() {
            match c {
                DjCmd::Cargar { p, buf } => {
                    let d = &mut self.p[p];
                    d.buf = buf;
                    d.partes = None;
                    d.pos = 0.0;
                    d.fantasma = 0.0;
                    d.sonando = false;
                    d.bucle = None;
                    d.scratch = None;
                    d.freno = None;
                }
                DjCmd::Partes { p, partes } => self.p[p].partes = partes,
                DjCmd::Perillas { p, k } => {
                    // al quitar el slip no se salta; al soltar un bucle con slip sí
                    self.p[p].k = k;
                }
                DjCmd::Mezcla(m) => self.mezcla = m,
                DjCmd::Tocar { p, on } => {
                    let d = &mut self.p[p];
                    d.sonando = on && d.buf.is_some();
                    d.freno = None;
                    if on {
                        // si la canción ya terminó, play la vuelve a empezar
                        let total = d.buf.as_ref().map(|b| b.frames() as f64).unwrap_or(0.0);
                        if total > 0.0 && d.pos >= total - d.fsr() * 0.05 {
                            d.pos = 0.0;
                        }
                        d.fantasma = d.pos;
                    }
                }
                DjCmd::Ir { p, s } => {
                    let d = &mut self.p[p];
                    let f = (s.max(0.0) * d.fsr()).min(d.buf.as_ref().map(|b| b.frames() as f64).unwrap_or(0.0));
                    d.pos = f;
                    if !d.k.slip || !d.sonando {
                        d.fantasma = f;
                    }
                }
                DjCmd::Bucle { p, b } => {
                    let d = &mut self.p[p];
                    let fsr = d.fsr();
                    let antes = d.bucle.is_some();
                    d.bucle = b.map(|(a, z)| (a * fsr, z * fsr)).filter(|(a, z)| z - a > 16.0);
                    if antes && d.bucle.is_none() && d.k.slip {
                        // slip: al soltar el bucle la canción sigue donde habría ido
                        d.pos = d.fantasma;
                    }
                }
                DjCmd::Scratch { p, v } => {
                    let d = &mut self.p[p];
                    if v.is_none() && d.scratch.is_some() && d.k.slip {
                        d.pos = d.fantasma;
                    }
                    if v.is_some() && d.scratch.is_none() {
                        d.scratch_suave = if d.sonando { 1.0 } else { 0.0 };
                    }
                    d.scratch = v;
                }
                DjCmd::Empujar { p, d: e } => self.p[p].empujon = e,
                DjCmd::Frenar { p } => {
                    if self.p[p].sonando {
                        self.p[p].freno = Some(1.0);
                    }
                }
                DjCmd::Reversa { p, on } => self.p[p].reversa = on,
                DjCmd::Patron { p, n } => {
                    let d = &mut self.p[p];
                    if d.buf.is_some() && (n as usize) < self.tramos.len() {
                        // el punto de partida es donde va la canción (si ya había un patrón, donde habría ido)
                        let origen = if d.patron.is_some() { d.fantasma } else { d.pos };
                        if d.patron.is_none() && !d.k.slip {
                            d.fantasma = d.pos;
                        }
                        d.patron = Some((n, 0.0, origen));
                    }
                }
                DjCmd::Pauta { p, n } => self.p[p].pauta = n.filter(|&n| (n as usize) < PAUTAS.len()),
                DjCmd::Sample(n) => {
                    if let Some(s) = self.sonando_sample.get_mut(n) {
                        *s = if s.is_some() { None } else { Some(0.0) };
                    }
                }
                DjCmd::AsignarSample { n, buf } => {
                    if n < self.samples.len() {
                        self.samples[n] = buf;
                        self.sonando_sample[n] = None;
                    }
                }
                DjCmd::Previa(b) => self.previa = b.map(|b| (b, 0.0)),
                DjCmd::Grabar(on) => {
                    if on {
                        self.grabacion = Some(Vec::with_capacity(self.sr as usize * 2 * 60));
                        st.grabando.store(true, Ordering::Relaxed);
                    } else if let Some(v) = self.grabacion.take() {
                        st.grabando.store(false, Ordering::Relaxed);
                        if let Ok(mut g) = st.grabado.lock() {
                            *g = Some((v, self.sr as u32));
                        }
                    }
                }
                DjCmd::Dormir => dormir = true,
            }
        }
        // no se duerme si algo suena o se graba
        dormir && !self.p.iter().any(|d| d.sonando || d.freno.is_some()) && self.grabacion.is_none() && self.previa.is_none()
    }

    fn render(&mut self, out: &mut [f32], st: &DjStatus) {
        let frames = out.len() / 2;
        let sr = self.sr;
        let m = self.mezcla;
        // ganancias del crossfader: suave = potencia constante; corte = entra de golpe
        let cruce = |lado: f32| -> f32 {
            let x = ((m.cruce * lado) + 1.0) * 0.5; // 0 = del otro lado, 1 = de este lado
            if m.curva == 1 {
                // corte: entra entero apenas se mueve
                (x * 16.0).min(1.0)
            } else {
                // suave: en el centro los dos suenan enteros y bajan con una curva redonda
                ((x * 2.0).min(1.0) * std::f32::consts::FRAC_PI_2).sin()
            }
        };
        let mut cue = vec![[0.0f32; 2]; frames];
        let mut niveles = [0.0f32; PLATOS];
        let mut mezcla_out = vec![[0.0f32; 2]; frames];
        let tramos = &self.tramos;
        for (pi, d) in self.p.iter_mut().enumerate() {
            let Some(buf) = d.buf.clone() else {
                st.pos[pi].store(0f64.to_bits(), Ordering::Relaxed);
                st.sonando[pi].store(false, Ordering::Relaxed);
                continue;
            };
            d.ajustar_filtros(sr);
            let total = buf.frames() as f64;
            let paso_base = buf.sr as f64 / sr as f64;
            let lado = if pi == 0 { -1.0 } else { 1.0 };
            let g_pedida = ganancia_vol(d.k.vol) * d.k.gain * cruce(lado);
            let activo = d.sonando || d.scratch.is_some() || d.freno.is_some() || d.patron.is_some();
            let beat_s = 60.0 / d.k.bpm.clamp(40.0, 250.0);
            // tiempo de verdad con la velocidad del plato (para que los ecos caigan en el tiempo)
            let beat_real = beat_s / d.k.tempo.max(0.05);
            for (f, mo) in mezcla_out.iter_mut().enumerate() {
                // velocidad de este cuadro
                let mut vel = if d.sonando { (d.k.tempo + d.empujon) as f64 } else { 0.0 };
                if let Some(fr) = &mut d.freno {
                    *fr *= 1.0 - 2.2 / sr;
                    vel = *fr as f64 * d.k.tempo as f64;
                    if *fr < 0.01 {
                        d.freno = None;
                        d.sonando = false;
                    }
                }
                if d.reversa {
                    vel = -vel;
                }
                if let Some(v) = d.scratch {
                    // la mano manda: se acerca suave a la velocidad del gesto (sin chasquidos)
                    d.scratch_suave += (v - d.scratch_suave) * 0.02;
                    vel = d.scratch_suave as f64;
                }
                // patrón de scratch: el motor mueve la «mano» y el crossfader al ritmo de la canción
                let mut g_patron = 1.0f32;
                let mut pos_patron = None;
                let mut termino = false;
                if let Some((n, fase, origen)) = &mut d.patron {
                    let tr = &tramos[*n as usize];
                    match tr.iter().find(|t| *fase < t.t1) {
                        Some(t) => {
                            let k = ((*fase - t.t0) / (t.t1 - t.t0).max(1e-9)).clamp(0.0, 1.0);
                            let tiempos = t.a + (t.b - t.a) * k;
                            pos_patron = Some(*origen + tiempos * beat_s as f64 * buf.sr as f64);
                            g_patron = if t.abierto { 1.0 } else { 0.0 };
                            *fase += d.k.tempo.max(0.05) as f64 / (beat_s as f64 * sr as f64);
                        }
                        None => termino = true,
                    }
                }
                if termino {
                    // terminó: la canción sigue donde habría ido
                    d.patron = None;
                    d.pos = d.fantasma;
                }
                if pos_patron.is_some() {
                    vel = 0.0;
                }
                d.patron_g += (g_patron - d.patron_g) * 0.015;
                // pauta de la cuadrícula: la canción avanza igual, pero cada 1/4 de tiempo suena otro trozo del compás
                let mut s = if !activo {
                    [0.0; 2]
                } else if let Some(n) = d.pauta.filter(|_| pos_patron.is_none() && d.scratch.is_none() && vel > 0.0) {
                    let beat = beat_s as f64;
                    let b = (d.pos / buf.sr as f64 - d.k.primer_beat as f64) / beat;
                    let compas = (b / 4.0).floor() * 4.0;
                    let r = b - compas;
                    let paso = ((r * 4.0) as usize).min(15);
                    let dentro = r - paso as f64 * 0.25;
                    let lectura = compas + PAUTAS[n as usize][paso] as f64 + dentro;
                    let pos = ((d.k.primer_beat as f64 + lectura * beat) * buf.sr as f64).clamp(0.0, total);
                    // un fundido de 1.5 ms en cada borde de trozo para que los saltos no chasqueen
                    let borde = (dentro.min(0.25 - dentro) * beat / 0.0015).min(1.0) as f32;
                    let x = d.leer(pos);
                    [x[0] * borde, x[1] * borde]
                } else {
                    d.leer(d.pos)
                };
                if activo {
                    d.pos += vel * paso_base;
                    if d.sonando {
                        d.fantasma += (d.k.tempo as f64) * paso_base;
                    }
                    if let Some((a, z)) = d.bucle {
                        if d.pos >= z {
                            d.pos = a + (d.pos - z) % (z - a);
                        } else if d.pos < a && vel < 0.0 {
                            d.pos = z - (a - d.pos);
                        }
                    }
                    if d.pos >= total {
                        if d.k.repetir && d.sonando && total > 0.0 {
                            // repetir canción: vuelve al principio sin parar
                            d.pos = 0.0;
                            d.fantasma = 0.0;
                        } else {
                            d.pos = total;
                            d.sonando = false;
                        }
                    }
                    if d.pos < 0.0 {
                        d.pos = 0.0;
                    }
                    if let Some(pp) = pos_patron {
                        d.pos = pp.clamp(0.0, total);
                    }
                    if !d.k.slip && d.patron.is_none() {
                        d.fantasma = d.pos;
                    }
                }
                // tono: con «tono fijo» se deshace el cambio de la velocidad; más los semitonos
                let mut factor = 2f32.powf(d.k.semitonos / 12.0);
                if d.k.tono_fijo && d.scratch.is_none() && d.patron.is_none() && d.freno.is_none() && vel > 0.0 {
                    factor /= vel as f32;
                }
                if (factor - 1.0).abs() > 0.002 {
                    s = d.tono.run(s, factor);
                } else {
                    d.tono.run(s, 1.0);
                }
                // ganancia, ecualizador y filtro
                for c in 0..2 {
                    let mut x = s[c] * d.k.gain * d.patron_g;
                    for b in 0..3 {
                        x = d.eq[b][c].run(x);
                    }
                    if d.k.filtro.abs() > 0.02 {
                        x = d.filtro[c].run(x);
                    }
                    s[c] = x;
                }
                // efectos: los que se mueven solos van atados a los tiempos de la canción (no a un
                // reloj aparte), así caen siempre en el compás y dos platos en sync se mueven juntos
                let fase_c = (d.pos / buf.sr as f64 - d.k.primer_beat as f64) / beat_s as f64;
                let fx = &mut d.fx;
                for e in 0..N_FX {
                    let dest = if d.k.fx[e] { 1.0 } else { 0.0 };
                    fx.mezcla[e] += (dest - fx.mezcla[e]) * 0.002;
                }
                if fx.mezcla[0] > 1e-4 {
                    // eco a 3/4 de tiempo, con la cola que se apaga sola
                    let n = fx.eco.len();
                    let dl = ((beat_real * 0.75 * sr) as usize).clamp(1, n - 1);
                    let r = fx.eco[(fx.eco_w + n - dl) % n];
                    let fb = 0.35 + 0.4 * d.k.fx_cant[0];
                    fx.eco[fx.eco_w] = [s[0] + r[1] * fb, s[1] + r[0] * fb];
                    s[0] += r[0] * fx.mezcla[0] * 0.8;
                    s[1] += r[1] * fx.mezcla[0] * 0.8;
                } else {
                    fx.eco[fx.eco_w] = [0.0; 2];
                }
                fx.eco_w = (fx.eco_w + 1) % fx.eco.len();
                if fx.mezcla[1] > 1e-4 {
                    let n = fx.flanger.len();
                    fx.fl_fase = (fase_c / 8.0).rem_euclid(1.0) as f32;
                    let prof = (n - 2) as f32 * (0.15 + 0.85 * d.k.fx_cant[1]);
                    let dl = 1.0 + prof * 0.5 * (1.0 - (std::f32::consts::TAU * fx.fl_fase).cos());
                    let pos = (fx.fl_w as f32 + n as f32 - dl).rem_euclid(n as f32);
                    let i = pos as usize;
                    let fr = pos - i as f32;
                    let (a, b) = (fx.flanger[i % n], fx.flanger[(i + 1) % n]);
                    fx.flanger[fx.fl_w] = s;
                    for c in 0..2 {
                        let r = a[c] + (b[c] - a[c]) * fr;
                        s[c] = s[c] * (1.0 - 0.3 * fx.mezcla[1]) + r * 0.7 * fx.mezcla[1];
                    }
                    fx.fl_w = (fx.fl_w + 1) % n;
                }
                if fx.mezcla[2] > 1e-4 {
                    // filtro que abre y cierra cada 4 tiempos; la cantidad = cuánto se mueve
                    fx.barrido_fase = (fase_c / 4.0).rem_euclid(1.0);
                    if fx.barrido_n % 32 == 0 {
                        let lfo = 0.5 - 0.5 * (std::f64::consts::TAU * fx.barrido_fase).cos() as f32;
                        let abre = 1.0 - lfo * (0.35 + 0.65 * d.k.fx_cant[2]);
                        let hz = 220.0 * (16000.0f32 / 220.0).powf(abre);
                        for c in 0..2 {
                            let z = fx.barrido[c];
                            fx.barrido[c].set(FType::Low, hz, 2.2, 0.0, sr);
                            fx.barrido[c].copy_state(&z);
                        }
                    }
                    fx.barrido_n = fx.barrido_n.wrapping_add(1);
                    let w = fx.mezcla[2];
                    for c in 0..2 {
                        let y = fx.barrido[c].run(s[c]);
                        s[c] = s[c] * (1.0 - w) + y * w;
                    }
                } else {
                    fx.barrido_n = 0;
                }
                {
                    // cortar: abre y cierra en los tiempos de la canción (1/2, 1/4 o 1/8 de tiempo)
                    let abierto = if fx.mezcla[3] > 1e-4 {
                        let beat_cancion = 60.0 / d.k.bpm.clamp(40.0, 250.0) as f64;
                        let fase = (d.pos / buf.sr as f64 - d.k.primer_beat as f64) / beat_cancion;
                        let div = [2.0, 4.0, 8.0][((d.k.fx_cant[3] * 2.99) as usize).min(2)];
                        if (fase * div).rem_euclid(1.0) < 0.5 { 1.0 } else { 1.0 - fx.mezcla[3] }
                    } else {
                        1.0
                    };
                    fx.corte_g += (abierto - fx.corte_g) * 0.01;
                    s[0] *= fx.corte_g;
                    s[1] *= fx.corte_g;
                }
                if fx.mezcla[4] > 1e-4 {
                    let (l, r) = fx.reverb.run(s[0], s[1]);
                    let w = fx.mezcla[4] * (0.3 + 0.9 * d.k.fx_cant[4]);
                    s[0] += l * w;
                    s[1] += r * w;
                }
                if fx.mezcla[5] > 1e-4 {
                    // menos bits y menos muestras: sonido de consola vieja
                    let cada = 1 + (d.k.fx_cant[5] * 14.0) as u32;
                    if fx.crush_n == 0 {
                        let niveles_b = 2f32.powf(12.0 - 9.0 * d.k.fx_cant[5]);
                        fx.crush = [(s[0] * niveles_b).round() / niveles_b, (s[1] * niveles_b).round() / niveles_b];
                    }
                    fx.crush_n = (fx.crush_n + 1) % cada;
                    let w = fx.mezcla[5];
                    s = [s[0] * (1.0 - w) + fx.crush[0] * w, s[1] * (1.0 - w) + fx.crush[1] * w];
                }
                let tempo_fx = d.k.tempo.max(0.05) as f64;
                if fx.mezcla[6] > 1e-4 {
                    // phaser: 4 pasatodos que se corren despacio, con un poco de realimentación
                    fx.ph_fase = (fase_c / 8.0).rem_euclid(1.0);
                    let lfo = 0.5 - 0.5 * (std::f64::consts::TAU * fx.ph_fase).cos() as f32;
                    let hz = 300.0 * (1.0 + lfo * (2.0 + 8.0 * d.k.fx_cant[6]));
                    let t = (std::f32::consts::PI * hz / sr).tan();
                    let a = (1.0 - t) / (1.0 + t);
                    let w = fx.mezcla[6];
                    for c in 0..2 {
                        let mut x = s[c] + fx.ph_y[c] * 0.5;
                        for z in fx.ph_z[c].iter_mut() {
                            let y = -a * x + *z;
                            *z = x + a * y;
                            x = y;
                        }
                        fx.ph_y[c] = x;
                        s[c] = s[c] * (1.0 - 0.5 * w) + x * 0.5 * w;
                    }
                } else {
                    fx.ph_z = [[0.0; 4]; 2];
                    fx.ph_y = [0.0; 2];
                }
                {
                    // ping-pong: eco a medio tiempo que salta de izquierda a derecha
                    let n = fx.pp.len();
                    if fx.mezcla[7] > 1e-4 {
                        let dl = ((beat_real * 0.5 * sr) as usize).clamp(1, n - 1);
                        let r = fx.pp[(fx.pp_w + n - dl) % n];
                        let fb = 0.3 + 0.45 * d.k.fx_cant[7];
                        fx.pp[fx.pp_w] = [(s[0] + s[1]) * 0.5 + r[1] * fb, r[0] * fb];
                        s[0] += r[0] * fx.mezcla[7] * 0.8;
                        s[1] += r[1] * fx.mezcla[7] * 0.8;
                    } else {
                        fx.pp[fx.pp_w] = [0.0; 2];
                    }
                    fx.pp_w = (fx.pp_w + 1) % n;
                }
                if fx.mezcla[8] > 1e-4 {
                    // wah: pasabanda que sube y baja una vez por tiempo
                    fx.wah_fase = fase_c.rem_euclid(1.0);
                    if fx.wah_n % 32 == 0 {
                        let lfo = 0.5 - 0.5 * (std::f64::consts::TAU * fx.wah_fase).cos() as f32;
                        let hz = 350.0 * (1.0 + lfo * (2.0 + 6.0 * d.k.fx_cant[8]));
                        for c in 0..2 {
                            let z = fx.wah[c];
                            fx.wah[c].set(FType::Band, hz, 3.5, 0.0, sr);
                            fx.wah[c].copy_state(&z);
                        }
                    }
                    fx.wah_n = fx.wah_n.wrapping_add(1);
                    let w = fx.mezcla[8];
                    for c in 0..2 {
                        let y = fx.wah[c].run(s[c]) * 2.2;
                        s[c] = s[c] * (1.0 - w) + y * w;
                    }
                } else {
                    fx.wah_n = 0;
                }
                if fx.mezcla[9] > 1e-4 {
                    // ruido: ruido blanco filtrado que sube de grave a agudo en 8 tiempos (subida)
                    fx.ruido_fase += tempo_fx / (beat_s as f64 * 8.0 * sr as f64);
                    if fx.ruido_fase >= 1.0 {
                        fx.ruido_fase = 0.0;
                    }
                    if fx.ruido_n % 32 == 0 {
                        let hz = 300.0 * (40.0f32).powf(fx.ruido_fase as f32);
                        for c in 0..2 {
                            let z = fx.ruido_filtro[c];
                            fx.ruido_filtro[c].set(FType::Band, hz, 1.2, 0.0, sr);
                            fx.ruido_filtro[c].copy_state(&z);
                        }
                    }
                    fx.ruido_n = fx.ruido_n.wrapping_add(1);
                    let g = fx.mezcla[9] * (0.08 + 0.3 * d.k.fx_cant[9]) * (0.4 + 0.6 * fx.ruido_fase as f32);
                    for c in 0..2 {
                        fx.ruido_semilla ^= fx.ruido_semilla << 13;
                        fx.ruido_semilla ^= fx.ruido_semilla >> 17;
                        fx.ruido_semilla ^= fx.ruido_semilla << 5;
                        let blanco = fx.ruido_semilla as f32 / u32::MAX as f32 * 2.0 - 1.0;
                        s[c] += fx.ruido_filtro[c].run(blanco) * g * 3.0;
                    }
                } else {
                    fx.ruido_n = 0;
                    fx.ruido_fase = 0.0;
                }
                // volumen sin saltos
                d.g_actual += (g_pedida - d.g_actual) * 0.004;
                let pk = s[0].abs().max(s[1].abs()) * ganancia_vol(d.k.vol);
                niveles[pi] = niveles[pi].max(pk);
                mo[0] += s[0] * d.g_actual;
                mo[1] += s[1] * d.g_actual;
                if d.k.pfl {
                    cue[f][0] += s[0] * 0.8;
                    cue[f][1] += s[1] * 0.8;
                }
            }
            st.pos[pi].store((d.pos / buf.sr as f64).to_bits(), Ordering::Relaxed);
            st.sonando[pi].store(d.sonando, Ordering::Relaxed);
            st.patron[pi].store(d.patron.map(|(n, _, _)| n as i32).unwrap_or(-1), Ordering::Relaxed);
            st.pauta[pi].store(d.pauta.map(|n| n as i32).unwrap_or(-1), Ordering::Relaxed);
        }
        // sampler: los sonidos que estén sonando se suman a la mezcla
        for (i, pos) in self.sonando_sample.iter_mut().enumerate() {
            if let (Some(k), Some(s)) = (pos.as_mut(), self.samples.get(i)) {
                let paso = s.sr as f64 / sr as f64;
                let n = s.frames() as f64;
                for mo in mezcla_out.iter_mut() {
                    if *k >= n {
                        break;
                    }
                    let (l, r) = s.lerp(*k);
                    mo[0] += l * 0.6;
                    mo[1] += r * 0.6;
                    *k += paso;
                }
                if *k >= n {
                    *pos = None;
                }
            }
            st.sample_sonando[i].store(pos.is_some(), Ordering::Relaxed);
        }
        // master con limitador suave y salida
        let hay_cue = self.p.iter().any(|d| d.k.pfl && d.buf.is_some());
        let mut pico = [0.0f32; 2];
        for f in 0..frames {
            let mut l = (mezcla_out[f][0] * m.master).tanh();
            let mut r = (mezcla_out[f][1] * m.master).tanh();
            pico[0] = pico[0].max(l.abs());
            pico[1] = pico[1].max(r.abs());
            if let Some(g) = &mut self.grabacion {
                g.push(l);
                g.push(r);
            }
            if m.dividir {
                // una salida: master (mono) a la izquierda, audífonos (mono) a la derecha
                let mono = (l + r) * 0.5;
                let c = if hay_cue { (cue[f][0] + cue[f][1]) * 0.5 * (1.0 - m.cue_mix) + mono * m.cue_mix } else { mono };
                l = mono;
                r = (c * m.audifonos).tanh();
            }
            out[f * 2] += l;
            out[f * 2 + 1] += r;
        }
        // escucha previa: no pasa por el crossfader ni se graba; con «Dividir salida» va solo a
        // los audífonos (lado derecho), si no, a la salida normal
        if let Some((b, k)) = &mut self.previa {
            let paso = b.sr as f64 / sr as f64;
            let n = b.frames() as f64;
            for f in 0..frames {
                if *k >= n {
                    break;
                }
                let (l, r) = b.lerp(*k);
                if m.dividir {
                    out[f * 2 + 1] += (l + r) * 0.5 * 0.8 * m.audifonos;
                } else {
                    out[f * 2] += l * 0.8;
                    out[f * 2 + 1] += r * 0.8;
                }
                *k += paso;
            }
            let fin = *k >= n;
            st.previa.store((*k / b.sr as f64).to_bits(), Ordering::Relaxed);
            if fin {
                self.previa = None;
            }
        }
        if self.previa.is_none() {
            st.previa.store((-1f64).to_bits(), Ordering::Relaxed);
        }
        if let Some(g) = &self.grabacion {
            st.grab_s.store(((g.len() / 2) as f32 / sr).to_bits(), Ordering::Relaxed);
        }
        for (i, n) in niveles.iter().enumerate() {
            let prev = f32::from_bits(st.nivel[i].load(Ordering::Relaxed));
            st.nivel[i].store(prev.max(*n).to_bits(), Ordering::Relaxed);
        }
        for c in 0..2 {
            let prev = f32::from_bits(st.master[c].load(Ordering::Relaxed));
            st.master[c].store(prev.max(pico[c]).to_bits(), Ordering::Relaxed);
        }
    }
}

/// Arma los 8 sonidos del sampler con síntesis (mono, a la frecuencia de la salida).
fn armar_samples(sr: f32) -> Vec<Arc<Buf>> {
    use std::f32::consts::TAU;
    let n = |s: f32| (s * sr) as usize;
    // ruido blanco que siempre da lo mismo
    let mut semilla = 0x2545_F491u32;
    let mut ruido = move || {
        semilla ^= semilla << 13;
        semilla ^= semilla >> 17;
        semilla ^= semilla << 5;
        (semilla as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    let sierra = |f: f32, t: f32| 2.0 * (f * t).rem_euclid(1.0) - 1.0;
    let mut v = Vec::with_capacity(8);
    // Bocina: tres toques cortos y uno largo, acorde de sierras desafinadas
    {
        let toques = [(0.0, 0.16), (0.22, 0.16), (0.44, 0.16), (0.66, 0.75)];
        let mut b = vec![0.0f32; n(1.5)];
        let mut lp = 0.0f32;
        for (i, x) in b.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let env = toques.iter().map(|(a, d)| if t >= *a && t < a + d { ((t - a) * 60.0).min(1.0) * ((a + d - t) * 40.0).min(1.0) } else { 0.0 }).sum::<f32>();
            let vib = 1.0 + 0.004 * (TAU * 6.0 * t).sin();
            let y = sierra(415.0 * vib, t) + sierra(523.0 * vib, t) * 0.8 + sierra(622.0 * vib, t) * 0.6 + sierra(418.0 * vib, t) * 0.5;
            lp += 0.35 * (y - lp);
            *x = lp * 0.3 * env;
        }
        v.push(b);
    }
    // Sirena: sube y baja
    {
        let mut b = vec![0.0f32; n(2.2)];
        let mut fase = 0.0f32;
        for (i, x) in b.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let f = 900.0 + 500.0 * (TAU * 1.6 * t).sin();
            fase = (fase + f / sr) % 1.0;
            let env = (t * 20.0).min(1.0) * ((2.2 - t) * 6.0).clamp(0.0, 1.0);
            *x = ((TAU * fase).sin() * 0.7 + (TAU * fase * 2.0).sin() * 0.2) * env * 0.8;
        }
        v.push(b);
    }
    // Láser: dos disparos que caen de agudo a grave
    {
        let mut b = vec![0.0f32; n(0.8)];
        let mut fase = 0.0f32;
        for (i, x) in b.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let tt = t % 0.38;
            let f = 3200.0 * (150.0f32 / 3200.0).powf((tt / 0.3).min(1.0));
            fase = (fase + f / sr) % 1.0;
            let env = (tt * 200.0).min(1.0) * (1.0 - tt / 0.38).max(0.0);
            *x = if (TAU * fase).sin() > 0.0 { 0.45 } else { -0.45 } * env;
        }
        v.push(b);
    }
    // Impacto: golpe de ruido y un grave que cae
    {
        let mut b = vec![0.0f32; n(2.0)];
        let mut fase = 0.0f32;
        let mut lp = 0.0f32;
        for (i, x) in b.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let f = 30.0 + 90.0 * (-t * 5.0).exp();
            fase = (fase + f / sr) % 1.0;
            lp += 0.08 * (ruido() - lp);
            *x = ((TAU * fase).sin() * (-t * 1.8).exp() * 0.9 + lp * (-t * 6.0).exp() * 1.6).clamp(-1.0, 1.0);
        }
        v.push(b);
    }
    // Bombo
    {
        let mut b = vec![0.0f32; n(0.5)];
        let mut fase = 0.0f32;
        for (i, x) in b.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let f = 45.0 + 110.0 * (-t * 30.0).exp();
            fase = (fase + f / sr) % 1.0;
            *x = (TAU * fase).sin() * (-t * 7.0).exp() * 0.95;
        }
        v.push(b);
    }
    // Aplauso: ruido brillante con tres golpecitos muy juntos
    {
        let mut b = vec![0.0f32; n(0.5)];
        let mut prev = 0.0f32;
        for (i, x) in b.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let r = ruido();
            let hp = r - prev;
            prev = r;
            let env: f32 = [0.0, 0.012, 0.024].iter().map(|a| if t >= *a { (-(t - a) * 35.0).exp() } else { 0.0 }).sum();
            *x = hp * env * 0.45;
        }
        v.push(b);
    }
    // Platillo: ruido agudo que se apaga despacio
    {
        let mut b = vec![0.0f32; n(1.6)];
        let mut prev = 0.0f32;
        for (i, x) in b.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let r = ruido();
            let hp = r - prev;
            prev = r;
            *x = hp * (-t * 2.6).exp() * 0.35;
        }
        v.push(b);
    }
    // Subida: ruido que se va abriendo y subiendo durante 2 segundos
    {
        let mut b = vec![0.0f32; n(2.0)];
        let mut lp = 0.0f32;
        for (i, x) in b.iter_mut().enumerate() {
            let t = i as f32 / sr;
            let k = t / 2.0;
            let hz = 200.0 * (12000.0f32 / 200.0).powf(k);
            let a = 1.0 - (-TAU * hz / sr).exp();
            lp += a * (ruido() - lp);
            *x = lp * k * k * 0.9 * ((2.0 - t) * 30.0).min(1.0);
        }
        v.push(b);
    }
    v.into_iter().map(|data| Arc::new(Buf { ch: 1, sr, data })).collect()
}

/// Lo que se calcula de una canción al cargarla (fuera del hilo de audio).
#[derive(Clone)]
pub struct Analisis {
    pub bpm: f32,
    /// segundo del primer golpe (para la rejilla de tiempos)
    pub primer_beat: f64,
    /// tonalidad, por ejemplo «La menor · 8A»
    pub tono: String,
    /// picos por tramo de `PICO_S` segundos: graves, medios, agudos
    pub picos: Vec<[f32; 3]>,
}

/// Cada cuánto se guarda un pico para dibujar la onda (segundos).
pub const PICO_S: f64 = 0.01;

/// Notación de rueda (la que usan los DJ para mezclar en tono): 8A = La menor, 8B = Do mayor…
fn rueda(tonica: u8, menor: bool) -> String {
    // posición en la rueda de quintas
    let menores = [5, 12, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10]; // Do m=5A, Do# m=12A…
    let mayores = [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1];
    let n = if menor { menores[tonica as usize % 12] } else { mayores[tonica as usize % 12] };
    format!("{n}{}", if menor { 'A' } else { 'B' })
}

pub fn nombre_tono(tonica: u8, menor: bool) -> String {
    const N: [&str; 12] = ["Do", "Do#", "Re", "Mib", "Mi", "Fa", "Fa#", "Sol", "Lab", "La", "Sib", "Si"];
    format!("{} {} · {}", N[tonica as usize % 12], if menor { "menor" } else { "mayor" }, rueda(tonica, menor))
}

/// Tempo, primer golpe, tonalidad y la onda por bandas.
pub fn analizar(b: &Buf) -> Analisis {
    let bpm = crate::analisis::detectar_tempo(b).unwrap_or(120.0);
    // el primer golpe fuerte marca el inicio de la rejilla
    let golpes = crate::media::onsets(b, 0.6, 64);
    let primer_beat = golpes.first().copied().unwrap_or(0.0) as f64;
    let tono = crate::analisis::detectar_tono(b).map(|(t, m, _)| nombre_tono(t, m)).unwrap_or_else(|| "—".into());
    // tres bandas con filtros de un polo: graves (<250 Hz), medios y agudos (>3 kHz)
    let sr = b.sr;
    let n = b.frames();
    let tramo = ((sr as f64 * PICO_S) as usize).max(1);
    let a_lo = 1.0 - (-std::f32::consts::TAU * 250.0 / sr).exp();
    let a_hi = 1.0 - (-std::f32::consts::TAU * 3000.0 / sr).exp();
    let (mut lo, mut hi_lp) = (0.0f32, 0.0f32);
    let mut picos = Vec::with_capacity(n / tramo + 1);
    let mut cur = [0.0f32; 3];
    for i in 0..n {
        let (l, r) = b.at(i);
        let x = (l + r) * 0.5;
        lo += a_lo * (x - lo);
        hi_lp += a_hi * (x - hi_lp);
        let alto = x - hi_lp;
        let medio = hi_lp - lo;
        cur[0] = cur[0].max(lo.abs());
        cur[1] = cur[1].max(medio.abs());
        cur[2] = cur[2].max(alto.abs());
        if (i + 1) % tramo == 0 {
            picos.push(cur);
            cur = [0.0; 3];
        }
    }
    picos.push(cur);
    Analisis { bpm, primer_beat, tono, picos }
}

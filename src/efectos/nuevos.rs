//! Efectos de la versión 1.3: vocoder con portador propio, reverb por convolución (con salas
//! generadas), cortes al ritmo (volumen y tiempo dibujados por patrones), granular y
//! modelador de transientes.
use super::{db, EfectoP, Proceso, TipoEfecto};
use crate::dsp::{Biquad, FType, Rng};
use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::cell::Cell;
use std::f32::consts::PI;
use std::sync::Arc;

thread_local! {
    /// Posición de la canción (en semicorcheas) al empezar el bloque que se está procesando;
    /// `None` cuando no está sonando. La pone el motor antes de pasar el audio por los efectos.
    static POSICION: Cell<Option<f64>> = const { Cell::new(None) };
}

/// El motor avisa en qué paso de la canción empieza el bloque (para los efectos al compás).
pub fn poner_posicion(pos: Option<f64>) {
    POSICION.with(|p| p.set(pos));
}

// ---------------------------------------------------------------- nombres y perillas

pub(super) const SALAS: [&str; 6] = ["Cuarto", "Estudio", "Placa", "Sala de conciertos", "Cueva", "Catedral"];
/// (largo en segundos con tamaño medio, reflexiones tempranas, brillo de la cola)
const SALAS_DATOS: [(f32, f32, f32); 6] = [(0.45, 0.9, 0.55), (0.8, 0.6, 0.7), (1.7, 0.0, 0.95), (2.3, 0.5, 0.6), (2.8, 1.0, 0.45), (4.2, 0.35, 0.5)];

pub(super) const PATRONES: [&str; 10] = [
    "Bombeo",
    "Puerta 1/16",
    "Puerta 1/8",
    "Puerta salteada",
    "Tartamudeo",
    "Repetir 1/8",
    "Medio tiempo",
    "Frenada",
    "Reversa",
    "Acelerón",
];
const DURACIONES: [(&str, f64); 4] = [("1/2 compás", 8.0), ("1 compás", 16.0), ("2 compases", 32.0), ("4 compases", 64.0)];

fn sala(v: f32) -> usize {
    ((v * (SALAS.len() as f32 - 0.001)) as usize).min(SALAS.len() - 1)
}
fn patron(v: f32) -> usize {
    ((v * (PATRONES.len() as f32 - 0.001)) as usize).min(PATRONES.len() - 1)
}
fn duracion(v: f32) -> usize {
    ((v * (DURACIONES.len() as f32 - 0.001)) as usize).min(DURACIONES.len() - 1)
}
fn bandas(v: f32) -> usize {
    [8, 12, 16, 24, 32][((v * 4.999) as usize).min(4)]
}
const NOTAS: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];
fn nota_portador(v: f32) -> i32 {
    36 + (v * 36.0).round() as i32 // Do2 … Do5
}
fn tamano_ir(v: f32) -> f32 {
    // 12 escalones para no rehacer la sala con cada movimiento de la perilla
    let q = (v * 11.0).round() / 11.0;
    0.35 + q * 1.3
}

impl TipoEfecto {
    pub(super) fn es_nuevo(self) -> bool {
        matches!(self, TipoEfecto::Vocoder | TipoEfecto::Convolucion | TipoEfecto::Ritmo | TipoEfecto::Granular | TipoEfecto::Transientes)
    }
    pub(super) fn nombre_nuevo(self) -> &'static str {
        match self {
            TipoEfecto::Vocoder => "Vocoder",
            TipoEfecto::Convolucion => "Reverb por convolución",
            TipoEfecto::Ritmo => "Cortes al ritmo",
            TipoEfecto::Granular => "Granular",
            TipoEfecto::Transientes => "Transientes (golpe y cola)",
            _ => "",
        }
    }
    pub(super) fn categoria_nueva(self) -> &'static str {
        match self {
            TipoEfecto::Vocoder => "Voz",
            TipoEfecto::Convolucion => "Reverb",
            TipoEfecto::Transientes => "Dinámica",
            _ => "Creativos",
        }
    }
    pub(super) fn ayuda_nueva(self) -> &'static str {
        match self {
            TipoEfecto::Vocoder => "Voz de robot: tu voz le da forma a un sintetizador que toca la nota que elijas",
            TipoEfecto::Convolucion => "Reverb de salas reales simuladas: cuarto, estudio, placa, sala, cueva o catedral",
            TipoEfecto::Ritmo => "Corta, repite, frena o da vuelta el sonido al compás (tartamudeos, medio tiempo, bombeo…)",
            TipoEfecto::Granular => "Rompe el sonido en granitos y los vuelve a sembrar: texturas, nubes y ambientes",
            TipoEfecto::Transientes => "Más o menos golpe al inicio de cada sonido, y más o menos cola",
            _ => "",
        }
    }
    pub(super) fn perillas_nuevas(self) -> [&'static str; 4] {
        match self {
            TipoEfecto::Vocoder => ["Nota", "Bandas", "Formante", "Aire"],
            TipoEfecto::Convolucion => ["Sala", "Tamaño", "Brillo", "Pre-retardo"],
            TipoEfecto::Ritmo => ["Patrón", "Duración", "Suavizado", "Fuerza"],
            TipoEfecto::Granular => ["Tamaño", "Densidad", "Dispersión", "Tono"],
            TipoEfecto::Transientes => ["Golpe", "Cola", "Velocidad", "Salida"],
            _ => ["", "", "", ""],
        }
    }
    pub(super) fn defecto_nuevo(self) -> ([f32; 4], f32) {
        match self {
            TipoEfecto::Vocoder => ([0.333, 0.5, 0.5, 0.15], 1.0),
            TipoEfecto::Convolucion => ([0.6, 0.5, 0.6, 0.1], 0.3),
            TipoEfecto::Ritmo => ([0.0, 0.34, 0.3, 1.0], 1.0),
            TipoEfecto::Granular => ([0.4, 0.5, 0.3, 0.5], 0.5),
            TipoEfecto::Transientes => ([0.65, 0.5, 0.5, 0.5], 1.0),
            _ => ([0.5; 4], 1.0),
        }
    }
    pub(super) fn valor_nuevo(self, k: usize, v: f32) -> String {
        match (self, k) {
            (TipoEfecto::Vocoder, 0) => {
                let m = nota_portador(v);
                format!("{}{}", NOTAS[(m % 12) as usize], m / 12 - 1)
            }
            (TipoEfecto::Vocoder, 1) => format!("{}", bandas(v)),
            (TipoEfecto::Vocoder, 2) => format!("{:+.0} st", (v - 0.5) * 24.0),
            (TipoEfecto::Convolucion, 0) => SALAS[sala(v)].to_string(),
            (TipoEfecto::Convolucion, 1) => format!("× {:.2}", tamano_ir(v)),
            (TipoEfecto::Convolucion, 3) => format!("{:.0} ms", v * 200.0),
            (TipoEfecto::Ritmo, 0) => PATRONES[patron(v)].to_string(),
            (TipoEfecto::Ritmo, 1) => DURACIONES[duracion(v)].0.to_string(),
            (TipoEfecto::Ritmo, 2) => format!("{:.0} ms", 1.0 + v * 29.0),
            (TipoEfecto::Granular, 0) => format!("{:.0} ms", grano_ms(v)),
            (TipoEfecto::Granular, 1) => format!("{:.0} /s", densidad(v)),
            (TipoEfecto::Granular, 3) => format!("{:+} st", ((v - 0.5) * 24.0).round() as i32),
            (TipoEfecto::Transientes, 0 | 1) => format!("{:+.0} %", (v - 0.5) * 200.0),
            (TipoEfecto::Transientes, 3) => format!("{:+.1} dB", (v - 0.5) * 24.0),
            _ => format!("{:.0} %", v * 100.0),
        }
    }
}

fn grano_ms(v: f32) -> f32 {
    15.0 * 20f32.powf(v) // 15 … 300 ms
}
fn densidad(v: f32) -> f32 {
    4.0 * 25f32.powf(v) // 4 … 100 granos por segundo
}

// ---------------------------------------------------------------- estados

pub(super) enum Nuevo {
    Vocoder(Box<Vocoder>),
    Conv(Box<Conv>),
    Ritmo(Box<Ritmo>),
    Granular(Box<Granular>),
    Transientes(Transientes),
}

impl Nuevo {
    pub(super) fn new(tipo: TipoEfecto, sr: f32) -> Option<Nuevo> {
        Some(match tipo {
            TipoEfecto::Vocoder => Nuevo::Vocoder(Box::new(Vocoder::new())),
            TipoEfecto::Convolucion => Nuevo::Conv(Box::new(Conv::new(sr))),
            TipoEfecto::Ritmo => Nuevo::Ritmo(Box::new(Ritmo::new(sr))),
            TipoEfecto::Granular => Nuevo::Granular(Box::new(Granular::new(sr))),
            TipoEfecto::Transientes => Nuevo::Transientes(Transientes::default()),
            _ => return None,
        })
    }
}

impl Proceso {
    pub(super) fn procesar_nuevo(&mut self, l: &mut [f32], r: &mut [f32], e: &EfectoP, pasos_s: f32) {
        let sr = self.sr;
        let mezcla = e.mezcla.clamp(0.0, 1.0);
        let Some(nv) = self.nv.as_mut() else { return };
        match nv {
            Nuevo::Vocoder(v) => v.procesar(l, r, e, mezcla, sr),
            Nuevo::Conv(c) => c.procesar(l, r, e, mezcla, sr),
            Nuevo::Ritmo(c) => c.procesar(l, r, e, mezcla, sr, pasos_s),
            Nuevo::Granular(g) => g.procesar(l, r, e, mezcla, sr),
            Nuevo::Transientes(t) => t.procesar(l, r, e, mezcla, sr),
        }
    }
}

// ---------------------------------------------------------------- vocoder

const MAX_BANDAS: usize = 32;

pub(super) struct Vocoder {
    analisis: [Biquad; MAX_BANDAS],
    sintesis: [[Biquad; MAX_BANDAS]; 2],
    env: [f32; MAX_BANDAS],
    clave: [f32; 3],
    n: usize,
    fase: [f32; 3],
    rng: Rng,
    /// filtro que realza los agudos de la voz antes de analizarla (se entienden mejor las palabras)
    pre: Biquad,
    nivel: f32,
}

impl Vocoder {
    fn new() -> Vocoder {
        Vocoder {
            analisis: [Biquad::default(); MAX_BANDAS],
            sintesis: [[Biquad::default(); MAX_BANDAS]; 2],
            env: [0.0; MAX_BANDAS],
            clave: [-1.0; 3],
            n: 0,
            fase: [0.0, 0.33, 0.66],
            rng: Rng(0x9E37_79B9),
            pre: Biquad::default(),
            nivel: 0.0,
        }
    }
    fn procesar(&mut self, l: &mut [f32], r: &mut [f32], e: &EfectoP, mezcla: f32, sr: f32) {
        let p = e.p;
        let clave = [p[1], p[2], sr];
        if clave != self.clave {
            self.clave = clave;
            self.n = bandas(p[1]);
            let formante = 2f32.powf((p[2] - 0.5) * 2.0);
            let (f0, f1) = (110.0f32, 7500.0f32.min(sr * 0.45));
            let q = 1.4 * self.n as f32 / 8.0;
            for b in 0..self.n {
                let f = f0 * (f1 / f0).powf(b as f32 / (self.n - 1) as f32);
                self.analisis[b] = Biquad::new(FType::Band, f, q, 0.0, sr);
                for c in 0..2 {
                    self.sintesis[c][b] = Biquad::new(FType::Band, (f * formante).min(sr * 0.45), q, 0.0, sr);
                }
            }
            self.pre = Biquad::new(FType::HighShelf, 2500.0, 0.7, 6.0, sr);
        }
        let f = crate::dsp::mtof(nota_portador(p[0]) as f32);
        // dos sierras un poco desafinadas (una por lado) y una octava abajo para cuerpo
        let inc = [f / sr * 1.003, f / sr * 0.997, f / sr * 0.5];
        let aire = p[3] * p[3];
        let (at, re) = ((-1.0 / (0.004 * sr)).exp(), (-1.0 / (0.035 * sr)).exp());
        let ganancia = 3.2 * (self.n as f32 / 16.0).sqrt();
        for i in 0..l.len().min(r.len()) {
            let x = self.pre.run((l[i] + r[i]) * 0.5);
            let mut port = [0.0f32; 2];
            for k in 0..3 {
                self.fase[k] = (self.fase[k] + inc[k]).fract();
            }
            let sub = 2.0 * self.fase[2] - 1.0;
            for c in 0..2 {
                let saw = 2.0 * self.fase[c] - 1.0;
                port[c] = (saw * 0.8 + sub * 0.35) * (1.0 - aire) + self.rng.next() * aire * 1.2;
            }
            let (mut ol, mut or) = (0.0, 0.0);
            for b in 0..self.n {
                let a = self.analisis[b].run(x).abs();
                let k = if a > self.env[b] { at } else { re };
                self.env[b] = a + (self.env[b] - a) * k;
                ol += self.sintesis[0][b].run(port[0]) * self.env[b];
                or += self.sintesis[1][b].run(port[1]) * self.env[b];
            }
            let (wl, wr) = ((ol * ganancia).tanh(), (or * ganancia).tanh());
            self.nivel = self.nivel.max(wl.abs());
            l[i] = l[i] * (1.0 - mezcla) + wl * mezcla;
            r[i] = r[i] * (1.0 - mezcla) + wr * mezcla;
        }
    }
}

// ---------------------------------------------------------------- reverb por convolución

/// Tamaño del bloque de la convolución (la cola llega con este retraso, como un pre-retardo).
const B: usize = 1024;
const MAX_IR_S: f32 = 5.5;

pub(super) struct Conv {
    fft: Arc<dyn RealToComplex<f32>>,
    ifft: Arc<dyn ComplexToReal<f32>>,
    /// respuesta de la sala por partes, ya en frecuencia: [lado][parte][bin]
    h: [Vec<Complex32>; 2],
    partes: usize,
    /// espectros de la entrada de los últimos bloques (anillo)
    x: Vec<Complex32>,
    cabeza: usize,
    entrada: Vec<f32>,
    previo: Vec<f32>,
    salida: [Vec<f32>; 2],
    lleno: usize,
    marco: Vec<f32>,
    esp: Vec<Complex32>,
    acum: Vec<Complex32>,
    tmp: Vec<Complex32>,
    clave: [f32; 2],
    // pre-retardo y brillo de la cola
    pre: Vec<[f32; 2]>,
    pre_pos: usize,
    tono: [Biquad; 2],
    tono_clave: f32,
}

impl Conv {
    fn new(sr: f32) -> Conv {
        let mut pl = RealFftPlanner::<f32>::new();
        let fft = pl.plan_fft_forward(2 * B);
        let ifft = pl.plan_fft_inverse(2 * B);
        let tmp = vec![Complex32::new(0.0, 0.0); fft.get_scratch_len().max(ifft.get_scratch_len())];
        Conv {
            esp: fft.make_output_vec(),
            acum: fft.make_output_vec(),
            fft,
            ifft,
            h: [Vec::new(), Vec::new()],
            partes: 0,
            x: Vec::new(),
            cabeza: 0,
            entrada: vec![0.0; B],
            previo: vec![0.0; B],
            salida: [vec![0.0; B], vec![0.0; B]],
            lleno: 0,
            marco: vec![0.0; 2 * B],
            tmp,
            clave: [-1.0; 2],
            pre: vec![[0.0; 2]; (sr * 0.21) as usize + 2],
            pre_pos: 0,
            tono: [Biquad::default(); 2],
            tono_clave: -1.0,
        }
    }

    /// Genera la respuesta de la sala (ruido que decae, más oscuro con el tiempo, con ecos tempranos).
    fn armar_sala(&mut self, tipo: usize, tamano: f32, sr: f32) {
        let (largo, tempranas, brillo) = SALAS_DATOS[tipo];
        let rt = (largo * tamano).min(MAX_IR_S - 0.2);
        let n = ((rt + 0.15) * sr) as usize;
        let mut rng = Rng(0x1234_5677 ^ (tipo as u32 * 7919));
        let mut ir = [vec![0.0f32; n], vec![0.0f32; n]];
        for (c, lado) in ir.iter_mut().enumerate() {
            let mut lp = 0.0f32;
            for (i, s) in lado.iter_mut().enumerate() {
                let t = i as f32 / sr;
                let decae = (-6.9 * t / rt).exp();
                // la cola se oscurece: el filtro se cierra a medida que pasa el tiempo
                let corte = (brillo * (1.0 - t / (rt * 1.3)).max(0.08)).clamp(0.05, 0.99);
                let ruido = rng.next();
                lp += (ruido - lp) * corte;
                // entrada suave (sin clic al principio)
                let ataque = (t / 0.006).min(1.0);
                *s = lp * decae * ataque;
            }
            // reflexiones tempranas: ecos sueltos en los primeros 80 ms (más en salas chicas y cuevas)
            if tempranas > 0.0 {
                for k in 0..10 {
                    let t = 0.004 + rng.unit() * 0.075 * tamano;
                    let i = (t * sr) as usize + c * 7;
                    if i < n {
                        lado[i] += (rng.next().signum()) * tempranas * 0.5 * (-(k as f32) * 0.18).exp();
                    }
                }
            }
        }
        // misma energía en todas las salas: suena parecido de fuerte al cambiar
        let energia = (ir[0].iter().chain(ir[1].iter()).map(|x| x * x).sum::<f32>() / 2.0).sqrt().max(1e-6);
        let escala = 0.55 / energia;
        self.partes = n.div_ceil(B);
        let bins = B + 1;
        for c in 0..2 {
            let mut h = vec![Complex32::new(0.0, 0.0); self.partes * bins];
            for k in 0..self.partes {
                self.marco.iter_mut().for_each(|v| *v = 0.0);
                for j in 0..B {
                    if let Some(v) = ir[c].get(k * B + j) {
                        self.marco[j] = v * escala;
                    }
                }
                let _ = self.fft.process_with_scratch(&mut self.marco, &mut self.esp, &mut self.tmp);
                h[k * bins..(k + 1) * bins].copy_from_slice(&self.esp);
            }
            self.h[c] = h;
        }
        self.x = vec![Complex32::new(0.0, 0.0); self.partes * bins];
        self.cabeza = 0;
    }

    fn bloque(&mut self) {
        let bins = B + 1;
        // marco = bloque anterior + bloque actual (solapar y guardar)
        self.marco[..B].copy_from_slice(&self.previo);
        self.marco[B..].copy_from_slice(&self.entrada);
        self.previo.copy_from_slice(&self.entrada);
        let _ = self.fft.process_with_scratch(&mut self.marco, &mut self.esp, &mut self.tmp);
        self.cabeza = (self.cabeza + self.partes - 1) % self.partes.max(1);
        let c0 = self.cabeza * bins;
        self.x[c0..c0 + bins].copy_from_slice(&self.esp);
        let norma = 1.0 / (2 * B) as f32;
        for lado in 0..2 {
            self.acum.iter_mut().for_each(|v| *v = Complex32::new(0.0, 0.0));
            for k in 0..self.partes {
                let xi = ((self.cabeza + k) % self.partes) * bins;
                let hi = k * bins;
                let (xs, hs) = (&self.x[xi..xi + bins], &self.h[lado][hi..hi + bins]);
                for ((a, x), h) in self.acum.iter_mut().zip(xs).zip(hs) {
                    *a += x * h;
                }
            }
            // los bins de los extremos deben ser reales para la inversa
            self.acum[0].im = 0.0;
            self.acum[B].im = 0.0;
            let _ = self.ifft.process_with_scratch(&mut self.acum, &mut self.marco, &mut self.tmp);
            for j in 0..B {
                self.salida[lado][j] = self.marco[B + j] * norma;
            }
        }
    }

    fn procesar(&mut self, l: &mut [f32], r: &mut [f32], e: &EfectoP, mezcla: f32, sr: f32) {
        let p = e.p;
        let clave = [sala(p[0]) as f32, tamano_ir(p[1])];
        if clave != self.clave {
            self.clave = clave;
            self.armar_sala(clave[0] as usize, clave[1], sr);
        }
        if self.tono_clave != p[2] {
            self.tono_clave = p[2];
            let f = 1500.0 * 10f32.powf(p[2]); // 1,5 … 15 kHz
            for c in 0..2 {
                self.tono[c] = Biquad::new(FType::Low, f.min(sr * 0.45), 0.6, 0.0, sr);
            }
        }
        // el bloque de la convolución ya retrasa ~21 ms: el pre-retardo agrega lo que falta
        let pre = ((p[3] * 0.2 * sr) as usize).min(self.pre.len() - 1);
        let np = self.pre.len();
        for i in 0..l.len().min(r.len()) {
            self.pre[self.pre_pos] = [l[i], r[i]];
            let d = self.pre[(self.pre_pos + np - pre) % np];
            self.pre_pos = (self.pre_pos + 1) % np;
            self.entrada[self.lleno] = (d[0] + d[1]) * 0.5;
            let wl = self.tono[0].run(self.salida[0][self.lleno]);
            let wr = self.tono[1].run(self.salida[1][self.lleno]);
            self.lleno += 1;
            if self.lleno == B {
                self.lleno = 0;
                self.bloque();
            }
            l[i] = l[i] * (1.0 - mezcla) + wl * mezcla;
            r[i] = r[i] * (1.0 - mezcla) + wr * mezcla;
        }
    }
}

// ---------------------------------------------------------------- cortes al ritmo

pub(super) struct Ritmo {
    buf: [Vec<f32>; 2],
    pos: usize,
    /// reloj propio (en pasos) para cuando la canción está parada
    reloj: f64,
    /// retraso con que se leía y retraso del que se viene (para fundir los saltos)
    d_viejo: f32,
    d_nuevo: f32,
    fundido: f32,
    g: f32,
}

impl Ritmo {
    fn new(sr: f32) -> Ritmo {
        let n = (sr * 12.0) as usize;
        Ritmo { buf: [vec![0.0; n], vec![0.0; n]], pos: 0, reloj: 0.0, d_viejo: 0.0, d_nuevo: 0.0, fundido: 1.0, g: 1.0 }
    }

    /// Para la posición `t` (pasos desde el inicio del ciclo de `largo` pasos) devuelve
    /// (retraso en pasos, volumen 0…1).
    fn patron(k: usize, t: f64, largo: f64) -> (f64, f32) {
        let paso = t.rem_euclid(1.0) as f32;
        let entero = t.floor() as i64;
        let negra = t.rem_euclid(4.0) as f32 / 4.0;
        let mitad = largo / 2.0;
        match k {
            // bombeo: baja al inicio de cada negra y vuelve a subir (como un sidechain)
            0 => (0.0, (negra * 1.6).min(1.0).powf(1.5)),
            // puertas: el volumen se abre y se cierra con la cuadrícula
            1 => (0.0, if paso < 0.55 { 1.0 } else { 0.0 }),
            2 => (0.0, if t.rem_euclid(2.0) < 1.1 { 1.0 } else { 0.0 }),
            3 => {
                const P: [u8; 16] = [1, 0, 1, 1, 0, 1, 1, 0, 1, 0, 1, 1, 0, 1, 0, 1];
                (0.0, if P[entero.rem_euclid(16) as usize] == 1 && paso < 0.8 { 1.0 } else { 0.0 })
            }
            // tartamudeo: la segunda mitad repite trocitos cada vez más cortos
            4 => {
                if t < mitad {
                    (0.0, 1.0)
                } else {
                    let r = t - mitad;
                    let trozo = if r < mitad / 2.0 { 1.0 } else if r < mitad * 0.75 { 0.5 } else { 0.25 };
                    ((r / trozo).floor() * trozo, 1.0)
                }
            }
            // repetir: cada negra repite su primera corchea
            5 => {
                let r = t.rem_euclid(4.0);
                ((r / 2.0).floor() * 2.0, 1.0)
            }
            // medio tiempo: todo suena a la mitad de velocidad (y una octava abajo)
            6 => (t / 2.0, 1.0),
            // frenada: el último cuarto del ciclo se frena como una cinta
            7 => {
                let ini = largo * 0.75;
                if t < ini {
                    (0.0, 1.0)
                } else {
                    let u = (t - ini) / (largo - ini);
                    let recorrido = (u - u * u / 2.0) * (largo - ini);
                    (t - ini - recorrido, (1.0 - u as f32).sqrt())
                }
            }
            // reversa: cada segunda negra suena al revés la negra anterior
            8 => {
                let r = t.rem_euclid(8.0);
                if r < 4.0 {
                    (0.0, 1.0)
                } else {
                    (2.0 * (r - 4.0), 1.0)
                }
            }
            // acelerón: la segunda mitad vuelve a tocar todo el ciclo al doble de velocidad
            _ => {
                if t < mitad {
                    (0.0, 1.0)
                } else {
                    (largo - t, 1.0)
                }
            }
        }
    }

    fn procesar(&mut self, l: &mut [f32], r: &mut [f32], e: &EfectoP, mezcla: f32, sr: f32, pasos_s: f32) {
        let p = e.p;
        let k = patron(p[0]);
        let largo = DURACIONES[duracion(p[1])].1;
        let fundir = 1.0 / ((0.001 + p[2] * 0.029) * sr);
        let profundidad = p[3];
        let paso_muestra = pasos_s as f64 / sr as f64;
        let inicio = POSICION.with(|c| c.get());
        let n = self.buf[0].len();
        let suave = (-1.0 / ((0.001 + p[2] * 0.012) * sr)).exp();
        for i in 0..l.len().min(r.len()) {
            self.buf[0][self.pos] = l[i];
            self.buf[1][self.pos] = r[i];
            let t = match inicio {
                Some(s) => s + i as f64 * paso_muestra,
                None => self.reloj,
            };
            self.reloj += paso_muestra;
            let (d_pasos, g) = Ritmo::patron(k, t.rem_euclid(largo), largo);
            let d = ((d_pasos / paso_muestra) as f32).clamp(0.0, (n - 4) as f32);
            // un salto del retraso (más de 2 ms) se funde para que no haga clic
            if (d - self.d_nuevo).abs() > sr * 0.002 {
                self.d_viejo = self.d_nuevo;
                self.fundido = 0.0;
            }
            self.d_nuevo = d;
            let leer = |b: &Vec<f32>, d: f32| {
                let x = self.pos as f32 + n as f32 - d;
                let i0 = x as usize;
                let fr = x - i0 as f32;
                let a = b[i0 % n];
                let c = b[(i0 + 1) % n];
                a + (c - a) * fr
            };
            let (mut wl, mut wr) = (leer(&self.buf[0], d), leer(&self.buf[1], d));
            if self.fundido < 1.0 {
                let f = self.fundido;
                wl = wl * f + leer(&self.buf[0], self.d_viejo) * (1.0 - f);
                wr = wr * f + leer(&self.buf[1], self.d_viejo) * (1.0 - f);
                self.fundido = (self.fundido + fundir).min(1.0);
            }
            let objetivo = 1.0 - profundidad * (1.0 - g);
            self.g = objetivo + (self.g - objetivo) * suave;
            self.pos = (self.pos + 1) % n;
            l[i] = l[i] * (1.0 - mezcla) + wl * self.g * mezcla;
            r[i] = r[i] * (1.0 - mezcla) + wr * self.g * mezcla;
        }
    }
}

// ---------------------------------------------------------------- granular

const MAX_GRANOS: usize = 48;

#[derive(Clone, Copy, Default)]
struct Grano {
    vivo: bool,
    /// posición de lectura (muestras hacia atrás desde donde se escribe)
    atras: f32,
    paso: f32,
    edad: f32,
    largo: f32,
    pan: [f32; 2],
}

pub(super) struct Granular {
    buf: [Vec<f32>; 2],
    pos: usize,
    granos: [Grano; MAX_GRANOS],
    hasta_el_otro: f32,
    rng: Rng,
}

impl Granular {
    fn new(sr: f32) -> Granular {
        let n = (sr * 2.5) as usize;
        Granular { buf: [vec![0.0; n], vec![0.0; n]], pos: 0, granos: [Grano::default(); MAX_GRANOS], hasta_el_otro: 0.0, rng: Rng(0xBADC_0FFE) }
    }
    fn procesar(&mut self, l: &mut [f32], r: &mut [f32], e: &EfectoP, mezcla: f32, sr: f32) {
        let p = e.p;
        let largo = grano_ms(p[0]) / 1000.0 * sr;
        let cada = sr / densidad(p[1]);
        let dispersion = p[2] * sr * 1.5;
        let semis = ((p[3] - 0.5) * 24.0).round();
        let ratio = 2f32.powf(semis / 12.0);
        // cuántos granos suenan a la vez (para que el volumen no cambie con la densidad)
        let solapados = (largo / cada).max(1.0);
        let norma = 1.0 / solapados.sqrt() * 1.2;
        let n = self.buf[0].len();
        for i in 0..l.len().min(r.len()) {
            self.buf[0][self.pos] = l[i];
            self.buf[1][self.pos] = r[i];
            self.hasta_el_otro -= 1.0;
            if self.hasta_el_otro <= 0.0 {
                self.hasta_el_otro += cada * (0.7 + 0.6 * self.rng.unit());
                if let Some(g) = self.granos.iter_mut().find(|g| !g.vivo) {
                    // el grano empieza lo bastante atrás para no alcanzar a la escritura
                    let margen = (largo * (ratio - 1.0)).max(0.0) + 64.0;
                    let atras = (margen + self.rng.unit() * dispersion).min((n - 8) as f32 - largo * ratio.max(1.0));
                    let pan = self.rng.next() * 0.6;
                    *g = Grano { vivo: true, atras: atras.max(margen), paso: 1.0 - ratio, edad: 0.0, largo, pan: [(1.0 - pan).min(1.0), (1.0 + pan).min(1.0)] };
                }
            }
            let (mut wl, mut wr) = (0.0, 0.0);
            for g in self.granos.iter_mut().filter(|g| g.vivo) {
                let x = self.pos as f32 + n as f32 - g.atras;
                let i0 = x as usize;
                let fr = x - i0 as f32;
                let v = |b: &Vec<f32>| b[i0 % n] + (b[(i0 + 1) % n] - b[i0 % n]) * fr;
                let ventana = (PI * g.edad / g.largo).sin().powi(2);
                wl += v(&self.buf[0]) * ventana * g.pan[0];
                wr += v(&self.buf[1]) * ventana * g.pan[1];
                // la escritura avanza 1 y la lectura `ratio`: lo de atrás cambia en (1 - ratio)
                g.atras += g.paso;
                g.edad += 1.0;
                if g.edad >= g.largo || g.atras < 2.0 || g.atras > (n - 4) as f32 {
                    g.vivo = false;
                }
            }
            self.pos = (self.pos + 1) % n;
            l[i] = l[i] * (1.0 - mezcla) + wl * norma * mezcla;
            r[i] = r[i] * (1.0 - mezcla) + wr * norma * mezcla;
        }
    }
}

// ---------------------------------------------------------------- transientes

#[derive(Default)]
pub(super) struct Transientes {
    rapido: f32,
    lento: f32,
    cola_larga: f32,
    cola_corta: f32,
    g: f32,
}

impl Transientes {
    fn procesar(&mut self, l: &mut [f32], r: &mut [f32], e: &EfectoP, mezcla: f32, sr: f32) {
        let p = e.p;
        let golpe = (p[0] - 0.5) * 2.0;
        let cola = (p[1] - 0.5) * 2.0;
        let vel = 0.4 + (1.0 - p[2]) * 1.6;
        let salida = db((p[3] - 0.5) * 24.0);
        let k = |s: f32| (-1.0 / (s * vel * sr)).exp();
        let (a_r, a_l, rel) = (k(0.0008), k(0.025), k(0.12));
        let (rel_larga, rel_corta, at) = (k(0.45), k(0.06), k(0.002));
        if self.g == 0.0 {
            self.g = 1.0;
        }
        let suave = k(0.002);
        for i in 0..l.len().min(r.len()) {
            let x = l[i].abs().max(r[i].abs());
            let sigue = |env: &mut f32, ataque: f32, suelta: f32| {
                let c = if x > *env { ataque } else { suelta };
                *env = x + (*env - x) * c;
            };
            sigue(&mut self.rapido, a_r, rel);
            sigue(&mut self.lento, a_l, rel);
            sigue(&mut self.cola_larga, at, rel_larga);
            sigue(&mut self.cola_corta, at, rel_corta);
            let eps = 1e-5;
            // golpe: la envolvente rápida le gana a la lenta al empezar cada sonido
            let dif_golpe = (20.0 * ((self.rapido + eps) / (self.lento + eps)).log10()).clamp(0.0, 24.0);
            // cola: la envolvente que suelta lento le gana a la que suelta rápido cuando el sonido se apaga
            let dif_cola = (20.0 * ((self.cola_larga + eps) / (self.cola_corta + eps)).log10()).clamp(0.0, 24.0);
            let g_db = (golpe * dif_golpe * 1.2 + cola * dif_cola * 1.0).clamp(-24.0, 18.0);
            let obj = db(g_db);
            self.g = obj + (self.g - obj) * suave;
            let g = self.g * salida;
            l[i] = l[i] * (1.0 - mezcla) + l[i] * g * mezcla;
            r[i] = r[i] * (1.0 - mezcla) + r[i] * g * mezcla;
        }
    }
}

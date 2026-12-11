//! Cómo se ve cada cuadro del video: fondo (portada difuminada o degradado), la portada, el nombre de
//! la canción, el sonido dibujado (barras, círculo, onda o vinilo), la letra del karaoke, la barra de
//! avance y la marca. Todo se mide en proporción al tamaño del video, así la vista previa chica y el
//! video final se ven iguales.
use super::lienzo::{Col, Imagen, Letra, Lienzo};
use crate::media::Buf;
use crate::project::Palabra;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

pub const ESTILOS: [&str; 4] = ["Portada", "Círculo", "Onda", "Vinilo"];
pub const PALETAS: [&str; 6] = ["De la portada", "NoName", "Atardecer", "Neón", "Oro", "Hielo"];
pub const FORMATOS: [(&str, &str, usize, usize); 3] = [("Vertical", "Historias, Reels y TikTok (9:16)", 1080, 1920), ("Cuadrado", "Publicación (1:1)", 1080, 1080), ("Horizontal", "YouTube (16:9)", 1920, 1080)];

#[derive(Clone, Debug, PartialEq)]
pub struct Ajustes {
    pub estilo: usize,
    pub paleta: usize,
    pub formato: usize,
    pub titulo: String,
    pub artista: String,
    /// fondo con la portada difuminada (si no, degradado de la paleta)
    pub fondo_portada: bool,
    pub letra: bool,
    pub marca: bool,
    pub particulas: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Ajustes { estilo: 0, paleta: 0, formato: 0, titulo: String::new(), artista: String::new(), fondo_portada: true, letra: true, marca: true, particulas: true }
    }
}

/// Colores de una paleta: (fondo arriba, fondo abajo, color principal, color secundario).
fn paleta(i: usize, vivo: Option<Col>) -> (Col, Col, Col, Col) {
    match i {
        1 => ([14, 12, 16], [34, 8, 20], [255, 0, 60], [0, 229, 255]),
        2 => ([36, 12, 48], [96, 34, 44], [255, 146, 64], [255, 70, 130]),
        3 => ([6, 6, 24], [26, 0, 48], [0, 255, 170], [210, 40, 255]),
        4 => ([16, 13, 8], [44, 32, 12], [255, 202, 90], [255, 240, 205]),
        5 => ([6, 16, 28], [12, 44, 66], [120, 220, 255], [240, 250, 255]),
        _ => {
            let c = vivo.unwrap_or([255, 0, 60]);
            let oscuro = [c[0] / 9, c[1] / 9, c[2] / 9];
            let medio = [c[0] / 4, c[1] / 4, c[2] / 4];
            // secundario: el mismo color más claro
            let claro = [c[0].saturating_add(70), c[1].saturating_add(70), c[2].saturating_add(70)];
            (oscuro, medio, c, claro)
        }
    }
}

pub struct Escena {
    pub aj: Ajustes,
    pub w: usize,
    pub h: usize,
    portada: Option<Imagen>,
    fondo: Lienzo,
    negrita: Arc<Letra>,
    normal: Arc<Letra>,
    colores: (Col, Col, Col, Col),
}

/// Lo que se ve del sonido en un cuadro: barras (0..1, de graves a agudos) y golpe de graves.
#[derive(Clone, Default)]
pub struct Sonido {
    pub barras: Vec<f32>,
    pub graves: f32,
}

/// Escucha la canción cuadro a cuadro (en orden: suaviza de un cuadro al siguiente).
pub struct Oido {
    fft: Arc<dyn RealToComplex<f32>>,
    ventana: Vec<f32>,
    entrada: Vec<f32>,
    salida: Vec<realfft::num_complex::Complex<f32>>,
    son: Sonido,
    ultimo_t: f64,
}

impl Default for Oido {
    fn default() -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(N_FFT);
        let entrada = fft.make_input_vec();
        let salida = fft.make_output_vec();
        let ventana = (0..N_FFT).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N_FFT as f32).cos()).collect();
        Oido { fft, ventana, entrada, salida, son: Sonido::default(), ultimo_t: -1.0 }
    }
}

/// Cuántas barras usa cada estilo.
pub fn barras_de(estilo: usize) -> usize {
    match estilo {
        1 => 72,
        3 => 40,
        _ => 48,
    }
}

pub const N_FFT: usize = 2048;

impl Escena {
    pub fn new(aj: Ajustes, w: usize, h: usize, portada: Option<Imagen>, negrita: Arc<Letra>, normal: Arc<Letra>) -> Escena {
        let vivo = portada.as_ref().map(|p| p.color_vivo());
        let colores = paleta(aj.paleta, vivo);
        let mut fondo = Lienzo::new(w, h);
        match (&portada, aj.fondo_portada) {
            (Some(p), true) => {
                // difuminado: se achica mucho y se vuelve a estirar
                let chica = p.achicar(14, 14);
                fondo.imagen_fondo(&chica, 0.42);
                fondo.vineta(0.55);
            }
            _ => {
                fondo.degradado(colores.0, colores.1);
                let u = w.min(h) as f32;
                fondo.brillo(w as f32 * 0.5, h as f32 * 0.38, u * 0.7, colores.2, 0.10);
                fondo.vineta(0.45);
            }
        }
        Escena { aj, w, h, portada, fondo, negrita, normal, colores }
    }
}

impl Oido {

    /// Lo que suena en el segundo `t`, en `n` barras.
    pub fn oir(&mut self, audio: &Buf, t: f64, n: usize) -> Sonido {
        let saltar = self.ultimo_t < 0.0 || (t - self.ultimo_t).abs() > 0.2 || t < self.ultimo_t;
        self.ultimo_t = t;
        self.espectro(audio, t, n, saltar);
        self.son.clone()
    }

    fn espectro(&mut self, audio: &Buf, t: f64, n: usize, saltar: bool) {
        let fr = audio.frames();
        let c = (t * audio.sr as f64) as i64 - N_FFT as i64 / 2;
        for i in 0..N_FFT {
            let j = c + i as i64;
            let v = if j >= 0 && (j as usize) < fr {
                let (l, r) = audio.at(j as usize);
                (l + r) * 0.5
            } else {
                0.0
            };
            self.entrada[i] = v * self.ventana[i];
        }
        let _ = self.fft.process(&mut self.entrada, &mut self.salida);
        let sr = audio.sr;
        let bin = |f: f32| ((f / sr * N_FFT as f32) as usize).clamp(1, N_FFT / 2 - 1);
        if self.son.barras.len() != n {
            self.son.barras = vec![0.0; n];
        }
        let (fmin, fmax) = (38.0f32, 14_000.0f32);
        let mut graves = 0.0;
        for k in 0..n {
            let fa = fmin * (fmax / fmin).powf(k as f32 / n as f32);
            let fb = fmin * (fmax / fmin).powf((k + 1) as f32 / n as f32);
            let (a, b) = (bin(fa), bin(fb).max(bin(fa) + 1));
            let mut m = 0.0f32;
            for x in &self.salida[a..b] {
                m = m.max(x.norm());
            }
            // los agudos tienen menos energía: se les da una ayuda para que se vean
            let db = 20.0 * (m / (N_FFT as f32 * 0.25) + 1e-9).log10() + 4.5 * (k as f32 / n as f32) * 3.0;
            let v = ((db + 58.0) / 52.0).clamp(0.0, 1.0);
            if k < n / 10 + 1 {
                graves += v;
            }
            let antes = self.son.barras[k];
            // sube rápido, baja despacio (cuadros seguidos); al saltar a otro momento, sin memoria
            self.son.barras[k] = if saltar { v } else if v > antes { antes + (v - antes) * 0.75 } else { antes + (v - antes) * 0.22 };
        }
        let g = (graves / (n / 10 + 1) as f32).powf(1.6);
        self.son.graves = if saltar { g } else if g > self.son.graves { self.son.graves + (g - self.son.graves) * 0.7 } else { self.son.graves + (g - self.son.graves) * 0.18 };
    }
}

impl Escena {
    /// Dibuja el cuadro del segundo `t` (tiempo de la canción). `desde`/`hasta` = tramo del video.
    pub fn cuadro(&self, out: &mut Lienzo, audio: &Buf, son: &Sonido, karaoke: &[Vec<Palabra>], t: f64, desde: f64, hasta: f64) {
        let (w, h) = (self.w as f32, self.h as f32);
        let u = w.min(h);
        let ancho = w > h * 1.2;
        out.copiar_de(&self.fondo);
        let (_, _, c1, c2) = self.colores;
        let golpe = son.graves;
        if self.aj.particulas {
            particulas(out, t, golpe, c2);
        }
        // zona de la portada y de los textos según el formato
        let cuadrado = !ancho && h <= w * 1.3;
        let (cx, cy, lado) = if ancho { (w * 0.3, h * 0.5, h * 0.56) } else if !cuadrado { (w * 0.5, h * 0.36, w * 0.66) } else { (w * 0.5, h * 0.27, w * 0.36) };
        match self.aj.estilo {
            1 => self.estilo_circulo(out, son, cx, cy, lado, golpe),
            2 => self.estilo_onda(out, audio, son, t, cx, cy, lado, ancho),
            3 => self.estilo_vinilo(out, t, cx, cy, lado, golpe),
            _ => self.estilo_portada(out, cx, cy, lado, golpe),
        }
        // textos: debajo de la portada (o a la derecha en horizontal)
        let (tx, ty, tw, alin) = if ancho { (w * 0.56, h * 0.36, w * 0.4, 0u8) } else { (w * 0.5, cy + lado * 0.5 + u * if cuadrado { 0.1 } else { 0.115 }, w * 0.86, 1u8) };
        let titulo = if self.aj.titulo.trim().is_empty() { "Sin título".to_string() } else { self.aj.titulo.trim().to_string() };
        let tam_t = u * if ancho { 0.075 } else if cuadrado { 0.056 } else { 0.068 };
        let renglones = self.negrita.renglones(&titulo, tam_t, tw, 2);
        let mut y = ty;
        let negrita = self.negrita.clone();
        let normal = self.normal.clone();
        for r in &renglones {
            out.texto_sombra(&negrita, r, tx, y, tam_t, [255, 255, 255], 1.0, alin);
            y += tam_t * 1.12;
        }
        if !self.aj.artista.trim().is_empty() {
            out.texto_sombra(&normal, self.aj.artista.trim(), tx, y + tam_t * 0.05, tam_t * 0.62, c2, 0.92, alin);
            y += tam_t * 0.9;
        }
        let (px0, px1, py) = if ancho { (w * 0.56, w * 0.9, h * 0.9) } else { (w * 0.1, w * 0.9, h * 0.935) };
        let con_letra = self.aj.letra && !karaoke.is_empty();
        // barras debajo del texto (estilos Portada y Vinilo); con letra, más bajitas
        // (en cuadrado no entran las barras y la letra a la vez: la letra gana)
        if matches!(self.aj.estilo, 0 | 3) && !(cuadrado && con_letra) {
            let alto = u * if con_letra || cuadrado { 0.08 } else { 0.14 };
            let by = y + u * 0.03 + alto / 2.0 + u * 0.03;
            let (bx0, bx1) = if ancho { (tx, tx + tw) } else { (w * 0.1, w * 0.9) };
            barras_abajo(out, &son.barras, bx0, bx1, by, alto, c1, c2);
            y = by + alto / 2.0;
        }
        // letra del karaoke: entre lo de arriba y la barra de avance
        if con_letra {
            let tam = u * if ancho { 0.045 } else { 0.052 };
            let ly = ((y + py) / 2.0 - tam * 0.3).max(y + tam * 1.3).min(py - tam * 2.2);
            letra(out, &negrita, karaoke, t, if ancho { tx + tw / 2.0 } else { w * 0.5 }, ly, tam, if ancho { tw } else { w * 0.88 }, c1);
        }
        // avance
        let dur = (hasta - desde).max(0.01);
        let k = ((t - desde) / dur).clamp(0.0, 1.0) as f32;
        out.rect(px0, py - u * 0.004, px1, py + u * 0.004, u * 0.004, [255, 255, 255], 0.22);
        out.rect(px0, py - u * 0.004, px0 + (px1 - px0) * k, py + u * 0.004, u * 0.004, c1, 1.0);
        out.circulo(px0 + (px1 - px0) * k, py, u * 0.011, [255, 255, 255], 1.0);
        let ts = u * 0.026;
        out.texto(&normal, &mmss(t - desde), px0, py + u * 0.045, ts, [255, 255, 255], 0.7, 0);
        out.texto(&normal, &mmss(dur), px1, py + u * 0.045, ts, [255, 255, 255], 0.7, 2);
        if self.aj.marca {
            // en vertical va abajo (arriba la tapan los nombres de las historias); si no, arriba a la derecha
            let my = if !ancho && !cuadrado { h - u * 0.022 } else { u * 0.05 };
            out.texto(&normal, "Hecho con NoName Studio", w - u * 0.03, my, u * 0.022, [255, 255, 255], 0.45, 2);
        }
    }

    fn estilo_portada(&self, out: &mut Lienzo, cx: f32, cy: f32, lado: f32, golpe: f32) {
        let l = lado * (1.0 + 0.035 * golpe);
        let (x0, y0) = (cx - l / 2.0, cy - l / 2.0);
        let r = l * 0.05;
        // sombra y brillo del color detrás
        out.brillo(cx, cy, l * 0.85, self.colores.2, 0.10 + 0.25 * golpe);
        out.rect(x0 + l * 0.02, y0 + l * 0.035, x0 + l * 1.02, y0 + l * 1.035, r, [0, 0, 0], 0.35);
        match &self.portada {
            Some(p) => out.imagen(p, x0, y0, l, l, r, false, 0.0, 1.0),
            None => portada_vacia(out, &self.negrita, x0, y0, l, r, self.colores),
        }
    }

    fn estilo_circulo(&self, out: &mut Lienzo, son: &Sonido, cx: f32, cy: f32, lado: f32, golpe: f32) {
        let r = lado * 0.33 * (1.0 + 0.05 * golpe);
        let (c1, c2) = (self.colores.2, self.colores.3);
        out.brillo(cx, cy, r * 2.4, c1, 0.12 + 0.3 * golpe);
        let n = son.barras.len().max(1);
        for k in 0..n * 2 {
            // espejo: la mitad izquierda repite la derecha
            let i = if k < n { k } else { 2 * n - 1 - k };
            let v = son.barras.get(i).copied().unwrap_or(0.0);
            let ang = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * k as f32 / (2 * n) as f32;
            let (s, c) = ang.sin_cos();
            let r0 = r * 1.1;
            let r1 = r0 + lado * 0.025 + lado * 0.16 * v;
            let col = mezclar(c1, c2, i as f32 / n as f32);
            out.linea(cx + c * r0, cy + s * r0, cx + c * r1, cy + s * r1, lado * 0.012, col, 0.95);
        }
        out.anillo(cx, cy, r * 1.04, lado * 0.008, [255, 255, 255], 0.5);
        match &self.portada {
            Some(p) => out.imagen(p, cx - r, cy - r, r * 2.0, r * 2.0, 0.0, true, 0.0, 1.0),
            None => {
                out.circulo(cx, cy, r, mezclar(self.colores.0, c1, 0.4), 1.0);
                nota(out, cx, cy, r * 0.9, [255, 255, 255], 0.9);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn estilo_onda(&self, out: &mut Lienzo, audio: &Buf, son: &Sonido, t: f64, cx: f32, cy: f32, lado: f32, ancho: bool) {
        let (w, h) = (self.w as f32, self.h as f32);
        let (c1, c2) = (self.colores.2, self.colores.3);
        // portada chica arriba; la onda cruza la pantalla
        let l = lado * 0.55;
        let (px, py) = (cx - l / 2.0, cy - lado * 0.5);
        match &self.portada {
            Some(p) => out.imagen(p, px, py, l, l, l * 0.06, false, 0.0, 1.0),
            None => portada_vacia(out, &self.negrita, px, py, l, l * 0.06, self.colores),
        }
        let (x0, x1) = if ancho { (w * 0.04, w * 0.96) } else { (0.0, w) };
        let oy = if ancho { h * 0.78 } else { cy + lado * 0.32 };
        let amp = lado * 0.22;
        let muestras = 700usize;
        let ventana = 0.05f64; // 50 ms de sonido a lo ancho
        let fr = audio.frames();
        let punto = |i: usize, desfase: f64| -> f32 {
            let s = t - ventana / 2.0 + ventana * i as f64 / muestras as f64 + desfase;
            let j = (s * audio.sr as f64) as i64;
            if j < 0 || j as usize >= fr {
                return 0.0;
            }
            let (l, r) = audio.at(j as usize);
            (l + r) * 0.5
        };
        for (capa, (col, des, alfa, gro)) in [(c2, 0.004, 0.45, lado * 0.007), (c1, 0.0, 1.0, lado * 0.009)].into_iter().enumerate() {
            let mut prev: Option<(f32, f32)> = None;
            for i in 0..=muestras {
                let x = x0 + (x1 - x0) * i as f32 / muestras as f32;
                // los extremos se apagan hacia los bordes
                let borde = (i.min(muestras - i) as f32 / (muestras as f32 * 0.12)).min(1.0);
                let y = oy - punto(i, des) * amp * 2.2 * borde;
                if let Some((a, b)) = prev {
                    out.linea(a, b, x, y, gro, col, alfa);
                }
                prev = Some((x, y));
            }
            let _ = capa;
        }
        out.brillo(w * 0.5, oy, lado * 0.6, c1, 0.06 + 0.2 * son.graves);
    }

    fn estilo_vinilo(&self, out: &mut Lienzo, t: f64, cx: f32, cy: f32, lado: f32, golpe: f32) {
        let r = lado * 0.5;
        // 33⅓ vueltas por minuto
        let giro = (t * 33.333 / 60.0 * std::f64::consts::TAU) as f32;
        out.brillo(cx, cy, r * 1.5, self.colores.2, 0.08 + 0.2 * golpe);
        out.circulo(cx + r * 0.03, cy + r * 0.05, r, [0, 0, 0], 0.4);
        out.circulo(cx, cy, r, [14, 14, 16], 1.0);
        // surcos
        let mut rr = r * 0.97;
        while rr > r * 0.42 {
            out.anillo(cx, cy, rr, 1.0f32.max(lado * 0.0015), [34, 34, 38], 0.8);
            rr -= lado * 0.012;
        }
        // reflejo que no gira (la luz está quieta)
        out.anillo(cx, cy, r * 0.75, r * 0.5, [255, 255, 255], 0.025);
        let rl = r * 0.36;
        match &self.portada {
            Some(p) => out.imagen(p, cx - rl, cy - rl, rl * 2.0, rl * 2.0, 0.0, true, giro, 1.0),
            None => {
                out.circulo(cx, cy, rl, self.colores.2, 1.0);
                let (s, c) = giro.sin_cos();
                out.linea(cx - c * rl * 0.7, cy - s * rl * 0.7, cx + c * rl * 0.7, cy + s * rl * 0.7, rl * 0.12, [255, 255, 255], 0.7);
            }
        }
        out.circulo(cx, cy, r * 0.025, [200, 200, 200], 1.0);
        // brazo
        let (bx, by) = (cx + r * 0.95, cy - r * 0.9);
        out.circulo(bx, by, r * 0.07, [70, 70, 76], 1.0);
        out.linea(bx, by, cx + r * 0.55, cy + r * 0.25, r * 0.03, [180, 180, 186], 1.0);
        out.rect(cx + r * 0.48, cy + r * 0.2, cx + r * 0.62, cy + r * 0.34, r * 0.02, [90, 90, 96], 1.0);
    }

}

#[allow(clippy::too_many_arguments)]
fn barras_abajo(out: &mut Lienzo, barras: &[f32], x0: f32, x1: f32, y: f32, alto: f32, c1: Col, c2: Col) {
    {
        let n = barras.len().max(1);
        let paso = (x1 - x0) / n as f32;
        let gro = paso * 0.62;
        for (k, v) in barras.iter().enumerate() {
            let x = x0 + paso * (k as f32 + 0.5);
            let a = (alto * (0.04 + 0.96 * v)).max(gro);
            let col = mezclar(c1, c2, k as f32 / n as f32);
            out.rect(x - gro / 2.0, y - a / 2.0, x + gro / 2.0, y + a / 2.0, gro / 2.0, col, 0.95);
        }
    }
}

/// Puntitos de luz que suben despacio (más brillantes con los graves).
fn particulas(out: &mut Lienzo, t: f64, golpe: f32, c: Col) {
    let (w, h) = (out.w as f32, out.h as f32);
    let u = w.min(h);
    for i in 0..46u32 {
        let a = hash01(i * 3 + 1);
        let b = hash01(i * 3 + 2);
        let vel = 0.02 + 0.05 * hash01(i * 3 + 3);
        let x = a * w + (t as f32 * 0.3 + i as f32).sin() * u * 0.01;
        let y = ((b - t as f32 * vel).rem_euclid(1.0)) * (h + u * 0.1) - u * 0.05;
        let r = u * (0.002 + 0.004 * hash01(i * 7 + 5));
        out.circulo(x, y, r, c, 0.18 + 0.4 * golpe);
    }
}

/// La línea que se canta en el segundo `t` (lo ya cantado en color) y la siguiente, más tenue.
fn letra(out: &mut Lienzo, f: &Letra, k: &[Vec<Palabra>], t: f64, x: f32, y: f32, tam: f32, ancho: f32, col: Col) {
    let t = t as f32;
    let empieza = |l: &Vec<Palabra>| l.first().map(|p| p.a).unwrap_or(f32::MAX);
    let termina = |l: &Vec<Palabra>| l.last().map(|p| p.b).unwrap_or(0.0);
    // línea actual: la última que ya empezó (se muestra hasta que empieza la siguiente, o 2 s después)
    let Some(i) = k.iter().rposition(|l| !l.is_empty() && empieza(l) <= t + 0.15) else {
        // antes de la primera: se anuncia
        if let Some(l) = k.iter().find(|l| !l.is_empty()) {
            if empieza(l) - t < 3.0 {
                let txt: Vec<&str> = l.iter().map(|p| p.t.as_str()).collect();
                let s = ajustar(f, &txt.join(" "), tam, ancho);
                out.texto_sombra(f, &s.0, x, y, s.1, [255, 255, 255], 0.5, 1);
            }
        }
        return;
    };
    let linea = &k[i];
    if t > termina(linea) + 2.0 && k.get(i + 1).is_none_or(|l| empieza(l) - t > 1.0) {
        return;
    }
    let texto: Vec<&str> = linea.iter().map(|p| p.t.as_str()).collect();
    let (_, tam) = ajustar(f, &texto.join(" "), tam, ancho);
    // palabra por palabra: las cantadas en color
    let total = f.ancho(&texto.join(" "), tam);
    let mut px = x - total / 2.0;
    let esp = f.ancho(" ", tam);
    for p in linea {
        let cantada = p.a <= t;
        let w = f.ancho(&p.t, tam);
        out.texto_sombra(f, &p.t, px, y, tam, if cantada { col } else { [255, 255, 255] }, if cantada { 1.0 } else { 0.85 }, 0);
        px += w + esp;
    }
    if let Some(sig) = k.get(i + 1).filter(|l| !l.is_empty()) {
        let txt: Vec<&str> = sig.iter().map(|p| p.t.as_str()).collect();
        let s = ajustar(f, &txt.join(" "), tam * 0.8, ancho);
        out.texto(f, &s.0, x, y + tam * 1.35, s.1, [255, 255, 255], 0.45, 1);
    }
}

/// Achica la letra hasta que el texto entre en el ancho.
fn ajustar(f: &Letra, s: &str, tam: f32, ancho: f32) -> (String, f32) {
    let w = f.ancho(s, tam);
    if w <= ancho {
        (s.to_string(), tam)
    } else {
        (s.to_string(), (tam * ancho / w).max(tam * 0.5))
    }
}

/// Cuadro de color con una nota cuando no hay portada.
fn portada_vacia(out: &mut Lienzo, _f: &Letra, x0: f32, y0: f32, l: f32, r: f32, c: (Col, Col, Col, Col)) {
    out.rect(x0, y0, x0 + l, y0 + l, r, mezclar(c.0, c.2, 0.35), 1.0);
    out.brillo(x0 + l * 0.3, y0 + l * 0.25, l * 0.8, c.3, 0.18);
    nota(out, x0 + l / 2.0, y0 + l / 2.0, l * 0.42, [255, 255, 255], 0.85);
}

/// Dos corcheas unidas (♫) dibujadas a mano, centradas en (cx, cy), de `tam` de alto.
fn nota(out: &mut Lienzo, cx: f32, cy: f32, tam: f32, c: Col, a: f32) {
    let r = tam * 0.16;
    let gro = tam * 0.07;
    let (x1, y1) = (cx - tam * 0.26, cy + tam * 0.32);
    let (x2, y2) = (cx + tam * 0.22, cy + tam * 0.22);
    out.circulo(x1, y1, r, c, a);
    out.circulo(x2, y2, r, c, a);
    // plicas y barra de arriba
    let (s1, s2) = (x1 + r * 0.85, x2 + r * 0.85);
    let (t1, t2) = (cy - tam * 0.42, cy - tam * 0.52);
    out.linea(s1, y1, s1, t1, gro, c, a);
    out.linea(s2, y2, s2, t2, gro, c, a);
    out.linea(s1, t1, s2, t2, gro * 2.2, c, a);
}

fn mezclar(a: Col, b: Col, t: f32) -> Col {
    let t = t.clamp(0.0, 1.0);
    [(a[0] as f32 + (b[0] as f32 - a[0] as f32) * t) as u8, (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t) as u8, (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t) as u8]
}

fn hash01(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

pub fn mmss(s: f64) -> String {
    let s = s.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

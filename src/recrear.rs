//! Recrear una canción con los instrumentos del estudio a partir de sus pistas separadas:
//! - el pulso exacto (tempo con centésimas y dónde cae el primer tiempo de cada compás), para que
//!   las pistas separadas queden alineadas con la rejilla,
//! - la batería como pasos de bombo, caja y hi-hat,
//! - el bajo y la melodía de la voz como notas,
//! - los acordes (uno por medio compás) leyendo las notas que suenan en la armonía,
//! - la tonalidad,
//! - los golpes de batería y el bajo (también un 808) sacados de la misma canción, para que el patrón
//!   suene con sus mismos sonidos,
//! - las notas reales de cada pista si llegan leídas por la IA (Basic Pitch, en la PC),
//! - el instrumento de NN Banco que más se parece a cada pista: se toca cada candidato con las mismas
//!   notas y se compara su sonido (color y caída) con la pista separada.
//!
//! Todo, menos Basic Pitch, es análisis clásico y se puede probar solo.
use crate::analisis;
use crate::dsp::{Biquad, FType};
use crate::media::Buf;
use realfft::RealFftPlanner;

/// Tempo y comienzo del primer compás.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulso {
    pub bpm: f32,
    /// segundos donde cae un primer tiempo de compás (el primero de la canción, dentro del primer compás)
    pub inicio: f32,
}

impl Pulso {
    /// Segundos de un paso (semicorchea).
    pub fn paso_s(&self) -> f32 {
        60.0 / self.bpm / 4.0
    }
    /// Paso más cercano a un segundo de la canción (puede ser negativo antes del inicio).
    pub fn paso(&self, t: f32) -> i64 {
        ((t - self.inicio) / self.paso_s()).round() as i64
    }
}

/// Una nota en pasos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotaPaso {
    pub s: u32,
    pub l: u32,
    pub m: u8,
    pub v: f32,
}

/// Notas leídas por la IA (Basic Pitch): (inicio en s, fin en s, nota MIDI, fuerza 0..1).
pub type NotasIa = Vec<(f32, f32, u8, f32)>;

/// Una pista separada que se recrea con notas (todo menos la batería).
pub struct Fuente<'a> {
    /// "vocals", "bass", "guitar", "piano", "other" o "instrumental"
    pub tipo: &'a str,
    pub audio: &'a Buf,
    /// notas leídas por la IA (si no hay, se usa el análisis clásico)
    pub notas_ia: Option<&'a NotasIa>,
}

/// Una parte de la recreación tocada por un instrumento.
#[derive(Clone, Debug, Default)]
pub struct Parte {
    /// tipo de la pista de donde sale ("bass", "vocals", "guitar"…; "acordes" si son los acordes)
    pub tipo: String,
    pub nombre: String,
    pub notas: Vec<NotaPaso>,
    /// instrumento de NN Banco que más se parece a la pista
    pub prog: u16,
    /// volumen del canal para que suene tan fuerte como la pista
    pub vol: f32,
}

/// Un sonido sacado de la misma canción (mono).
#[derive(Clone, Debug, Default)]
pub struct Muestra {
    pub audio: Vec<f32>,
    pub sr: f32,
    /// nota en la que suena, con fracción (solo el bajo)
    pub raiz: f32,
}

/// Golpes de batería y nota del bajo sacados de las pistas separadas.
#[derive(Clone, Debug, Default)]
pub struct Muestras {
    pub bombo: Option<Muestra>,
    pub caja: Option<Muestra>,
    pub hihat: Option<Muestra>,
    pub bajo: Option<Muestra>,
}

/// Lo que se recreó.
#[derive(Clone, Debug, Default)]
pub struct Recreacion {
    pub pulso: Option<Pulso>,
    /// (tónica, ¿menor?)
    pub tono: Option<(u8, bool)>,
    pub pasos: u32,
    /// fuerza por paso (0 = nada) de bombo, caja y hi-hat
    pub bombo: Vec<f32>,
    pub caja: Vec<f32>,
    pub hihat: Vec<f32>,
    /// bajo, armonía y melodía
    pub partes: Vec<Parte>,
    pub muestras: Muestras,
    /// nombres de los acordes en orden (para mostrar)
    pub nombres_acordes: Vec<String>,
}

const HOP: usize = 256;

/// Golpes de un audio: cuánto sube la energía en cada tramo de 256 muestras (en escala logarítmica).
fn golpes(x: &[f32]) -> Vec<f32> {
    let mut env = Vec::with_capacity(x.len() / HOP + 1);
    let mut prev = 0f32;
    for c in x.chunks(HOP) {
        let e = (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt();
        let l = (1.0 + 1000.0 * e).ln();
        env.push((l - prev).max(0.0));
        prev = l;
    }
    env
}

/// Filtra (dos biquads seguidos, más pendiente).
fn filtrar(x: &[f32], t: FType, f: f32, q: f32, sr: f32) -> Vec<f32> {
    let mut a = Biquad::new(t, f, q, 0.0, sr);
    let mut b = Biquad::new(t, f, q, 0.0, sr);
    x.iter().map(|v| b.run(a.run(*v))).collect()
}

fn valor(env: &[f32], f: f32) -> f32 {
    let i = f.round();
    if i < 0.0 {
        return 0.0;
    }
    env.get(i as usize).copied().unwrap_or(0.0)
}

/// Pulso de la canción: tempo fino y primer tiempo de compás. `graves` (la batería o la canción
/// filtrada) sirve para encontrar el bombo, que suele marcar el primer tiempo.
pub fn pulso(mezcla: &Buf, bateria: Option<&Buf>) -> Option<Pulso> {
    let fuente = bateria.unwrap_or(mezcla);
    let x = fuente.mono();
    let sr = fuente.sr;
    let fps = sr / HOP as f32;
    let env = golpes(&x);
    if env.len() < 200 {
        return None;
    }
    // la batería separada (limpia con IA) da el tempo más seguro; si no hay, la canción entera
    let bpm0 = analisis::detectar_tempo(fuente).or_else(|| analisis::detectar_tempo(mezcla))?;
    // búsqueda fina: tempo ±2,5 bpm (de a 0,02) y fase dentro de un tiempo
    let mut mejor = (f32::MIN, bpm0, 0.0f32);
    let mut bpm = bpm0 - 2.5;
    while bpm <= bpm0 + 2.5 {
        let tiempo = 60.0 / bpm * fps;
        let n = (env.len() as f32 / tiempo) as usize;
        let pasos_fase = tiempo.ceil() as usize;
        for f in 0..pasos_fase {
            let fase = f as f32;
            let mut s = 0.0;
            for k in 0..n {
                s += valor(&env, fase + k as f32 * tiempo);
            }
            if s > mejor.0 {
                mejor = (s, bpm, fase);
            }
        }
        bpm += 0.02;
    }
    let (_, bpm, fase) = mejor;
    let tiempo = 60.0 / bpm * fps;
    // primer tiempo del compás: el tiempo (de los 4) donde más pega el bombo
    let graves = filtrar(&x, FType::Low, 120.0, 0.707, sr);
    let env_g = golpes(&graves);
    let n = (env_g.len() as f32 / tiempo) as usize;
    let mut fuerza = [0f32; 4];
    for k in 0..n {
        fuerza[k % 4] += valor(&env_g, fase + k as f32 * tiempo);
    }
    let j = (0..4).max_by(|a, b| fuerza[*a].total_cmp(&fuerza[*b])).unwrap_or(0);
    let compas_s = 4.0 * 60.0 / bpm;
    let inicio = ((fase + j as f32 * tiempo) / fps).rem_euclid(compas_s);
    Some(Pulso { bpm: (bpm * 100.0).round() / 100.0, inicio })
}

/// Fuerza de los golpes de una banda en cada paso, normalizada (1 = un golpe fuerte de esa banda).
fn banda_en_pasos(x: &[f32], sr: f32, p: &Pulso, pasos: u32) -> Vec<f32> {
    let fps = sr / HOP as f32;
    let env = golpes(x);
    let ss = p.paso_s();
    let mut v = vec![0f32; pasos as usize];
    for (s, out) in v.iter_mut().enumerate() {
        let t = p.inicio + s as f32 * ss;
        let a = ((t - ss * 0.4) * fps).max(0.0) as usize;
        let b = (((t + ss * 0.4) * fps) as usize).min(env.len());
        *out = env.get(a..b).map(|w| w.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0);
    }
    let mut orden: Vec<f32> = v.iter().cloned().filter(|x| *x > 0.0).collect();
    if orden.len() < 4 {
        return vec![0.0; pasos as usize];
    }
    orden.sort_by(|a, b| a.total_cmp(b));
    let p95 = orden[(orden.len() as f32 * 0.95) as usize].max(1e-6);
    v.iter().map(|x| x / p95).collect()
}

/// Nivel (pico) de una señal en cada paso, normalizado con los más fuertes (1 = como los golpes fuertes).
fn nivel_en_pasos(x: &[f32], sr: f32, p: &Pulso, pasos: u32) -> Vec<f32> {
    let ss = p.paso_s();
    let mut v = vec![0f32; pasos as usize];
    for (s, out) in v.iter_mut().enumerate() {
        let t = p.inicio + s as f32 * ss;
        let a = (((t - ss * 0.3) * sr).max(0.0) as usize).min(x.len());
        let b = (((t + ss * 0.6) * sr) as usize).min(x.len());
        *out = x[a..b].iter().fold(0f32, |m, y| m.max(y.abs()));
    }
    let mut orden: Vec<f32> = v.iter().cloned().filter(|x| *x > 0.0).collect();
    if orden.is_empty() {
        return v;
    }
    orden.sort_by(|a, b| a.total_cmp(b));
    let alto = orden[((orden.len() as f32 * 0.98) as usize).min(orden.len() - 1)].max(1e-6);
    v.iter().map(|x| x / alto).collect()
}

/// Bombo, caja y hi-hat de la pista de batería. Cada banda se mide sola y después se decide qué
/// fue cada golpe comparándolas: la caja tiene cuerpo (180–350 Hz) y chasquido (1–4 kHz); el
/// hi-hat, casi solo agudos (más de 7 kHz).
fn bateria_en_pasos(b: &Buf, p: &Pulso, pasos: u32) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let x = b.mono();
    let sr = b.sr;
    let graves = filtrar(&x, FType::Low, 100.0, 0.707, sr);
    let k = banda_en_pasos(&graves, sr, p, pasos);
    // el 808 se cuela en la batería separada: un bombo de verdad pega fuerte en los graves y además
    // tiene chasquido (más de 1 kHz) en el mismo momento
    let nivel_k = nivel_en_pasos(&graves, sr, p, pasos);
    let click = banda_en_pasos(&filtrar(&x, FType::High, 1000.0, 0.707, sr), sr, p, pasos);
    let cuerpo = banda_en_pasos(&filtrar(&x, FType::Band, 250.0, 1.2, sr), sr, p, pasos);
    let chas = banda_en_pasos(&filtrar(&x, FType::Band, 2200.0, 0.8, sr), sr, p, pasos);
    let h = banda_en_pasos(&filtrar(&x, FType::High, 7500.0, 0.707, sr), sr, p, pasos);
    let n = pasos as usize;
    let (mut kick, mut caja, mut hat) = (vec![0f32; n], vec![0f32; n], vec![0f32; n]);
    let fuerza = |v: f32| (0.55 + 0.45 * v.min(1.5) / 1.5).clamp(0.45, 1.0);
    for i in 0..n {
        if k[i] > 0.45 && nivel_k[i] > 0.35 && (click[i] > 0.25 || nivel_k[i] > 0.7) {
            kick[i] = fuerza(k[i].max(nivel_k[i]));
        }
        let sn = (cuerpo[i] * 0.4 + chas[i] * 0.6).min(chas[i] * 1.5);
        if sn > 0.5 && chas[i] > h[i] * 0.8 && cuerpo[i] > 0.3 && (kick[i] == 0.0 || chas[i] > 0.7) {
            caja[i] = fuerza(sn);
        } else if h[i] > 0.35 && h[i] > chas[i] * 0.9 {
            hat[i] = fuerza(h[i]) * 0.85;
        }
    }
    (kick, caja, hat)
}

/// Frecuencia fundamental con YIN entre `fmin` y `fmax` (None si no hay una nota clara).
fn yin_rango(x: &[f32], sr: f32, fmin: f32, fmax: f32) -> Option<f32> {
    let w = x.len() / 2;
    let tmin = (sr / fmax) as usize;
    let tmax = ((sr / fmin) as usize).min(w - 1);
    if tmin < 2 || tmax <= tmin {
        return None;
    }
    let mut d = vec![0f32; tmax + 2];
    for (tau, dv) in d.iter_mut().enumerate().take(tmax + 1).skip(1) {
        let mut s = 0.0;
        for i in 0..w {
            let v = x[i] - x[i + tau];
            s += v * v;
        }
        *dv = s;
    }
    let mut acum = 0.0;
    let mut dn = vec![1f32; tmax + 2];
    for tau in 1..=tmax {
        acum += d[tau];
        dn[tau] = d[tau] * tau as f32 / acum.max(1e-12);
    }
    let mut tau = tmin;
    while tau < tmax {
        if dn[tau] < 0.2 {
            while tau + 1 < tmax && dn[tau + 1] < dn[tau] {
                tau += 1;
            }
            let (a, b, c) = (dn[tau - 1], dn[tau], dn[tau + 1]);
            let den = a - 2.0 * b + c;
            let fino = if den.abs() > 1e-9 { tau as f32 + 0.5 * (a - c) / den } else { tau as f32 };
            return Some(sr / fino);
        }
        tau += 1;
    }
    None
}

/// Notas del bajo (también un 808 de 30 Hz): se baja la frecuencia de muestreo, se sigue la nota
/// con YIN y cada golpe nuevo (aunque sea la misma nota) empieza otra nota.
fn bajo_en_pasos(b: &Buf, p: &Pulso, pasos: u32) -> Vec<NotaPaso> {
    let x = filtrar(&b.mono(), FType::Low, 300.0, 0.707, b.sr);
    let dec = 4usize;
    let y: Vec<f32> = x.iter().step_by(dec).cloned().collect();
    let sr = b.sr / dec as f32;
    let (n, hop) = (1024usize, 128usize);
    let fps = sr / hop as f32;
    let mut cuadros: Vec<(Option<u8>, f32)> = vec![];
    let mut i = 0;
    while i + n <= y.len() {
        let w = &y[i..i + n];
        let rms = (w.iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt();
        let m = if rms > 1e-3 { yin_rango(w, sr, 28.0, 250.0).map(|f| (69.0 + 12.0 * (f / 440.0).log2()).round().clamp(20.0, 70.0) as u8) } else { None };
        cuadros.push((m, rms));
        i += hop;
    }
    let maxr = cuadros.iter().map(|c| c.1).fold(0.0, f32::max).max(1e-6);
    let mut out: Vec<NotaPaso> = vec![];
    let mut k = 0;
    while k < cuadros.len() {
        let (Some(m), r) = cuadros[k] else {
            k += 1;
            continue;
        };
        if r < maxr * 0.08 {
            k += 1;
            continue;
        }
        let ini = k;
        let mut pico = r;
        let mut alturas = vec![m];
        let mut cambio = 0;
        k += 1;
        while k < cuadros.len() {
            let (mm, rr) = cuadros[k];
            // termina si se apaga, hay un golpe nuevo (la energía salta) o la nota cambia de verdad
            // (dos cuadros seguidos a 2 semitonos o más, sin contar octavas: es un deslizamiento)
            let golpe = rr > cuadros[k - 1].1 * 1.6 && rr > maxr * 0.2;
            if rr < maxr * 0.05 || golpe {
                break;
            }
            if let Some(x) = mm {
                let mut orden = alturas.clone();
                orden.sort();
                let ref_m = orden[orden.len() / 2] as i32;
                let d = (x as i32 - ref_m).rem_euclid(12);
                if d.min(12 - d) >= 2 {
                    cambio += 1;
                    if cambio >= 2 {
                        k -= 1;
                        break;
                    }
                } else {
                    cambio = 0;
                    alturas.push(x);
                }
            }
            pico = pico.max(rr);
            k += 1;
        }
        // la nota: la más repetida (la mediana deja afuera la bajada del ataque y los saltos de octava)
        alturas.sort();
        let m = alturas[alturas.len() / 2];
        let centro = n as f32 / 2.0 / sr;
        let (t0, t1) = (ini as f32 / fps + centro, k as f32 / fps + centro);
        if t1 - t0 < 0.05 {
            continue;
        }
        let s0 = p.paso(t0);
        if s0 < 0 || s0 as u32 >= pasos {
            continue;
        }
        let s = s0 as u32;
        let l = ((p.paso(t1) - s0).max(1) as u32).min(pasos - s);
        if let Some(u) = out.last_mut() {
            if u.s == s {
                continue;
            }
            if u.s + u.l > s {
                u.l = s - u.s;
            }
        }
        out.push(NotaPaso { s, l, m: m.max(24), v: (0.5 + 0.5 * pico / maxr).min(1.0) });
    }
    out
}

/// Notas de un audio de una nota a la vez, en pasos.
fn notas_en_pasos(b: &Buf, p: &Pulso, pasos: u32, rango: (u8, u8)) -> Vec<NotaPaso> {
    let mut out: Vec<NotaPaso> = vec![];
    for n in analisis::audio_a_midi(b) {
        let s0 = p.paso(n.t0);
        let s1 = p.paso(n.t1).max(s0 + 1);
        if s0 < 0 || s0 as u32 >= pasos {
            continue;
        }
        let mut m = n.midi;
        while m < rango.0 {
            m += 12;
        }
        while m > rango.1 {
            m -= 12;
        }
        let s = s0 as u32;
        let l = ((s1 - s0) as u32).min(pasos - s).max(1);
        // si la anterior se pisa con esta, se recorta
        if let Some(u) = out.last_mut() {
            if u.s + u.l > s {
                u.l = s.saturating_sub(u.s).max(1);
                if u.s == s {
                    out.pop();
                }
            }
        }
        out.push(NotaPaso { s, l, m, v: n.vel.clamp(0.4, 1.0) });
    }
    out
}

/// Croma (energía de cada una de las 12 notas) de un tramo de audio.
fn croma(x: &[f32], sr: f32) -> ([f32; 12], f32) {
    let n = 8192usize;
    let hop = 4096usize;
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let mut entrada = fft.make_input_vec();
    let mut salida = fft.make_output_vec();
    let mut c = [0f32; 12];
    let mut energia = 0f32;
    let mut i = 0;
    while i + n <= x.len().max(n) {
        for (k, e) in entrada.iter_mut().enumerate() {
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / n as f32).cos();
            *e = x.get(i + k).copied().unwrap_or(0.0) * w;
        }
        if fft.process(&mut entrada, &mut salida).is_ok() {
            for (k, z) in salida.iter().enumerate() {
                let f = k as f32 * sr / n as f32;
                if !(65.0..=2000.0).contains(&f) {
                    continue;
                }
                let m = 69.0 + 12.0 * (f / 440.0).log2();
                let r = m.round();
                if (m - r).abs() < 0.3 {
                    let a = z.norm();
                    c[(r as i32).rem_euclid(12) as usize] += a;
                    energia += a;
                }
            }
        }
        i += hop;
        if x.len() < n {
            break;
        }
    }
    (c, energia)
}

const NOMBRES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

/// Acordes de la armonía, uno por medio compás (se juntan los iguales seguidos).
fn acordes(b: &Buf, p: &Pulso, pasos: u32, tono: Option<(u8, bool)>) -> (Vec<NotaPaso>, Vec<String>) {
    let x = b.mono();
    let sr = b.sr;
    let ss = p.paso_s();
    let tramo = 8u32;
    // notas de la escala (para preferir acordes de la tonalidad)
    let escala: Vec<i32> = match tono {
        Some((k, menor)) => {
            let e: [i32; 7] = if menor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
            e.iter().map(|i| (i + k as i32) % 12).collect()
        }
        None => vec![],
    };
    let mut elegidos: Vec<(u32, Option<(i32, bool)>)> = vec![];
    let mut energias = vec![];
    let mut s = 0u32;
    while s < pasos {
        let t0 = p.inicio + s as f32 * ss;
        let a = (t0 * sr) as usize;
        let b2 = ((t0 + tramo as f32 * ss) * sr) as usize;
        let (c, e) = if a < x.len() { croma(&x[a..b2.min(x.len())], sr) } else { ([0f32; 12], 0.0) };
        energias.push(e);
        let total: f32 = c.iter().sum::<f32>().max(1e-9);
        let mut mejor = (f32::MIN, None);
        for raiz in 0..12i32 {
            for menor in [false, true] {
                let tercera = (raiz + if menor { 3 } else { 4 }) % 12;
                let quinta = (raiz + 7) % 12;
                let dentro = c[raiz as usize] * 1.2 + c[tercera as usize] + c[quinta as usize] * 0.9;
                let mut v = dentro / total - 0.25 * (1.0 - (c[raiz as usize] + c[tercera as usize] + c[quinta as usize]) / total);
                if !escala.is_empty() && [raiz, tercera, quinta].iter().all(|n| escala.contains(n)) {
                    v += 0.06;
                }
                if v > mejor.0 {
                    mejor = (v, Some((raiz, menor)));
                }
            }
        }
        elegidos.push((s, mejor.1));
        s += tramo;
    }
    // tramos casi en silencio: sin acorde
    let mut orden = energias.clone();
    orden.sort_by(|a, b| a.total_cmp(b));
    let alto = orden.get((orden.len() as f32 * 0.9) as usize).copied().unwrap_or(0.0);
    let mut notas = vec![];
    let mut nombres = vec![];
    let mut i = 0;
    while i < elegidos.len() {
        let (s, ac) = elegidos[i];
        let mut j = i + 1;
        while j < elegidos.len() && elegidos[j].1 == ac && energias[j] > alto * 0.08 {
            j += 1;
        }
        if let Some((raiz, menor)) = ac.filter(|_| energias[i] > alto * 0.08) {
            let fin = elegidos.get(j).map(|e| e.0).unwrap_or(pasos);
            let base = 48 + raiz; // entre Do3 y Si3
            for iv in [0, if menor { 3 } else { 4 }, 7] {
                notas.push(NotaPaso { s, l: (fin - s).max(1), m: (base + iv) as u8, v: 0.7 });
            }
            nombres.push(format!("{}{}", NOMBRES[raiz as usize], if menor { "m" } else { "" }));
        }
        i = j;
    }
    (notas, nombres)
}


// ---------------------------------------------------------------------------------------------
// Sonidos sacados de la canción

/// Muestra exacta donde empieza un golpe cerca de `t` (±35 ms): donde más sube la envolvente.
fn inicio_exacto(x: &[f32], sr: f32, t: f32) -> usize {
    let hop = ((sr / 1000.0) as usize).max(1);
    let a = ((t - 0.035) * sr).max(0.0) as usize;
    let b = (((t + 0.035) * sr) as usize).min(x.len());
    if b <= a + hop * 4 {
        return ((t * sr).max(0.0) as usize).min(x.len());
    }
    let env: Vec<f32> = x[a..b].chunks(hop).map(|c| c.iter().fold(0f32, |m, v| m.max(v.abs()))).collect();
    let mut mejor = (f32::MIN, 1usize);
    for i in 1..env.len() {
        let sube = (env[i] + 1e-4).ln() - (env[i - 1] + 1e-4).ln();
        let v = sube * env[i].sqrt();
        if v > mejor.0 {
            mejor = (v, i);
        }
    }
    (a + (mejor.1 - 1) * hop).min(x.len())
}

/// Desfase (en muestras, ±`max`) que mejor alinea `b` con `a` mirando el comienzo; y cuánto se parecen (-1..1).
fn alinear(a: &[f32], b: &[f32], max: usize, n: usize) -> (isize, f32) {
    let n = n.min(a.len()).min(b.len().saturating_sub(max));
    if n < 16 {
        return (0, 0.0);
    }
    let ea = a[..n].iter().map(|v| v * v).sum::<f32>().sqrt();
    let mut mejor = (0isize, f32::MIN);
    for lag in -(max as isize)..=(max as isize) {
        let mut s = 0.0;
        let mut eb = 0.0;
        for k in 0..n {
            let j = k as isize + lag;
            if j < 0 || j as usize >= b.len() {
                continue;
            }
            let v = b[j as usize];
            s += a[k] * v;
            eb += v * v;
        }
        let c = s / (ea * eb.sqrt()).max(1e-9);
        if c > mejor.1 {
            mejor = (lag, c);
        }
    }
    mejor
}

/// Apaga el final suave, quita el silencio del final y suaviza la entrada.
fn terminar(mut v: Vec<f32>, sr: f32, fundido_s: f32) -> Vec<f32> {
    let pico = v.iter().fold(0f32, |m, x| m.max(x.abs()));
    if let Some(u) = v.iter().rposition(|x| x.abs() > pico * 0.004) {
        v.truncate(u + 1);
    }
    let f = ((fundido_s * sr) as usize).min(v.len() / 2);
    let n = v.len();
    for k in 0..f {
        let g = 0.5 + 0.5 * (std::f32::consts::PI * k as f32 / f as f32).cos();
        v[n - f + k] *= g;
    }
    for (k, x) in v.iter_mut().take(16).enumerate() {
        *x *= k as f32 / 16.0;
    }
    v
}

/// Un golpe de batería sacado de la pista: se eligen los golpes más solos (sin otros sonidos
/// encima), se alinean y se promedian (lo que se repite, el golpe, queda; lo demás baja).
#[allow(clippy::too_many_arguments)]
fn sacar_golpe(x: &[f32], banda: &[f32], sr: f32, p: &Pulso, golpes: &[f32], otros: &[&[f32]], largo_s: f32, libres: usize) -> Option<Muestra> {
    let ss = p.paso_s();
    let n = golpes.len();
    let mut cand: Vec<(f32, usize)> = vec![];
    for i in 0..n {
        if golpes[i] <= 0.0 {
            continue;
        }
        let fin = (i + libres).min(n);
        let encima: f32 = otros.iter().map(|o| o.get(i..fin.min(o.len())).map(|w| w.iter().cloned().fold(0.0, f32::max)).unwrap_or(0.0)).sum();
        let mismo = golpes[i + 1..fin].iter().any(|v| *v > 0.0);
        cand.push((golpes[i] - 0.6 * encima - if mismo { 0.4 } else { 0.0 }, i));
    }
    if cand.is_empty() {
        return None;
    }
    cand.sort_by(|a, b| b.0.total_cmp(&a.0));
    let largo = ((largo_s.min(libres as f32 * ss)) * sr) as usize;
    let pre = (0.001 * sr) as usize;
    let mut tramos: Vec<&[f32]> = vec![];
    for &(_, i) in cand.iter().take(8) {
        let t = p.inicio + i as f32 * ss;
        let on = inicio_exacto(banda, sr, t).saturating_sub(pre);
        if on + largo <= x.len() {
            tramos.push(&x[on..on + largo]);
        }
    }
    let base = *tramos.first()?;
    let max = (0.003 * sr) as usize;
    let mut suma = base.to_vec();
    let mut cuantos = 1.0;
    for t in tramos.iter().skip(1) {
        let (lag, c) = alinear(base, t, max, (0.04 * sr) as usize);
        if c < 0.55 {
            continue;
        }
        for (k, s) in suma.iter_mut().enumerate() {
            let j = k as isize + lag;
            if j >= 0 && (j as usize) < t.len() {
                *s += t[j as usize];
            }
        }
        cuantos += 1.0;
    }
    let v: Vec<f32> = suma.iter().map(|s| s / cuantos).collect();
    let pico = v.iter().fold(0f32, |m, x| m.max(x.abs()));
    if pico < 1e-3 {
        return None;
    }
    Some(Muestra { audio: terminar(v, sr, 0.03), sr, raiz: 60.0 })
}

/// Nota (con fracción) de un tramo de bajo y cuánto se mueve: mediana de YIN después del ataque
/// (el 808 baja al empezar).
fn nota_del_tramo(x: &[f32], sr: f32) -> Option<(f32, f32)> {
    let dec = 4usize;
    let y: Vec<f32> = x.iter().step_by(dec).cloned().collect();
    let sr = sr / dec as f32;
    let n = 1024usize;
    let mut notas = vec![];
    let mut i = (0.06 * sr) as usize;
    let fin = ((0.7 * sr) as usize).min(y.len());
    while i + n <= fin {
        if let Some(f) = yin_rango(&y[i..i + n], sr, 28.0, 250.0) {
            notas.push(69.0 + 12.0 * (f / 440.0).log2());
        }
        i += (0.02 * sr) as usize;
    }
    if notas.len() < 3 {
        return None;
    }
    notas.sort_by(|a, b| a.total_cmp(b));
    let med = notas[notas.len() / 2];
    let mut desv: Vec<f32> = notas.iter().map(|m| (m - med).abs()).collect();
    desv.sort_by(|a, b| a.total_cmp(b));
    Some((med, desv[desv.len() / 2]))
}

/// Una nota del bajo (o del 808) sacada de la pista, para tocar todas las notas con ese sonido.
fn sacar_bajo(b: &Buf, p: &Pulso, notas: &[NotaPaso]) -> Option<Muestra> {
    let x = b.mono();
    let sr = b.sr;
    let graves = filtrar(&x, FType::Low, 300.0, 0.707, sr);
    let ss = p.paso_s();
    let mut cand: Vec<(f32, usize)> = notas.iter().enumerate().filter(|(_, n)| n.l >= 3).map(|(i, n)| (n.l.min(16) as f32 * n.v, i)).collect();
    cand.sort_by(|a, b| b.0.total_cmp(&a.0));
    let pre = (0.001 * sr) as usize;
    let mut mejor: Option<(f32, Vec<f32>, f32)> = None;
    for &(peso, i) in cand.iter().take(8) {
        let n = notas[i];
        let t = p.inicio + n.s as f32 * ss;
        let on = inicio_exacto(&graves, sr, t).saturating_sub(pre);
        let mut dur = (n.l as f32 * ss + 0.1).min(3.0);
        if let Some(sig) = notas.get(i + 1) {
            // que no entre el golpe siguiente
            let hasta = (p.inicio + sig.s as f32 * ss) * sr;
            dur = dur.min((hasta - on as f32) / sr - 0.03);
        }
        let largo = (dur * sr) as usize;
        if dur < 0.25 || on + largo > x.len() {
            continue;
        }
        let tramo = &x[on..on + largo];
        let Some((raiz, desv)) = nota_del_tramo(tramo, sr) else { continue };
        let v = peso / (1.0 + 4.0 * desv);
        if mejor.as_ref().is_none_or(|m| v > m.0) {
            mejor = Some((v, tramo.to_vec(), raiz));
        }
    }
    let (_, audio, raiz) = mejor?;
    Some(Muestra { audio: terminar(audio, sr, 0.08), sr, raiz })
}

// ---------------------------------------------------------------------------------------------
// Notas de la IA

/// Notas de la IA pasadas a pasos. `una`: una sola nota a la vez (la voz).
fn notas_ia_en_pasos(notas: &NotasIa, p: &Pulso, pasos: u32, una: bool) -> Vec<NotaPaso> {
    let ss = p.paso_s();
    let mut v: Vec<NotaPaso> = vec![];
    for &(t0, t1, m, a) in notas {
        let s0 = p.paso(t0);
        if s0 < 0 || s0 as u32 >= pasos {
            continue;
        }
        let s = s0 as u32;
        let l = (((t1 - t0) / ss).round().max(1.0) as u32).min(pasos - s);
        v.push(NotaPaso { s, l, m, v: (0.35 + a * 0.9).clamp(0.35, 1.0) });
    }
    v.sort_by_key(|n| (n.s, n.m));
    // la misma nota en el mismo paso: queda una (la más larga)
    v.dedup_by(|b, a| {
        if a.s == b.s && a.m == b.m {
            a.l = a.l.max(b.l);
            a.v = a.v.max(b.v);
            true
        } else {
            false
        }
    });
    if una {
        let mut out: Vec<NotaPaso> = vec![];
        for n in v {
            if let Some(u) = out.last_mut() {
                if u.s == n.s {
                    if n.v > u.v {
                        *u = n;
                    }
                    continue;
                }
                if u.s + u.l > n.s {
                    u.l = n.s - u.s;
                }
                // la misma nota seguida y pegada: una sola
                if u.m == n.m && u.s + u.l == n.s && n.v <= u.v {
                    u.l += n.l;
                    continue;
                }
            }
            out.push(n);
        }
        return out;
    }
    v
}

// ---------------------------------------------------------------------------------------------
// El instrumento que más se parece

const BANDAS: usize = 24;

/// Huella del sonido: color (energía por bandas entre 50 Hz y 10 kHz, sin el volumen), caída
/// después de cada nota (dB) y volumen. Solo mira los momentos en que suena alguna nota.
fn huella(x: &[f32], sr: f32, notas: &[(f32, f32, u8, f32)]) -> Option<([f32; BANDAS], f32, f32)> {
    let n = 2048usize;
    let hop = 1024usize;
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let mut entrada = fft.make_input_vec();
    let mut salida = fft.make_output_vec();
    let mut bandas = [0f32; BANDAS];
    let (mut energia, mut cuadros) = (0f32, 0usize);
    let tope = (10000.0f32 / 50.0).ln();
    let mut i = 0;
    while i + n <= x.len() {
        let t = (i + n / 2) as f32 / sr;
        if notas.iter().any(|nt| t >= nt.0 && t <= nt.1) {
            for (k, e) in entrada.iter_mut().enumerate() {
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / n as f32).cos();
                *e = x[i + k] * w;
                energia += x[i + k] * x[i + k];
            }
            if fft.process(&mut entrada, &mut salida).is_ok() {
                for (k, z) in salida.iter().enumerate() {
                    let f = k as f32 * sr / n as f32;
                    if !(50.0..10000.0).contains(&f) {
                        continue;
                    }
                    let b = ((f / 50.0).ln() / tope * BANDAS as f32) as usize;
                    bandas[b.min(BANDAS - 1)] += z.norm_sqr();
                }
            }
            cuadros += 1;
        }
        i += hop;
    }
    if cuadros < 4 {
        return None;
    }
    // en dB, con un piso de -60 dB bajo la banda más fuerte (lo que casi no suena no cuenta)
    let max = bandas.iter().cloned().fold(0f32, f32::max).max(1e-12);
    let mut log = [0f32; BANDAS];
    for (l, b) in log.iter_mut().zip(bandas) {
        *l = 10.0 * (b.max(max * 1e-6) / max).log10();
    }
    let media = log.iter().sum::<f32>() / BANDAS as f32;
    for l in log.iter_mut() {
        *l -= media;
    }
    // caída: energía de 150 a 350 ms después de cada nota contra sus primeros 40 ms
    let rms = |a: f32, b: f32| {
        let (a, b) = (((a * sr) as usize).min(x.len()), ((b * sr) as usize).min(x.len()));
        if b <= a {
            return 0.0;
        }
        (x[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32).sqrt()
    };
    let mut caidas: Vec<f32> = notas.iter().take(40).map(|nt| 20.0 * ((rms(nt.0 + 0.15, nt.0 + 0.35) + 1e-6) / (rms(nt.0, nt.0 + 0.04) + 1e-6)).log10()).collect();
    caidas.sort_by(|a, b| a.total_cmp(b));
    let caida = caidas.get(caidas.len() / 2).copied().unwrap_or(0.0);
    Some((log, caida, (energia / (cuadros * n) as f32).sqrt()))
}

/// Candidatos de NN Banco según la pista.
fn candidatos(tipo: &str) -> &'static [u16] {
    match tipo {
        "bass" => &[32, 33, 34, 35, 36, 38, 39, 87],
        "guitar" => &[24, 25, 26, 27, 28, 29, 30, 104, 105, 107, 46],
        "piano" => &[0, 1, 2, 3, 4, 5, 6, 7, 11],
        "vocals" => &[52, 53, 54, 85, 73, 71, 65, 56, 80, 81, 40, 22, 79],
        _ => &[0, 4, 5, 8, 10, 11, 12, 14, 16, 19, 24, 25, 27, 45, 46, 48, 49, 50, 52, 61, 62, 73, 80, 81, 88, 89, 90, 91, 95, 108],
    }
}

/// El instrumento de NN Banco que más se parece a la pista (tocando las mismas notas) y el volumen
/// del canal para que suene igual de fuerte. None si el banco no está o hay muy pocas notas.
pub fn elegir_instrumento(b: &Buf, notas: &[(f32, f32, u8, f32)], tipo: &str) -> Option<(u16, f32)> {
    if notas.len() < 3 {
        return None;
    }
    // hasta 20 s desde la primera nota
    let t0 = notas.iter().map(|n| n.0).fold(f32::MAX, f32::min).max(0.0);
    let t1 = (t0 + 20.0).min(b.secs());
    if t1 <= t0 + 1.0 {
        return None;
    }
    let x = b.mono();
    let tramo = &x[((t0 * b.sr) as usize).min(x.len())..((t1 * b.sr) as usize).min(x.len())];
    let rel: Vec<(f32, f32, u8, f32)> = notas.iter().filter(|n| n.0 >= t0 && n.0 < t1).map(|n| (n.0 - t0, n.1 - t0, n.2, n.3)).collect();
    let (h, caida, vol) = huella(tramo, b.sr, &rel)?;
    let sr = 22050.0;
    let mut mejor: Option<(f32, u16, f32)> = None;
    for &prog in candidatos(tipo) {
        let y = crate::banco::tocar(prog, &rel, t1 - t0 + 0.5, sr)?;
        let Some((hc, cc, vc)) = huella(&y, sr, &rel) else { continue };
        // color en dB por banda (promedio) y la caída pesa un poco menos
        let d = h.iter().zip(hc).map(|(a, b)| (a - b).abs()).sum::<f32>() / BANDAS as f32 + 0.5 * (caida - cc).abs().min(30.0);
        if std::env::var("NN_DEPURAR").is_ok() {
            eprintln!("  {tipo:8} {:28} distancia {d:.2} (color {:.2} dB, caída {cc:.1} dB contra {caida:.1})", crate::banco::nombre(prog), h.iter().zip(hc).map(|(a, b)| (a - b).abs()).sum::<f32>() / BANDAS as f32);
        }
        if mejor.is_none_or(|m| d < m.0) {
            mejor = Some((d, prog, vc));
        }
    }
    let (_, prog, vc) = mejor?;
    Some((prog, (0.75 * vol / vc.max(1e-6)).clamp(0.05, 1.2)))
}

fn a_segundos(notas: &[NotaPaso], p: &Pulso) -> Vec<(f32, f32, u8, f32)> {
    let ss = p.paso_s();
    notas.iter().map(|n| (p.inicio + n.s as f32 * ss, p.inicio + (n.s + n.l) as f32 * ss, n.m, n.v)).collect()
}

fn nombre_parte(tipo: &str) -> &'static str {
    match tipo {
        "bass" => "Bajo (recreado)",
        "vocals" => "Melodía de la voz",
        "guitar" => "Guitarra (recreada)",
        "piano" => "Piano (recreado)",
        "instrumental" => "Armonía (recreada)",
        "acordes" => "Acordes (recreados)",
        _ => "Otros (recreados)",
    }
}

/// Recrea la canción. Las pistas que no estén se saltan (por ejemplo, sin bajo no hay notas de bajo).
pub fn recrear(mezcla: &Buf, bateria: Option<&Buf>, fuentes: &[Fuente]) -> Option<Recreacion> {
    let p = pulso(mezcla, bateria)?;
    let dur = mezcla.secs();
    let pasos = (((dur - p.inicio) / p.paso_s()).ceil().max(16.0) as u32).div_ceil(16) * 16;
    let es_armonia = |t: &str| matches!(t, "guitar" | "piano" | "other" | "instrumental");
    let armonia_v: Vec<&Buf> = fuentes.iter().filter(|f| es_armonia(f.tipo)).map(|f| f.audio).collect();
    let armonia = sumar(&armonia_v);
    let tono = analisis::detectar_tono(armonia.as_ref().unwrap_or(mezcla)).or_else(|| analisis::detectar_tono(mezcla)).map(|t| (t.0, t.1));
    let mut r = Recreacion { pulso: Some(p), tono, pasos, ..Default::default() };
    if let Some(b) = bateria {
        let (k, c, h) = bateria_en_pasos(b, &p, pasos);
        let x = b.mono();
        let sr = b.sr;
        r.muestras.bombo = sacar_golpe(&x, &filtrar(&x, FType::Low, 150.0, 0.707, sr), sr, &p, &k, &[&c, &h], 0.6, 4);
        r.muestras.caja = sacar_golpe(&x, &filtrar(&x, FType::Band, 2200.0, 0.8, sr), sr, &p, &c, &[&k, &h], 0.45, 4);
        let agudos = filtrar(&x, FType::High, 3000.0, 0.707, sr);
        r.muestras.hihat = sacar_golpe(&agudos, &agudos, sr, &p, &h, &[&k, &c], 0.15, 2);
        r.bombo = k;
        r.caja = c;
        r.hihat = h;
    }
    // acordes: sus nombres siempre; tocarlos solo si la IA no leyó las notas de la armonía
    if let Some(a) = &armonia {
        let (notas, nombres) = acordes(a, &p, pasos, tono);
        r.nombres_acordes = nombres;
        if fuentes.iter().any(|f| es_armonia(f.tipo) && f.notas_ia.is_none()) && !notas.is_empty() {
            let (prog, vol) = elegir_instrumento(a, &a_segundos(&notas, &p), "acordes").unwrap_or((4, 0.6));
            r.partes.push(Parte { tipo: "acordes".into(), nombre: nombre_parte("acordes").into(), notas, prog, vol });
        }
    }
    for f in fuentes {
        let notas = match (f.tipo, f.notas_ia) {
            ("bass", _) => bajo_en_pasos(f.audio, &p, pasos),
            ("vocals", Some(n)) => notas_ia_en_pasos(n, &p, pasos, true),
            ("vocals", None) => {
                // se juntan las notas iguales seguidas y se quitan las de un paso muy suaves
                let mut m: Vec<NotaPaso> = vec![];
                for n in notas_en_pasos(f.audio, &p, pasos, (55, 84)) {
                    if let Some(u) = m.last_mut() {
                        if u.m == n.m && u.s + u.l >= n.s {
                            u.l = n.s + n.l - u.s;
                            continue;
                        }
                    }
                    if n.l == 1 && n.v < 0.55 {
                        continue;
                    }
                    m.push(n);
                }
                m
            }
            (t, Some(n)) if es_armonia(t) => notas_ia_en_pasos(n, &p, pasos, false),
            _ => continue,
        };
        if notas.is_empty() {
            continue;
        }
        if f.tipo == "bass" {
            r.muestras.bajo = sacar_bajo(f.audio, &p, &notas);
        }
        let (prog, vol) = elegir_instrumento(f.audio, &a_segundos(&notas, &p), f.tipo).unwrap_or(match f.tipo {
            "bass" => (38, 0.7),
            "vocals" => (54, 0.6),
            _ => (0, 0.6),
        });
        r.partes.push(Parte { tipo: f.tipo.to_string(), nombre: nombre_parte(f.tipo).into(), notas, prog, vol });
    }
    // si el audio no dejó clara la tonalidad, se saca de las notas leídas
    if r.tono.is_none() {
        r.tono = tono_de_notas(r.partes.iter().filter(|p| p.tipo != "vocals").flat_map(|p| p.notas.iter()));
    }
    Some(r)
}

/// Tonalidad de unas notas (perfiles de Krumhansl, cada nota pesa lo que dura).
fn tono_de_notas<'a>(notas: impl Iterator<Item = &'a NotaPaso>) -> Option<(u8, bool)> {
    let mut c = [0f32; 12];
    for n in notas {
        c[(n.m % 12) as usize] += n.l as f32 * n.v;
    }
    let total: f32 = c.iter().sum();
    if total <= 0.0 {
        return None;
    }
    const MAYOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MENOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let mut mejor = (f32::MIN, 0u8, false);
    for t in 0..12 {
        for (menor, perfil) in [(false, &MAYOR), (true, &MENOR)] {
            let mp = perfil.iter().sum::<f32>() / 12.0;
            let mc = total / 12.0;
            let (mut num, mut da, mut db) = (0f32, 0f32, 0f32);
            for k in 0..12 {
                let a = perfil[k] - mp;
                let b = c[(k + t) % 12] - mc;
                num += a * b;
                da += a * a;
                db += b * b;
            }
            let r = num / (da.sqrt() * db.sqrt()).max(1e-9);
            if r > mejor.0 {
                mejor = (r, t as u8, menor);
            }
        }
    }
    Some((mejor.1, mejor.2))
}

/// Suma varias pistas.
pub fn sumar(bufs: &[&Buf]) -> Option<Buf> {
    let primero = bufs.first()?;
    let mut data = vec![0f32; bufs.iter().map(|b| b.data.len()).max().unwrap_or(0)];
    for b in bufs {
        if b.ch != primero.ch {
            continue;
        }
        for (a, v) in data.iter_mut().zip(&b.data) {
            *a += v;
        }
    }
    Some(Buf { ch: primero.ch, sr: primero.sr, data })
}

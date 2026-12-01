//! Recrear una canción con los instrumentos del estudio a partir de sus pistas separadas:
//! - el pulso exacto (tempo con centésimas y dónde cae el primer tiempo de cada compás), para que
//!   las pistas separadas queden alineadas con la rejilla,
//! - la batería como pasos de bombo, caja y hi-hat,
//! - el bajo y la melodía de la voz como notas,
//! - los acordes (uno por medio compás) leyendo las notas que suenan en la armonía,
//! - la tonalidad.
//!
//! Todo es análisis clásico (sin inteligencia artificial) y se puede probar solo.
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
    pub bajo: Vec<NotaPaso>,
    pub acordes: Vec<NotaPaso>,
    pub melodia: Vec<NotaPaso>,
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

/// Bombo, caja y hi-hat de la pista de batería. Cada banda se mide sola y después se decide qué
/// fue cada golpe comparándolas: la caja tiene cuerpo (180–350 Hz) y chasquido (1–4 kHz); el
/// hi-hat, casi solo agudos (más de 7 kHz).
fn bateria_en_pasos(b: &Buf, p: &Pulso, pasos: u32) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let x = b.mono();
    let sr = b.sr;
    let k = banda_en_pasos(&filtrar(&x, FType::Low, 100.0, 0.707, sr), sr, p, pasos);
    let cuerpo = banda_en_pasos(&filtrar(&x, FType::Band, 250.0, 1.2, sr), sr, p, pasos);
    let chas = banda_en_pasos(&filtrar(&x, FType::Band, 2200.0, 0.8, sr), sr, p, pasos);
    let h = banda_en_pasos(&filtrar(&x, FType::High, 7500.0, 0.707, sr), sr, p, pasos);
    let n = pasos as usize;
    let (mut kick, mut caja, mut hat) = (vec![0f32; n], vec![0f32; n], vec![0f32; n]);
    let fuerza = |v: f32| (0.55 + 0.45 * v.min(1.5) / 1.5).clamp(0.45, 1.0);
    for i in 0..n {
        if k[i] > 0.45 {
            kick[i] = fuerza(k[i]);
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
        k += 1;
        while k < cuadros.len() {
            let (mm, rr) = cuadros[k];
            // termina si cambia la nota, se apaga o hay un golpe nuevo (la energía salta)
            let golpe = rr > cuadros[k - 1].1 * 1.6 && rr > maxr * 0.2;
            if mm != Some(m) || rr < maxr * 0.05 || golpe {
                break;
            }
            pico = pico.max(rr);
            k += 1;
        }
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

/// Recrea la canción. Las pistas que no estén se saltan (por ejemplo, sin bajo no hay notas de bajo).
pub fn recrear(mezcla: &Buf, voz: Option<&Buf>, bateria: Option<&Buf>, bajo: Option<&Buf>, armonia: Option<&Buf>) -> Option<Recreacion> {
    let p = pulso(mezcla, bateria)?;
    let dur = mezcla.secs();
    let pasos = (((dur - p.inicio) / p.paso_s()).ceil().max(16.0) as u32).div_ceil(16) * 16;
    let tono = analisis::detectar_tono(armonia.unwrap_or(mezcla)).or_else(|| analisis::detectar_tono(mezcla)).map(|t| (t.0, t.1));
    let mut r = Recreacion { pulso: Some(p), tono, pasos, ..Default::default() };
    if let Some(b) = bateria {
        let (k, c, h) = bateria_en_pasos(b, &p, pasos);
        r.bombo = k;
        r.caja = c;
        r.hihat = h;
    }
    if let Some(b) = bajo {
        r.bajo = bajo_en_pasos(b, &p, pasos);
    }
    if let Some(b) = voz {
        // se juntan las notas iguales seguidas y se quitan las de un paso muy suaves
        let mut m: Vec<NotaPaso> = vec![];
        for n in notas_en_pasos(b, &p, pasos, (55, 84)) {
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
        r.melodia = m;
    }
    if let Some(b) = armonia {
        let (n, nombres) = acordes(b, &p, pasos, tono);
        r.acordes = n;
        r.nombres_acordes = nombres;
    }
    Some(r)
}

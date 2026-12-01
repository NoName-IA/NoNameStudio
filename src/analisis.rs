//! Herramientas de audio sobre un clip (sin interfaz, se pueden probar solas):
//! - separar una canción en pistas (voz, batería, bajo, otros) con máscaras espectrales,
//! - detectar el tempo,
//! - pasar una melodía de audio a notas MIDI,
//! - cambiar la voz (grave, ardilla, robot, radio…),
//! - rasgos de un sonido para buscar otros parecidos.
//!
//! El separador no usa inteligencia artificial: combina tres pistas clásicas
//! (lo que suena igual en los dos canales va al centro, lo que se sostiene en el tiempo es armónico
//! y lo que es corto y ocupa muchas frecuencias es percusión). Suena bien para practicar, sacar
//! una base o un a capela aproximado; no es tan limpio como un separador con red neuronal.
use crate::media::{self, Buf};
use realfft::num_complex::Complex32;
use realfft::RealFftPlanner;

/// Formas de separar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Separar {
    /// voz e instrumental
    Dos,
    /// voz, batería, bajo y otros
    Cuatro,
    /// solo la batería: bombo, caja y golpes, platillos (de la parte percusiva)
    Bateria,
}

impl Separar {
    pub fn nombres(self) -> &'static [&'static str] {
        match self {
            Separar::Dos => &["Voz", "Instrumental"],
            Separar::Cuatro => &["Voz", "Batería", "Bajo", "Otros"],
            Separar::Bateria => &["Bombo", "Caja y golpes", "Platillos", "Resto"],
        }
    }
}

const N: usize = 2048;
const SALTO: usize = N / 4;
const BINS: usize = N / 2 + 1;
/// cuadros a cada lado para la mediana en el tiempo (armónico)
const MT: usize = 8;
/// bins a cada lado para la mediana en frecuencia (percusión)
const MF: usize = 8;

fn mediana(v: &mut [f32]) -> f32 {
    let k = v.len() / 2;
    *v.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1
}

fn suave(x: f32, a: f32, b: f32) -> f32 {
    // 0 debajo de a, 1 arriba de b, rampa suave entre medio
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Separa `b` en pistas. `avance(0..1)` informa el progreso. Devuelve un buffer por pista (mismo largo y canales).
pub fn separar(b: &Buf, modo: Separar, avance: &mut dyn FnMut(f32)) -> Vec<Buf> {
    let ch = b.ch.max(1) as usize;
    let frames = b.frames();
    let sr = b.sr as f32;
    let n_out = modo.nombres().len();
    let canal = |c: usize| -> Vec<f32> { (0..frames).map(|i| b.data[i * ch + c.min(ch - 1)]).collect() };
    let (xl, xr) = (canal(0), canal(1));
    let mut plan = RealFftPlanner::<f32>::new();
    let fwd = plan.plan_fft_forward(N);
    let inv = plan.plan_fft_inverse(N);
    let ventana: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect();
    // suma de ventanas² con 75 % de solapamiento = 1,5
    let norma = 1.0 / (1.5 * N as f32);
    let total = frames / SALTO + 4;
    let mut ent = vec![0f32; N];
    let mut esp = fwd.make_output_vec();
    let mut espectro = |x: &[f32], f: usize, ent: &mut Vec<f32>, esp: &mut Vec<Complex32>| {
        let ini = f as isize * SALTO as isize - N as isize / 2;
        for (i, v) in ent.iter_mut().enumerate() {
            let j = ini + i as isize;
            *v = if j >= 0 && (j as usize) < frames { x[j as usize] * ventana[i] } else { 0.0 };
        }
        let _ = fwd.process(ent, esp);
    };
    // 1) magnitud de la mezcla en todos los cuadros
    let mut mags = vec![0f32; total * BINS];
    let mut otro = fwd.make_output_vec();
    for f in 0..total {
        espectro(&xl, f, &mut ent, &mut esp);
        espectro(&xr, f, &mut ent, &mut otro);
        for k in 0..BINS {
            mags[f * BINS + k] = ((esp[k] + otro[k]) * 0.5).norm();
        }
        if f % 128 == 0 {
            avance(0.3 * f as f32 / total as f32);
        }
    }
    // 2) máscaras y síntesis
    let mut salida: Vec<[Vec<f32>; 2]> = (0..n_out).map(|_| [vec![0f32; frames], vec![0f32; frames]]).collect();
    let mut tmp = vec![0f32; 2 * MT + 1];
    let mut tmpf = vec![0f32; 2 * MF + 1];
    let mut sal_esp = inv.make_input_vec();
    let mut sal = vec![0f32; N];
    let mut pesos = vec![[0f32; 4]; BINS];
    let hz = |k: usize| k as f32 * sr / N as f32;
    for f in 0..total {
        espectro(&xl, f, &mut ent, &mut esp);
        espectro(&xr, f, &mut ent, &mut otro);
        let (sl, srr) = (&esp, &otro);
        for k in 0..BINS {
            // armónico: mediana en el tiempo; percusión: mediana en frecuencia
            for (t, v) in tmp.iter_mut().enumerate() {
                let ff = (f as isize + t as isize - MT as isize).clamp(0, total as isize - 1) as usize;
                *v = mags[ff * BINS + k];
            }
            let h = mediana(&mut tmp);
            for (j, v) in tmpf.iter_mut().enumerate() {
                let kk = (k as isize + j as isize - MF as isize).clamp(0, BINS as isize - 1) as usize;
                *v = mags[f * BINS + kk];
            }
            let p = mediana(&mut tmpf);
            let (h2, p2) = (h * h, p * p);
            let wh = if h2 + p2 > 1e-20 { h2 / (h2 + p2) } else { 0.5 };
            let wp = 1.0 - wh;
            // centro: los dos canales iguales en fase y nivel
            let (a, bb) = (sl[k], srr[k]);
            let den = a.norm_sqr() + bb.norm_sqr();
            let centro = if ch == 1 || den < 1e-20 { 1.0 } else { ((a * bb.conj()).re * 2.0 / den).max(0.0) };
            let fhz = hz(k);
            let w = match modo {
                Separar::Dos | Separar::Cuatro => {
                    let bajo = 1.0 - suave(fhz, 140.0, 320.0);
                    let banda = suave(fhz, 110.0, 220.0) * (1.0 - suave(fhz, 9000.0, 14000.0));
                    let cv = centro * centro * banda;
                    let voz = wh * (1.0 - bajo) * cv;
                    let bajo_w = wh * bajo;
                    let otros = wh * (1.0 - bajo) * (1.0 - cv);
                    if modo == Separar::Dos {
                        [voz, bajo_w + otros + wp, 0.0, 0.0]
                    } else {
                        [voz, wp, bajo_w, otros]
                    }
                }
                Separar::Bateria => {
                    let bombo = 1.0 - suave(fhz, 110.0, 200.0);
                    let plat = suave(fhz, 4500.0, 7500.0);
                    [wp * bombo, wp * (1.0 - bombo) * (1.0 - plat), wp * plat, wh]
                }
            };
            // máscaras más definidas (al cuadrado) y vueltas a normalizar: la suma sigue siendo el original
            let mut s2 = [0f32; 4];
            let mut suma = 0.0;
            for i in 0..n_out {
                s2[i] = w[i] * w[i];
                suma += s2[i];
            }
            for i in 0..n_out {
                pesos[k][i] = if suma > 1e-12 { s2[i] / suma } else { 1.0 / n_out as f32 };
            }
        }
        let ini = f as isize * SALTO as isize - N as isize / 2;
        for o in 0..n_out {
            for (lado, espec) in [sl, srr].into_iter().enumerate() {
                if lado == 1 && ch == 1 {
                    continue;
                }
                for k in 0..BINS {
                    sal_esp[k] = espec[k] * pesos[k][o];
                }
                sal_esp[0].im = 0.0;
                sal_esp[BINS - 1].im = 0.0;
                let _ = inv.process(&mut sal_esp, &mut sal);
                let buf = &mut salida[o][lado];
                for i in 0..N {
                    let j = ini + i as isize;
                    if j >= 0 && (j as usize) < frames {
                        buf[j as usize] += sal[i] * ventana[i] * norma;
                    }
                }
            }
        }
        if f % 64 == 0 {
            avance(0.3 + 0.7 * f as f32 / total as f32);
        }
    }
    salida
        .into_iter()
        .map(|[l, r]| {
            let mut data = Vec::with_capacity(frames * ch);
            for i in 0..frames {
                data.push(l[i]);
                if ch > 1 {
                    data.push(r[i]);
                }
            }
            Buf { ch, sr: b.sr, data }
        })
        .collect()
}

/// Tempo de un audio (BPM entre 70 y 180) por autocorrelación de los golpes. None si no hay ritmo claro.
pub fn detectar_tempo(b: &Buf) -> Option<f32> {
    let x = b.mono();
    let sr = b.sr as f32;
    let hop = 256usize;
    // energía por tramo y su aumento (los golpes)
    let mut env = vec![];
    let mut prev = 0f32;
    for c in x.chunks(hop) {
        let e = (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt();
        let d = (e - prev).max(0.0);
        prev = e;
        env.push(d);
    }
    if env.len() < 64 {
        return None;
    }
    let media = env.iter().sum::<f32>() / env.len() as f32;
    for v in env.iter_mut() {
        *v -= media;
    }
    let fps = sr / hop as f32;
    let lag = |bpm: f32| 60.0 * fps / bpm;
    let (lmin, lmax) = (lag(200.0) as usize, lag(60.0) as usize + 1);
    let mut mejor = (0.0f32, 0usize);
    let mut ac = vec![0f32; lmax + 2];
    for l in lmin..=lmax.min(env.len() - 1) {
        let s: f32 = env[l..].iter().zip(&env).map(|(a, c)| a * c).sum::<f32>() / (env.len() - l) as f32;
        ac[l] = s;
    }
    for l in lmin..=lmax.min(env.len() - 1) {
        // se refuerza con el doble del tramo (un compás tiene varios tiempos)
        let l2 = (l * 2).min(ac.len() - 1);
        let v = ac[l] + 0.5 * if l * 2 <= lmax { ac[l2] } else { 0.0 };
        if v > mejor.0 {
            mejor = (v, l);
        }
    }
    if mejor.0 <= 0.0 {
        return None;
    }
    // afinar con interpolación parabólica
    let l = mejor.1;
    let (a, c, d) = (ac[l.saturating_sub(1)], ac[l], ac[(l + 1).min(ac.len() - 1)]);
    let den = a - 2.0 * c + d;
    let fino = if den.abs() > 1e-12 { l as f32 + 0.5 * (a - d) / den } else { l as f32 };
    let mut bpm = 60.0 * fps / fino;
    while bpm < 70.0 {
        bpm *= 2.0;
    }
    while bpm > 180.0 {
        bpm /= 2.0;
    }
    Some((bpm * 10.0).round() / 10.0)
}

/// Una nota sacada del audio: inicio y fin en segundos, nota MIDI y fuerza (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotaAudio {
    pub t0: f32,
    pub t1: f32,
    pub midi: u8,
    pub vel: f32,
}

/// Pasa una melodía (una nota a la vez: voz, silbido, bajo, guitarra punteada) a notas MIDI.
pub fn audio_a_midi(b: &Buf) -> Vec<NotaAudio> {
    let x = b.mono();
    let sr = b.sr as f32;
    let cont = crate::fx::contorno(&x, sr);
    let notas = crate::fx::notas_de(&cont);
    let hop = crate::fx::RT_HOP as f32 / sr;
    let off = crate::fx::RT_CENTRO as f32 / sr;
    let mut out = vec![];
    for n in notas {
        let t0 = n.a as f32 * hop + off * 0.5;
        let t1 = n.b as f32 * hop + off * 0.5;
        if t1 - t0 < 0.05 {
            continue;
        }
        // fuerza: nivel del tramo
        let (i0, i1) = ((t0 * sr) as usize, ((t1 * sr) as usize).min(x.len()));
        let rms = if i1 > i0 { (x[i0..i1].iter().map(|v| v * v).sum::<f32>() / (i1 - i0) as f32).sqrt() } else { 0.0 };
        let vel = (0.35 + (20.0 * rms.max(1e-6).log10() + 40.0) / 40.0 * 0.6).clamp(0.2, 1.0);
        out.push(NotaAudio { t0, t1, midi: n.centro.round().clamp(0.0, 127.0) as u8, vel });
    }
    out
}

/// Voces del cambiador de voz.
pub const VOCES: [(&str, &str); 8] = [
    ("Grave", "Más grave, como otra persona"),
    ("Monstruo", "Muy grave y áspera"),
    ("Aguda", "Más aguda"),
    ("Ardilla", "Muy aguda y rápida, como dibujo animado"),
    ("Robot", "Voz de robot, en una sola nota"),
    ("Radio", "Como por una radio vieja o un teléfono"),
    ("Extraterrestre", "Aguda y metálica"),
    ("Gigante", "Grave, lenta y con eco"),
];

/// Cambia la voz con uno de los estilos de `VOCES`.
pub fn cambiar_voz(b: &Buf, cual: usize) -> Buf {
    use crate::dsp::{Biquad, FType};
    let sr = b.sr as f32;
    let tono = |st: f32| media::transform(b, 1.0, st);
    let mut out = match cual {
        0 => tono(-4.0),
        1 => tono(-9.0),
        2 => tono(4.0),
        3 => tono(9.0),
        6 => tono(5.0),
        7 => tono(-6.0),
        _ => Buf { ch: b.ch, sr: b.sr, data: b.data.clone() },
    };
    let ch = out.ch.max(1) as usize;
    match cual {
        1 => {
            for v in out.data.iter_mut() {
                *v = (*v * 3.0).tanh() * 0.6;
            }
        }
        4 => {
            // robot: tono fijo con modulación en anillo y algo de metal
            let tp = crate::project::TuneP { on: true, speed: 0.0, mix: 1.0, ..Default::default() };
            let mono = b.mono();
            let fijo = crate::fx::autotune(&mono, sr, &crate::project::TuneP { mask: 1 << 9, ..tp }).out;
            let mut ph = 0f32;
            let data: Vec<f32> = fijo
                .iter()
                .map(|v| {
                    ph = (ph + 55.0 / sr).fract();
                    v * (0.6 + 0.4 * (ph * std::f32::consts::TAU).sin())
                })
                .collect();
            out = Buf { ch: 1, sr: b.sr, data };
        }
        5 => {
            let mut f = [[Biquad::new(FType::High, 450.0, 0.9, 0.0, sr), Biquad::new(FType::Low, 3200.0, 0.9, 0.0, sr), Biquad::new(FType::Peak, 1500.0, 1.0, 5.0, sr)]; 2];
            for (i, v) in out.data.iter_mut().enumerate() {
                let c = i % ch;
                let mut y = f[c][0].run(*v);
                y = f[c][1].run(y);
                y = f[c][2].run(y);
                *v = (y * 2.5).tanh() * 0.5;
            }
        }
        6 => {
            let mut ph = 0f32;
            for (i, v) in out.data.iter_mut().enumerate() {
                if i % ch == 0 {
                    ph = (ph + 230.0 / sr).fract();
                }
                *v = *v * 0.5 + *v * 0.5 * (ph * std::f32::consts::TAU).sin();
            }
        }
        7 => {
            // eco grande
            let d = (0.28 * sr) as usize * ch;
            for i in d..out.data.len() {
                out.data[i] += out.data[i - d] * 0.35;
            }
        }
        _ => {}
    }
    // que no sature
    let pico = out.data.iter().fold(0f32, |m, v| m.max(v.abs()));
    if pico > 0.98 {
        let g = 0.98 / pico;
        for v in out.data.iter_mut() {
            *v *= g;
        }
    }
    out
}

/// Rasgos de un sonido para compararlo con otros: duración (log), brillo, ruido, golpe y graves.
pub fn rasgos(b: &Buf) -> [f32; 5] {
    let x = b.mono();
    let sr = b.sr as f32;
    let n = x.len().min((sr * 4.0) as usize).max(1);
    let x = &x[..n];
    let rms = (x.iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt().max(1e-6);
    let cruces = x.windows(2).filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0)).count() as f32 / n as f32 * sr;
    // brillo: energía de la diferencia (agudos) sobre el total
    let dif = (x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / n as f32).sqrt() / rms;
    // graves: energía de un pasa-bajos a 150 Hz sobre el total
    let k = 1.0 - (-std::f32::consts::TAU * 150.0 / sr).exp();
    let mut lp = 0f32;
    let mut e_lp = 0f32;
    for v in x {
        lp += (v - lp) * k;
        e_lp += lp * lp;
    }
    let graves = (e_lp / n as f32).sqrt() / rms;
    // golpe: pico del principio contra el resto
    let ini = (sr * 0.05) as usize;
    let pico_ini = x[..ini.min(n)].iter().fold(0f32, |m, v| m.max(v.abs()));
    let golpe = (pico_ini / rms).min(20.0) / 20.0;
    [(b.secs().max(0.01)).ln() / 3.0, dif.min(2.0), (cruces / 5000.0).min(2.0), golpe, graves.min(1.5)]
}

/// Distancia entre rasgos (menor = más parecido).
pub fn distancia(a: &[f32; 5], b: &[f32; 5]) -> f32 {
    let pesos = [0.6, 1.4, 1.0, 1.0, 1.2];
    a.iter().zip(b).zip(pesos).map(|((x, y), w)| (x - y).powi(2) * w).sum::<f32>().sqrt()
}

/// Tono de un audio: (tónica 0 = Do, ¿menor?, seguridad 0..1). Suma la energía de cada nota
/// (croma) y la compara con los perfiles de Krumhansl de las 24 tonalidades. None si casi no hay
/// notas (por ejemplo, una batería sola).
pub fn detectar_tono(b: &Buf) -> Option<(u8, bool, f32)> {
    let x = b.mono();
    let sr = b.sr as f32;
    let n = 8192usize;
    let hop = 4096usize;
    let max = (sr * 30.0) as usize;
    let x = &x[..x.len().min(max)];
    if x.len() < n {
        return None;
    }
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let mut entrada = fft.make_input_vec();
    let mut salida = fft.make_output_vec();
    let ventana: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
    // a qué nota va cada bin (entre 55 Hz y 2,1 kHz)
    let nota_de: Vec<Option<usize>> = (0..n / 2 + 1)
        .map(|k| {
            let f = k as f32 * sr / n as f32;
            if !(55.0..=2100.0).contains(&f) {
                return None;
            }
            let m = 69.0 + 12.0 * (f / 440.0).log2();
            let r = m.round();
            ((m - r).abs() < 0.35).then(|| (r as i32).rem_euclid(12) as usize)
        })
        .collect();
    let mut croma = [0f32; 12];
    let mut i = 0;
    while i + n <= x.len() {
        for (k, e) in entrada.iter_mut().enumerate() {
            *e = x[i + k] * ventana[k];
        }
        if fft.process(&mut entrada, &mut salida).is_ok() {
            // por tramo, normalizado: que los tramos fuertes no tapen a los suaves
            let mut c = [0f32; 12];
            for (k, z) in salida.iter().enumerate() {
                if let Some(pc) = nota_de[k] {
                    c[pc] += z.norm().sqrt();
                }
            }
            let s: f32 = c.iter().sum();
            if s > 1e-4 {
                for (a, v) in croma.iter_mut().zip(c) {
                    *a += v / s;
                }
            }
        }
        i += hop;
    }
    let total: f32 = croma.iter().sum();
    if total < 1e-3 {
        return None;
    }
    const MAYOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MENOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let corr = |perfil: &[f32; 12], t: usize| -> f32 {
        let mp = perfil.iter().sum::<f32>() / 12.0;
        let mc = total / 12.0;
        let (mut num, mut da, mut db) = (0f32, 0f32, 0f32);
        for k in 0..12 {
            let a = perfil[k] - mp;
            let b = croma[(k + t) % 12] - mc;
            num += a * b;
            da += a * a;
            db += b * b;
        }
        num / (da.sqrt() * db.sqrt()).max(1e-9)
    };
    let mut mejor = (0u8, false, -2f32);
    let mut segunda = -2f32;
    for t in 0..12 {
        for (menor, perfil) in [(false, &MAYOR), (true, &MENOR)] {
            let c = corr(perfil, t);
            if c > mejor.2 {
                segunda = mejor.2;
                mejor = (t as u8, menor, c);
            } else if c > segunda {
                segunda = c;
            }
        }
    }
    // croma casi plano (ruido o batería): sin tono claro
    let max = croma.iter().cloned().fold(0f32, f32::max);
    if mejor.2 < 0.45 || max / (total / 12.0) < 1.35 {
        return None;
    }
    let seguridad = ((mejor.2 - 0.45) * 1.6 + (mejor.2 - segunda) * 4.0).clamp(0.0, 1.0);
    Some((mejor.0, mejor.1, seguridad))
}

/// Tono escrito en el nombre del archivo («Am», «C#m», «F# minor», «Eb maj», «_Gm_»…).
pub fn tono_del_nombre(nombre: &str) -> Option<(u8, bool)> {
    let base: Vec<char> = nombre.chars().collect();
    let letras = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];
    let pcs = [0u8, 2, 4, 5, 7, 9, 11];
    for i in 0..base.len() {
        let Some(li) = letras.iter().position(|l| *l == base[i]) else { continue };
        // tiene que empezar una palabra
        if i > 0 && base[i - 1].is_alphanumeric() {
            continue;
        }
        let mut j = i + 1;
        let mut pc = pcs[li] as i32;
        if j < base.len() && (base[j] == '#' || base[j] == '♯') {
            pc += 1;
            j += 1;
        } else if j < base.len() && (base[j] == 'b' || base[j] == '♭') && !(j + 1 < base.len() && base[j + 1].is_alphabetic() && base[j + 1] != 'm') {
            pc -= 1;
            j += 1;
        }
        let resto: String = base[j..].iter().collect::<String>().to_lowercase();
        let resto = resto.trim_start_matches([' ', '_', '-']);
        let menor = resto.starts_with("min") || (resto.starts_with('m') && !resto.chars().nth(1).is_some_and(|c| c.is_alphabetic()));
        let mayor = resto.starts_with("maj") || resto.starts_with("major");
        // la letra sola tiene que terminar la palabra («A» de «Amor» no cuenta)
        let fin_palabra = j >= base.len() || !base[j].is_alphanumeric();
        if menor || mayor || fin_palabra {
            return Some((pc.rem_euclid(12) as u8, menor));
        }
    }
    None
}

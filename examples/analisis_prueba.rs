//! Prueba de analisis.rs con una mezcla sintética.
use noname_studio::analisis::{self, Separar};
use noname_studio::media::Buf;
fn main() {
    let sr = 44100.0f32;
    let secs = 8.0;
    let n = (sr * secs) as usize;
    let bpm = 120.0;
    let tau = std::f32::consts::TAU;
    let mut partes = vec![vec![[0f32; 2]; n]; 4]; // voz, bateria, bajo, otros
    // melodía al centro: notas de 0,5 s
    let notas = [60, 62, 64, 67, 69, 67, 64, 62, 60, 64, 67, 72, 71, 69, 67, 64];
    let mut ph = 0f32;
    for i in 0..n {
        let t = i as f32 / sr;
        let k = ((t / 0.5) as usize) % notas.len();
        let f = 440.0 * 2f32.powf((notas[k] as f32 - 69.0) / 12.0) * (1.0 + 0.004 * (tau * 5.5 * t).sin());
        ph += f / sr;
        let env = ((t % 0.5) * 30.0).min(1.0) * (1.0 - ((t % 0.5) - 0.42).max(0.0) * 12.0).max(0.0);
        let v = 0.2 * env * ((tau * ph).sin() + 0.4 * (2.0 * tau * ph).sin() + 0.2 * (3.0 * tau * ph).sin());
        partes[0][i] = [v, v];
        // bombo en cada tiempo
        let tb = t % (60.0 / bpm);
        let kick = 0.6 * (-tb * 18.0).exp() * (tau * (50.0 + 80.0 * (-tb * 40.0).exp()) * tb).sin();
        // charles en contratiempo (ruido corto)
        let th = (t + 30.0 / bpm) % (60.0 / bpm);
        let r = ((i as u32).wrapping_mul(2654435761) >> 8) as f32 / 8388608.0 - 1.0;
        let hat = 0.15 * (-th * 60.0).exp() * r;
        partes[1][i] = [kick + hat, kick + hat];
        // bajo sostenido
        let b = 0.25 * (tau * 55.0 * t).sin();
        partes[2][i] = [b, b];
        // acorde a la izquierda
        let o = 0.08 * ((tau * 523.0 * t).sin() + (tau * 659.0 * t).sin());
        partes[3][i] = [o, o * 0.1];
    }
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        let (mut l, mut r) = (0.0, 0.0);
        for p in &partes {
            l += p[i][0];
            r += p[i][1];
        }
        data.push(l);
        data.push(r);
    }
    let mezcla = Buf { ch: 2, sr, data };
    let t0 = std::time::Instant::now();
    let pistas = analisis::separar(&mezcla, Separar::Cuatro, &mut |_| {});
    println!("separar 4: {:.2} s para {secs} s de audio", t0.elapsed().as_secs_f32());
    // correlación de cada pista con cada parte original
    let nombres = ["voz", "batería", "bajo", "otros"];
    for (o, p) in pistas.iter().enumerate() {
        let e: f32 = p.data.iter().map(|v| v * v).sum();
        let mut fila = String::new();
        for (j, orig) in partes.iter().enumerate() {
            let mut num = 0.0; let mut eo = 0.0;
            for i in 0..n { let a = (p.data[i*2] + p.data[i*2+1]) * 0.5; let b = (orig[i][0] + orig[i][1]) * 0.5; num += a * b; eo += b * b; }
            fila += &format!(" {}:{:5.2}", nombres[j], num / (e.sqrt() * eo.sqrt() + 1e-9) * 2f32.sqrt());
        }
        println!("pista {:<8} energía {:8.1} |{}", Separar::Cuatro.nombres()[o], e, fila);
    }
    // la suma de las pistas debe dar la mezcla
    let mut err = 0f32; let mut tot = 0f32;
    for i in 0..n*2 { let s: f32 = pistas.iter().map(|p| p.data[i]).sum(); err += (s - mezcla.data[i]).powi(2); tot += mezcla.data[i].powi(2); }
    println!("error de reconstrucción: {:.1} dB", 10.0 * (err / tot).log10());
    println!("tempo: {:?} (debería ser 120)", analisis::detectar_tempo(&mezcla));
    let voz = Buf { ch: 2, sr, data: partes[0].iter().flat_map(|v| [v[0], v[1]]).collect() };
    let ns = analisis::audio_a_midi(&voz);
    println!("audio a MIDI: {} notas: {:?}", ns.len(), ns.iter().map(|x| x.midi).collect::<Vec<_>>());
    for v in 0..analisis::VOCES.len() { let o = analisis::cambiar_voz(&voz, v); println!("voz {:<15} {} muestras, pico {:.2}", analisis::VOCES[v].0, o.data.len(), o.data.iter().fold(0f32, |m, x| m.max(x.abs()))); }
}

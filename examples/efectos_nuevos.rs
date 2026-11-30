//! Prueba de los efectos nuevos: cada uno con ruido y con un tono; muestra el nivel de salida.
use noname_studio::efectos::{Proceso, TipoEfecto};
fn main() {
    let sr = 48000.0;
    let n = 48000 * 2;
    let mut semilla = 1u32;
    let mut ruido = || { semilla = semilla.wrapping_mul(1664525).wrapping_add(1013904223); (semilla >> 8) as f32 / 8388608.0 - 1.0 };
    let tono: Vec<f32> = (0..n).map(|i| 0.3 * (i as f32 * 220.0 * std::f32::consts::TAU / sr).sin() * if (i / 12000) % 2 == 0 { 1.0 } else { 0.3 }).collect();
    let rui: Vec<f32> = (0..n).map(|_| ruido() * 0.2).collect();
    let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
    let mut mal = 0;
    for t in TipoEfecto::TODOS {
        for (nom, src) in [("tono", &tono), ("ruido", &rui)] {
            let mut pr = Proceso::new(t, sr);
            let e = t.por_defecto();
            let (mut l, mut r) = (src.clone(), src.clone());
            for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
                pr.procesar(a, b, &e, 8.0);
            }
            let fin = l.iter().chain(r.iter()).all(|x| x.is_finite());
            let pico = l.iter().chain(r.iter()).fold(0f32, |m, x| m.max(x.abs()));
            let g = 20.0 * (rms(&l) / rms(src)).log10();
            let ok = fin && pico < 4.0 && g > -30.0 && g < 15.0;
            if !ok { mal += 1; }
            println!("{:<28} {:<6} {:+6.1} dB  pico {:5.2} {}", t.nombre(), nom, g, pico, if ok { "" } else { "  <-- revisar" });
        }
    }
    println!("{} con problemas", mal);
}

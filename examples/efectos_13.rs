//! Prueba de los efectos de la 1.3: todos los patrones de los cortes, todas las salas y el costo.
use noname_studio::efectos::{poner_posicion, Proceso, TipoEfecto};
use std::time::Instant;
fn main() {
    let sr = 48000.0;
    let n = 48000 * 4;
    let tono: Vec<f32> = (0..n).map(|i| 0.3 * (i as f32 * 220.0 * std::f32::consts::TAU / sr).sin()).collect();
    let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
    let pasos_s = 120.0 / 60.0 * 4.0;
    for k in 0..10 {
        let mut e = TipoEfecto::Ritmo.por_defecto();
        e.p[0] = (k as f32 + 0.5) / 10.0;
        let mut pr = Proceso::new(TipoEfecto::Ritmo, sr);
        let (mut l, mut r) = (tono.clone(), tono.clone());
        let mut pos = 0.0f64;
        let mut salto = 0f32;
        let mut prev = 0f32;
        for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            poner_posicion(Some(pos));
            pr.procesar(a, b, &e, pasos_s);
            pos += 256.0 * pasos_s as f64 / sr as f64;
            for x in a.iter() { salto = salto.max((x - prev).abs()); prev = *x; }
        }
        println!("{:<22} {:+6.1} dB  mayor salto {:.3} {}", TipoEfecto::Ritmo.valor(0, e.p[0], 120.0), 20.0 * (rms(&l) / rms(&tono)).log10(), salto, if l.iter().all(|x| x.is_finite()) { "" } else { "NaN!" });
    }
    poner_posicion(None);
    for s in 0..6 {
        let mut e = TipoEfecto::Convolucion.por_defecto();
        e.p[0] = (s as f32 + 0.5) / 6.0;
        e.p[1] = 1.0;
        e.mezcla = 1.0;
        let mut pr = Proceso::new(TipoEfecto::Convolucion, sr);
        let mut imp = vec![0.0f32; n];
        imp[100] = 1.0;
        let mut r = imp.clone();
        let t0 = Instant::now();
        for (a, b) in imp.chunks_mut(256).zip(r.chunks_mut(256)) {
            pr.procesar(a, b, &e, pasos_s);
        }
        let dur = t0.elapsed().as_secs_f32();
        let cola = imp.iter().rposition(|x| x.abs() > 1e-4).unwrap_or(0) as f32 / sr;
        println!("{:<20} cola {:.2} s  costo {:.1} % de tiempo real", TipoEfecto::Convolucion.valor(0, e.p[0], 120.0), cola, dur / (n as f32 / sr) * 100.0);
    }
    for t in [TipoEfecto::Vocoder, TipoEfecto::Granular, TipoEfecto::Transientes] {
        let mut e = t.por_defecto();
        e.p = [1.0; 4];
        let mut pr = Proceso::new(t, sr);
        let (mut l, mut r) = (tono.clone(), tono.clone());
        let t0 = Instant::now();
        for (a, b) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            pr.procesar(a, b, &e, pasos_s);
        }
        println!("{:<26} al máximo: {:+6.1} dB  costo {:.1} %", t.nombre(), 20.0 * (rms(&l) / rms(&tono)).log10(), t0.elapsed().as_secs_f32() / 4.0 * 100.0);
    }
}

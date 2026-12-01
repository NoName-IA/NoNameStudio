//! Prueba de NN Banco: cuánto tarda en leerse y qué nivel tiene cada familia.
use noname_studio::banco;
use noname_studio::engine::{render_song, Bank};
use noname_studio::project::*;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::time::Instant;

fn main() {
    let t = Instant::now();
    let f = banco::fuente().expect("banco");
    println!("banco leído en {:.2} s · {} instrumentos", t.elapsed().as_secs_f32(), f.get_presets().len());
    let notas: Vec<(f32, f32, u8, f32)> = vec![(0.0, 0.8, 60, 0.8), (0.0, 0.8, 64, 0.8), (0.0, 0.8, 67, 0.8), (1.0, 1.8, 48, 0.8)];
    for p in [0u16, 4, 24, 27, 33, 38, 48, 52, 56, 73, 80, 81, 88, 89, 128] {
        let t = Instant::now();
        let x = banco::tocar(p, &notas, 2.5, 44100.0).unwrap();
        let pico = x.iter().fold(0f32, |a, v| a.max(v.abs()));
        let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        println!("{:3} {:28} pico {:.3} rms {:.4} · {:.0} ms", p, banco::nombre(p), pico, rms, t.elapsed().as_secs_f32() * 1000.0);
    }
    // en el motor: el demo con todo en silencio menos un canal de NN Banco (y después un Rhodes para comparar)
    for (inst, gm) in [(Inst::Banco, 0u16), (Inst::Banco, 27), (Inst::Rhodes, 0)] {
        let mut p = Project::demo();
        for c in p.channels.iter_mut() {
            c.mute = true;
        }
        let id = p.new_id();
        let mut c = Channel::new(id, inst);
        c.gm = gm;
        p.channels.push(c);
        let pat = p.playlist[0].pat;
        let notas = vec![Note { s: 0, l: 8, m: 60, v: 0.8, o: 0.0 }, Note { s: 0, l: 8, m: 64, v: 0.8, o: 0.0 }, Note { s: 8, l: 8, m: 67, v: 0.8, o: 0.0 }];
        if let Some(pt) = p.pattern_mut(pat) {
            pt.notes.insert(id, notas);
        }
        let (pr, ca) = (AtomicU32::new(0), AtomicBool::new(false));
        let a = render_song(&p, &Bank::default(), 44100.0, &pr, &ca);
        let n = (44100.0 * 2.0 * 1.5) as usize;
        let tramo = &a[..n.min(a.len())];
        let rms = (tramo.iter().map(|x| x * x).sum::<f32>() / tramo.len() as f32).sqrt();
        let nombre = if inst == Inst::Banco { banco::nombre(gm) } else { "Rhodes del estudio" };
        println!("motor: {:28} rms {:.4} ({:.1} dB) {}", nombre, rms, 20.0 * rms.max(1e-9).log10(), if rms > 0.005 { "SUENA" } else { "NO SUENA" });
    }
}


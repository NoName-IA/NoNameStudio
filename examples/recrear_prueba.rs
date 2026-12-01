//! Prueba de la recreación:
//! `cargo run --example recrear_prueba -- mezcla.wav voz.wav bateria.wav bajo.wav otros.wav [notas.txt]`
//!
//! `notas.txt` (opcional): notas leídas por Basic Pitch, una por línea: «tipo inicio fin nota fuerza».
//! Guarda los sonidos sacados de la canción en la carpeta de la mezcla (prueba_*.wav).
use noname_studio::media::{self, Buf};
use noname_studio::{banco, recrear};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let leer = |i: usize| a.get(i).filter(|p| !p.is_empty() && *p != "-").and_then(|p| media::decode(std::path::Path::new(p)).ok());
    let mezcla = leer(0).expect("falta la mezcla");
    let (voz, bat, bajo, otros) = (leer(1), leer(2), leer(3), leer(4));
    // notas de la IA
    let mut ia: Vec<(String, recrear::NotasIa)> = vec![];
    if let Some(txt) = a.get(5).and_then(|p| std::fs::read_to_string(p).ok()) {
        for l in txt.lines() {
            let v: Vec<&str> = l.split_whitespace().collect();
            if v.len() != 5 {
                continue;
            }
            let n = (v[1].parse().unwrap_or(0.0), v[2].parse().unwrap_or(0.0), v[3].parse().unwrap_or(60), v[4].parse().unwrap_or(0.5));
            match ia.iter_mut().find(|x| x.0 == v[0]) {
                Some(x) => x.1.push(n),
                None => ia.push((v[0].to_string(), vec![n])),
            }
        }
    }
    let notas = |t: &str| ia.iter().find(|x| x.0 == t).map(|x| &x.1);
    let mut fuentes = vec![];
    if let Some(b) = &voz {
        fuentes.push(recrear::Fuente { tipo: "vocals", audio: b, notas_ia: notas("vocals") });
    }
    if let Some(b) = &bajo {
        fuentes.push(recrear::Fuente { tipo: "bass", audio: b, notas_ia: None });
    }
    if let Some(b) = &otros {
        fuentes.push(recrear::Fuente { tipo: "other", audio: b, notas_ia: notas("other") });
    }
    banco::fuente();
    let t = Instant::now();
    let r = recrear::recrear(&mezcla, bat.as_ref(), &fuentes).expect("sin pulso");
    println!("recreación en {:.1} s", t.elapsed().as_secs_f32());
    let p = r.pulso.unwrap();
    println!("tempo {:.2} bpm · primer tiempo en {:.3} s · tono {:?} · {} pasos", p.bpm, p.inicio, r.tono, r.pasos);
    let fila = |v: &[f32]| v.iter().take(32).map(|x| if *x > 0.0 { 'X' } else { '.' }).collect::<String>();
    println!("bombo  {}", fila(&r.bombo));
    println!("caja   {}", fila(&r.caja));
    println!("hi-hat {}", fila(&r.hihat));
    for parte in &r.partes {
        println!("{:22} {:4} notas · {} (vol {:.2}) · primeras {:?}", parte.nombre, parte.notas.len(), banco::nombre(parte.prog), parte.vol, parte.notas.iter().take(5).map(|n| (n.s, n.l, n.m)).collect::<Vec<_>>());
    }
    println!("acordes: {}", r.nombres_acordes.join(" "));
    let dir = std::path::Path::new(&a[0]).parent().unwrap_or(std::path::Path::new(".")).to_path_buf();
    for (nombre, m) in [("bombo", &r.muestras.bombo), ("caja", &r.muestras.caja), ("hihat", &r.muestras.hihat), ("bajo", &r.muestras.bajo)] {
        match m {
            Some(m) => {
                let pico = m.audio.iter().fold(0f32, |x, v| x.max(v.abs()));
                println!("sonido {nombre}: {:.0} ms · pico {:.2} · nota {:.2}", m.audio.len() as f32 / m.sr * 1000.0, pico, m.raiz);
                let _ = media::write_wav(&dir.join(format!("prueba_{nombre}.wav")), &Buf { ch: 1, sr: m.sr, data: m.audio.clone() });
            }
            None => println!("sonido {nombre}: no se pudo sacar"),
        }
    }
}

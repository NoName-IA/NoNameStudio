//! Prueba del Video para redes: arma un video corto de cada estilo con una canción y una portada.
//! Uso: cargo run --example video_prueba -- <canción> [portada] [carpeta de salida] [segundos]
use noname_studio::media;
use noname_studio::video::{self, escena::Ajustes};
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cancion = PathBuf::from(args.get(1).expect("falta la canción"));
    let portada = args.get(2).filter(|s| !s.is_empty() && *s != "-").map(|s| video::abrir_imagen(std::path::Path::new(s)).expect("portada"));
    let salida = PathBuf::from(args.get(3).cloned().unwrap_or_else(|| ".".into()));
    let segundos: f64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let audio = Arc::new(media::decode(&cancion).expect("no se pudo abrir la canción"));
    println!("canción: {:.1} s a {} Hz", audio.secs(), audio.sr);
    let letras = video::letras();
    let karaoke = vec![
        vec![noname_studio::project::Palabra { a: 30.5, b: 31.0, t: "Esta".into() }, noname_studio::project::Palabra { a: 31.0, b: 31.6, t: "es".into() }, noname_studio::project::Palabra { a: 31.6, b: 32.5, t: "una prueba".into() }],
        vec![noname_studio::project::Palabra { a: 33.0, b: 34.0, t: "de la letra".into() }],
    ];
    for estilo in 0..4 {
        for (fmt, (nombre, _, w, h)) in video::escena::FORMATOS.iter().enumerate() {
            if estilo > 0 && fmt != 1 {
                continue;
            }
            let aj = Ajustes { estilo, formato: fmt, titulo: "Canción de prueba con un nombre largo".into(), artista: "NoName".into(), ..Default::default() };
            let ruta = salida.join(format!("prueba_{}_{}.mp4", video::escena::ESTILOS[estilo], nombre));
            let t0 = std::time::Instant::now();
            let tr = video::armar(aj, (*w, *h), portada.clone(), letras.clone(), audio.clone(), karaoke.clone(), 30.0, 30.0 + segundos, ruta.clone());
            match tr.rx.recv().unwrap() {
                Ok(r) => println!("{} → {:.1} s ({:.1} cuadros por segundo), {} KB", r.display(), t0.elapsed().as_secs_f32(), segundos as f32 * 30.0 / t0.elapsed().as_secs_f32(), std::fs::metadata(&r).map(|m| m.len() / 1024).unwrap_or(0)),
                Err(e) => println!("ERROR {}: {e}", ruta.display()),
            }
        }
    }
}

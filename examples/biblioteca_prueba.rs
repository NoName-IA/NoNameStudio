//! Analiza en segundo plano las canciones de una carpeta (como MixEngine al abrirla), las guarda
//! en una biblioteca y comprueba que, al volver a abrirla, ya no hace falta analizarlas.
//! Uso: cargo run --example biblioteca_prueba -- <carpeta con canciones> [cuántas, 5 por defecto]

use noname_studio::biblioteca::{analizar_en_fondo, Biblioteca};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let carpeta = PathBuf::from(args.get(1).expect("falta la carpeta con canciones"));
    let cuantas: usize = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(5);
    let rutas: Vec<PathBuf> = std::fs::read_dir(&carpeta)
        .expect("no se pudo leer la carpeta")
        .flatten()
        .map(|e| e.path())
        .filter(|p| noname_studio::media::is_audio(p))
        .take(cuantas)
        .collect();
    println!("{} canciones en {}", rutas.len(), carpeta.display());
    let datos = std::env::temp_dir().join(format!("nns_biblioteca_prueba_{}", std::process::id()));
    let mut b = Biblioteca::default();
    let t = std::time::Instant::now();
    let a = analizar_en_fondo(carpeta.clone(), rutas.clone());
    for r in a.rx.iter() {
        println!("  {:>6.1} BPM  {:<20} {:>6.1} s  {}", r.bpm, r.tono, r.dur, r.ruta.file_name().unwrap().to_string_lossy());
        b.anotar(&r.ruta, r.bpm, &r.tono, r.dur);
    }
    println!("analizadas en {:.1} s", t.elapsed().as_secs_f32());
    b.guardar(&datos);
    let b2 = Biblioteca::abrir(&datos);
    let recordadas = rutas.iter().filter(|r| b2.ficha(r).is_some()).count();
    println!("al volver a abrir la biblioteca se recuerdan {recordadas} de {}", rutas.len());
    let _ = std::fs::remove_dir_all(&datos);
    assert_eq!(recordadas, b.len());
}

//! Arma un proyecto compartido con los audios dados, lo vuelve a abrir en otra carpeta y compara.
use noname_studio::compartir::*;
use std::path::PathBuf;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (salida, audios) = (PathBuf::from(&a[0]), &a[1..]);
    let r = Reunido {
        piezas: audios.iter().map(|f| Pieza { carpeta: "audio", nombre: PathBuf::from(f).file_name().unwrap().to_string_lossy().to_string(), origen: f.into() }).collect(),
        faltan: vec![],
        cambios: vec![],
    };
    let orig: u64 = audios.iter().map(|f| std::fs::metadata(f).unwrap().len()).sum();
    let t = std::time::Instant::now();
    let b = armar("{\"formato\": \"NoName Studio\"}", &r, &Default::default()).unwrap();
    println!("armado: {:.1} MB (originales {:.1} MB) en {:.1} s", b.len() as f64 / 1048576.0, orig as f64 / 1048576.0, t.elapsed().as_secs_f32());
    let t = std::time::Instant::now();
    let (texto, cola) = partes(&b);
    println!("texto: {}", String::from_utf8_lossy(texto));
    let _ = std::fs::remove_dir_all(&salida);
    let n = sacar_audios(cola.unwrap(), &salida).unwrap();
    println!("sacados {n} en {:.1} s", t.elapsed().as_secs_f32());
    for f in audios {
        let x = noname_studio::media::decode(std::path::Path::new(f)).unwrap();
        let y = noname_studio::media::decode(&salida.join("audio").join(PathBuf::from(f).file_name().unwrap())).unwrap();
        println!("{}: iguales = {}", PathBuf::from(f).file_name().unwrap().to_string_lossy(), x.data == y.data && x.sr == y.sr && x.ch == y.ch);
    }
}

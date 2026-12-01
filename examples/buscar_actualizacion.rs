//! Prueba del actualizador: busca en el repo y, con --bajar, baja el .exe junto a este ejemplo.
//! Uso: NN_VERSION_FINGIDA=1.0.0 cargo run --example buscar_actualizacion -- --bajar
fn main() {
    match noname_studio::actualizar::buscar() {
        Ok(Some(n)) => {
            println!("NUEVA {} tam={} url={}", n.version, n.tam, n.url);
            if std::env::args().any(|a| a == "--bajar") {
                #[cfg(not(target_os = "android"))]
                match noname_studio::actualizar::bajar(&n, &|_| {}) {
                    Ok(p) => {
                        println!("bajado {} ({} bytes)", p.display(), std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0));
                        let _ = std::fs::remove_file(p);
                    }
                    Err(e) => println!("error al bajar: {e}"),
                }
            }
        }
        Ok(None) => println!("al dia"),
        Err(e) => println!("error {e}"),
    }
}

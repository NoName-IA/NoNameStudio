//! Muestra la versión escrita en un .exe de NoName Studio (la que mira el actualizador).
//! Uso: cargo run --example version_exe -- <ruta.exe>
fn main() {
    for r in std::env::args().skip(1) {
        let v = std::fs::read(&r).ok().and_then(|d| noname_studio::actualizar::version_de_exe(&d));
        println!("{r}: {}", v.unwrap_or_else(|| "sin versión".into()));
    }
}

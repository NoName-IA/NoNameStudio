//! Núcleo de NoName Studio (lo que sería el «backend»): todo lo que hace sonar, guarda, analiza y
//! exporta, sin nada de interfaz. Ningún archivo de aquí usa egui: se puede probar y usar solo
//! (por ejemplo desde `examples/` o con `NoNameStudio.exe --export`).
//!
//! - `sonido`: el motor en tiempo real (salida de audio, secuenciador, síntesis, efectos, MixEngine).
//! - `proyecto`: el modelo de datos, los archivos de audio, exportar, compartir y la biblioteca de canciones.
//! - `deteccion`: tempo, tonalidad, sonoridad y recrear canciones desde sus partes.
//! - `plugins`: anfitriones de plugins CLAP y VST3 (solo Windows).
//! - `sistema`: actualizar la app y asociar los `.nns` en Windows.
//! - `video`: videos para redes (la canción con su imagen, en MP4).

pub mod deteccion;
pub mod plugins;
pub mod proyecto;
pub mod sistema;
pub mod sonido;
pub mod video;

//! Interfaz de NoName Studio (lo que sería el «frontend»), hecha con egui. Lee y cambia el
//! proyecto y le habla al núcleo (`crate::nucleo`), pero no hace sonido por su cuenta.
//!
//! Todo cuelga de `app.rs` (`StudioApp`); cada carpeta agrupa una parte de la pantalla:
//! - `estudio/`: Playlist, Channel Rack, pistas, clips, pads, grabación, instrumentos, letras.
//! - `piano_roll/`: el Piano Roll en PC y teléfono, y la partitura.
//! - `mezcla/`: Mixer, efectos, plugins, masterizado y Retune.
//! - `mixengine/`: MixEngine, el modo DJ (F5).
//! - `herramientas/`: herramientas de audio, utilidades y el separador de canciones.
//! - `ventanas/`: Acerca de, Novedades, Actualizar y la animación de carga.

pub mod app;

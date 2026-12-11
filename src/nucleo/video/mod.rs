//! Video para redes: la canción con imagen (portada, sonido dibujado, letra) en un MP4.
//!
//! - `lienzo`: pintor en memoria (formas, imágenes y texto).
//! - `escena`: cómo se ve cada cuadro según el estilo elegido.
//! - `codificar`: arma el MP4 con el codificador del sistema (Windows o Android).
pub mod codificar;
pub mod escena;
pub mod lienzo;

use crate::media::Buf;
use crate::project::Palabra;
use escena::{Ajustes, Escena};
use lienzo::{Imagen, Letra, Lienzo};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};

/// Cuadros por segundo de los videos.
pub const FPS: u32 = 30;

/// Un video armándose en segundo plano.
pub struct Trabajo {
    /// milésimas hechas (0..1000)
    pub avance: Arc<AtomicU32>,
    pub cancelar: Arc<AtomicBool>,
    pub rx: mpsc::Receiver<Result<PathBuf, String>>,
    pub inicio: std::time::Instant,
}

/// Letras para los textos del video (se cargan una vez: leer la fuente del sistema tarda un poco).
pub fn letras() -> (Arc<Letra>, Arc<Letra>) {
    (Arc::new(Letra::cargar(true)), Arc::new(Letra::cargar(false)))
}

/// Lee una imagen (PNG o JPG) para la portada, achicada si es enorme.
pub fn abrir_imagen(ruta: &std::path::Path) -> Result<Imagen, String> {
    let img = image::open(ruta).map_err(|e| format!("no se pudo abrir la imagen: {e}"))?;
    let img = if img.width().max(img.height()) > 1600 { img.resize(1600, 1600, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    Ok(Imagen { w: rgba.width() as usize, h: rgba.height() as usize, px: rgba.into_raw() })
}

/// Arma el video en un hilo aparte. `tam` = (ancho, alto) del video.
#[allow(clippy::too_many_arguments)]
pub fn armar(aj: Ajustes, tam: (usize, usize), portada: Option<Imagen>, letras: (Arc<Letra>, Arc<Letra>), audio: Arc<Buf>, karaoke: Vec<Vec<Palabra>>, desde: f64, hasta: f64, ruta: PathBuf) -> Trabajo {
    let avance = Arc::new(AtomicU32::new(0));
    let cancelar = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let (av, ca) = (avance.clone(), cancelar.clone());
    let karaoke = Arc::new(karaoke);
    std::thread::spawn(move || {
        let intentar = |w: usize, h: usize| {
            let esc = Arc::new(Escena::new(aj.clone(), w, h, portada.clone(), letras.0.clone(), letras.1.clone()));
            let ped = codificar::Pedido { ruta: ruta.clone(), w, h, fps: FPS, audio: audio.clone(), desde, hasta };
            let mut dib = Dibujantes::new(esc, audio.clone(), karaoke.clone(), desde, hasta, ped.cuadros());
            let mut cuadro = |i: usize, rgba: &mut [u8]| dib.cuadro(i, rgba);
            codificar::codificar(&ped, &mut cuadro, &av, &ca)
        };
        let (w, h) = tam;
        let mut r = intentar(w, h);
        // algunos teléfonos no codifican 1080 × 1920: se prueba en 720
        if r.as_ref().is_err_and(|e| e.contains("tamaño")) && !ca.load(Ordering::Relaxed) && w.max(h) > 1280 {
            let k = 1280.0 / w.max(h) as f32;
            let par = |x: usize| ((x as f32 * k) as usize) & !1;
            r = intentar(par(w), par(h));
        }
        let _ = tx.send(r.map(|_| ruta));
    });
    Trabajo { avance, cancelar, rx, inicio: std::time::Instant::now() }
}

/// Varios hilos dibujando cuadros por adelantado. El sonido de cada cuadro se escucha en orden (para
/// que las barras se suavicen igual que en la vista previa) y el dibujo se reparte entre los hilos.
struct Dibujantes {
    oido: escena::Oido,
    n_barras: usize,
    audio: Arc<Buf>,
    desde: f64,
    total: usize,
    /// siguiente cuadro a pedir
    pedido: usize,
    pedidos: Vec<mpsc::Sender<(usize, escena::Sonido, Vec<u8>)>>,
    listos: mpsc::Receiver<(usize, Vec<u8>)>,
    guardados: std::collections::HashMap<usize, Vec<u8>>,
    libres: Vec<Vec<u8>>,
    adelanto: usize,
}

impl Dibujantes {
    fn new(esc: Arc<Escena>, audio: Arc<Buf>, karaoke: Arc<Vec<Vec<Palabra>>>, desde: f64, hasta: f64, total: usize) -> Dibujantes {
        let hilos = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 8);
        // uno de los núcleos queda para el codificador
        let hilos = if hilos > 2 { hilos - 1 } else { hilos };
        let (tx_listo, listos) = mpsc::channel();
        let mut pedidos = vec![];
        for _ in 0..hilos {
            let (tx, rx) = mpsc::channel::<(usize, escena::Sonido, Vec<u8>)>();
            let (esc, audio, karaoke, tx_listo) = (esc.clone(), audio.clone(), karaoke.clone(), tx_listo.clone());
            std::thread::spawn(move || {
                let mut lz = Lienzo::new(esc.w, esc.h);
                while let Ok((i, son, mut buf)) = rx.recv() {
                    let t = desde + i as f64 / FPS as f64;
                    esc.cuadro(&mut lz, &audio, &son, &karaoke, t, desde, hasta);
                    buf.copy_from_slice(&lz.px);
                    if tx_listo.send((i, buf)).is_err() {
                        break;
                    }
                }
            });
            pedidos.push(tx);
        }
        let n_barras = escena::barras_de(esc.aj.estilo);
        let tam = esc.w * esc.h * 4;
        let adelanto = hilos * 2;
        Dibujantes { oido: escena::Oido::default(), n_barras, audio, desde, total, pedido: 0, pedidos, listos, guardados: Default::default(), libres: (0..adelanto + 1).map(|_| vec![0u8; tam]).collect(), adelanto }
    }

    fn cuadro(&mut self, i: usize, rgba: &mut [u8]) {
        // pedir los que siguen (siempre en orden, para escuchar en orden)
        while self.pedido < self.total && self.pedido < i + self.adelanto {
            let j = self.pedido;
            let t = self.desde + j as f64 / FPS as f64;
            let son = self.oido.oir(&self.audio, t, self.n_barras);
            let buf = self.libres.pop().unwrap_or_else(|| vec![0u8; rgba.len()]);
            let _ = self.pedidos[j % self.pedidos.len()].send((j, son, buf));
            self.pedido += 1;
        }
        loop {
            if let Some(b) = self.guardados.remove(&i) {
                rgba.copy_from_slice(&b);
                self.libres.push(b);
                return;
            }
            match self.listos.recv() {
                Ok((j, b)) => {
                    self.guardados.insert(j, b);
                }
                Err(_) => return,
            }
        }
    }
}

/// Un cuadro suelto (para la vista previa), con el sonido ya escuchado.
pub fn cuadro_suelto(esc: &Escena, lz: &mut Lienzo, audio: &Buf, son: &escena::Sonido, karaoke: &[Vec<Palabra>], t: f64, desde: f64, hasta: f64) {
    esc.cuadro(lz, audio, son, karaoke, t, desde, hasta);
}

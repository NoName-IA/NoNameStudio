//! Video para redes (F7): tu canción con imagen, lista para subir. A la izquierda la vista previa
//! (igual al video final, se mueve con la música); a la derecha, paso por paso: la canción, el
//! tramo, la portada, los textos, el estilo, los colores y el formato; abajo, «Crear video».
//! Lo que se dibuja y el MP4 los hace `crate::video` en segundo plano.
use super::*;
use crate::dj::{self, DjCmd};
use crate::media::{self, Buf};
use crate::video::escena::{self, Ajustes, Escena, Oido, ESTILOS, FORMATOS, PALETAS};
use crate::video::lienzo::{Imagen, Letra, Lienzo};
use crate::video::{self as vid, Trabajo};

/// De dónde sale el sonido del video.
#[derive(Clone, PartialEq)]
enum Fuente {
    MiCancion,
    Plato(usize),
    #[cfg_attr(target_os = "android", allow(dead_code))]
    Archivo(PathBuf),
}

type Carga = mpsc::Receiver<Result<Buf, String>>;

#[derive(Default)]
pub(super) struct VideoMod {
    pub abierto: bool,
    fuente: Option<Fuente>,
    nombre: String,
    audio: Option<Arc<Buf>>,
    cargando: Option<(Carga, Arc<AtomicU32>)>,
    karaoke: Vec<Vec<crate::project::Palabra>>,
    portada: Option<(PathBuf, Arc<Imagen>)>,
    miniatura: Option<egui::TextureHandle>,
    aj: Ajustes,
    entera: bool,
    desde: f64,
    largo: f64,
    /// forma de la canción entera (para la barra del tramo)
    picos: Vec<f32>,
    calidad_720: bool,
    // vista previa
    escena: Option<(Ajustes, (usize, usize), usize, Escena)>,
    oido: Oido,
    lienzo: Option<Lienzo>,
    textura: Option<egui::TextureHandle>,
    t_vista: f64,
    /// lo último dibujado (para no redibujar si nada cambió)
    dibujado: Option<(f64, u64)>,
    sonando: bool,
    letras: Option<(Arc<Letra>, Arc<Letra>)>,
    trabajo: Option<Trabajo>,
    listo: Option<PathBuf>,
    /// imágenes del teléfono para elegir la portada
    imagenes: Option<Vec<PathBuf>>,
    iniciado: bool,
    /// último aviso (en esta pantalla no se ve la barra de abajo)
    aviso: Option<String>,
}

/// Huella de unos ajustes (para saber si hay que volver a dibujar).
fn huella_aj(a: &Ajustes, extra: usize) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (a.estilo, a.paleta, a.formato, &a.titulo, &a.artista, a.fondo_portada, a.letra, a.marca, a.particulas, extra).hash(&mut h);
    h.finish()
}

/// Carpeta donde quedan los videos.
fn carpeta_videos(plat: &Platform) -> PathBuf {
    #[cfg(target_os = "android")]
    {
        // Android solo deja guardar videos en Películas (o DCIM) sin permisos especiales
        let pub_ = PathBuf::from("/storage/emulated/0/Movies/NoName Studio");
        if std::fs::create_dir_all(&pub_).is_ok() && std::fs::write(pub_.join("noname-prueba.mp4"), b"x").is_ok() {
            let _ = std::fs::remove_file(pub_.join("noname-prueba.mp4"));
            return pub_;
        }
    }
    plat.export_dir.clone()
}

/// Nombre de archivo sin caracteres que Windows o Android no aceptan.
fn limpio(s: &str) -> String {
    let t: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let t = t.trim().to_string();
    if t.is_empty() { "Mi canción".into() } else { t }
}

/// Tramo más corto que se puede elegir, en segundos.
const TRAMO_MIN: f64 = 3.0;

/// Forma de onda de la canción en `n` columnas (0 a 1).
fn picos_de(b: &Buf, n: usize) -> Vec<f32> {
    let fr = b.frames();
    if fr == 0 {
        return Vec::new();
    }
    let mut v: Vec<f32> = (0..n)
        .map(|k| {
            let (a, z) = (k * fr / n, ((k + 1) * fr / n).min(fr));
            let paso = ((z - a) / 64).max(1);
            (a..z).step_by(paso).map(|i| { let (l, r) = b.at(i); l.abs().max(r.abs()) }).fold(0.0, f32::max)
        })
        .collect();
    let m = v.iter().cloned().fold(0.0f32, f32::max).max(1e-4);
    v.iter_mut().for_each(|x| *x = (*x / m).sqrt());
    v
}

/// «m:ss» o «m:ss.d» a segundos.
fn leer_tiempo(t: &str) -> Option<f64> {
    let t = t.trim().replace(',', ".");
    match t.split_once(':') {
        Some((m, s)) => Some(m.trim().parse::<f64>().ok()? * 60.0 + s.trim().parse::<f64>().ok()?),
        None => t.parse().ok(),
    }
}

/// Tiempo con décimas: «1:05.3».
fn mmss_d(t: f64) -> String {
    let t = t.max(0.0);
    let m = (t / 60.0).floor();
    format!("{}:{:04.1}", m as u32, t - m * 60.0)
}

/// Qué se está arrastrando en la barra del tramo.
#[derive(Clone, Copy, PartialEq)]
enum Agarre {
    Inicio,
    Fin,
    Todo(f64),
}

/// Barra con la forma de la canción y el tramo marcado: se arrastran sus bordes, el tramo entero,
/// o se toca afuera para llevarlo ahí. Devuelve qué cambió (Inicio, Fin o Todo).
fn barra_tramo(ui: &mut Ui, picos: &[f32], dur: f64, desde: &mut f64, largo: &mut f64, cabezal: f64) -> Option<Agarre> {
    let alto = if ui.ctx().content_rect().width() < 700.0 { 64.0 } else { 54.0 };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), alto), Sense::click_and_drag());
    let pinta = ui.painter_at(r.expand(2.0));
    let x_de = |t: f64| r.left() + (t / dur.max(0.001)) as f32 * r.width();
    let t_de = |x: f32| (((x - r.left()) / r.width()) as f64 * dur).clamp(0.0, dur);
    let id = resp.id.with("agarre");
    let mut cambio = None;
    // qué se agarra al empezar a arrastrar
    if resp.drag_started() {
        if let Some(p) = resp.interact_pointer_pos() {
            let (xa, xz) = (x_de(*desde), x_de(*desde + *largo));
            let toque = if ui.ctx().content_rect().width() < 700.0 { 22.0 } else { 10.0 };
            let ag = if (p.x - xa).abs() <= toque && (p.x - xa).abs() <= (p.x - xz).abs() {
                Agarre::Inicio
            } else if (p.x - xz).abs() <= toque {
                Agarre::Fin
            } else if p.x > xa && p.x < xz {
                Agarre::Todo(t_de(p.x) - *desde)
            } else {
                // afuera: el tramo salta ahí (centrado) y se sigue arrastrando
                *desde = (t_de(p.x) - *largo / 2.0).clamp(0.0, (dur - *largo).max(0.0));
                cambio = Some(Agarre::Todo(0.0));
                Agarre::Todo(t_de(p.x) - *desde)
            };
            ui.data_mut(|d| d.insert_temp(id, ag));
        }
    }
    if resp.dragged() {
        let ag: Option<Agarre> = ui.data(|d| d.get_temp(id));
        if let (Some(ag), Some(p)) = (ag, resp.interact_pointer_pos()) {
            let t = t_de(p.x);
            let fin = *desde + *largo;
            match ag {
                Agarre::Inicio => {
                    let d = t.clamp(0.0, (fin - TRAMO_MIN).max(0.0));
                    *largo = fin - d;
                    *desde = d;
                }
                Agarre::Fin => *largo = (t.min(dur) - *desde).max(TRAMO_MIN.min(dur - *desde)),
                Agarre::Todo(off) => *desde = (t - off).clamp(0.0, (dur - *largo).max(0.0)),
            }
            cambio = Some(ag);
        }
    } else if resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let (xa, xz) = (x_de(*desde), x_de(*desde + *largo));
            if p.x < xa || p.x > xz {
                *desde = (t_de(p.x) - *largo / 2.0).clamp(0.0, (dur - *largo).max(0.0));
                cambio = Some(Agarre::Todo(0.0));
            }
        }
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.remove::<Agarre>(id));
    }
    // dibujo
    pinta.rect_filled(r, 6, PANEL2);
    let (xa, xz) = (x_de(*desde), x_de(*desde + *largo));
    let n = picos.len().max(1);
    let cw = r.width() / n as f32;
    for (k, v) in picos.iter().enumerate() {
        let x = r.left() + (k as f32 + 0.5) * cw;
        let h = (v * (r.height() * 0.42)).max(1.0);
        let dentro = x >= xa && x <= xz;
        let c = if dentro { ACCENT } else { Color32::from_gray(70) };
        pinta.line_segment([Pos2::new(x, r.center().y - h), Pos2::new(x, r.center().y + h)], Stroke::new((cw * 0.7).max(1.0), c));
    }
    let sel = Rect::from_x_y_ranges(xa..=xz, r.y_range());
    pinta.rect_filled(sel, 0, ACCENT.gamma_multiply(0.12));
    // fuera del tramo, más oscuro
    pinta.rect_filled(Rect::from_x_y_ranges(r.left()..=xa, r.y_range()), 0, Color32::from_black_alpha(90));
    pinta.rect_filled(Rect::from_x_y_ranges(xz..=r.right(), r.y_range()), 0, Color32::from_black_alpha(90));
    // agarraderas
    for x in [xa, xz] {
        pinta.line_segment([Pos2::new(x, r.top()), Pos2::new(x, r.bottom())], Stroke::new(2.0, Color32::WHITE));
        let m = Rect::from_center_size(Pos2::new(x, r.center().y), Vec2::new(8.0, 20.0));
        pinta.rect_filled(m, 3, Color32::WHITE);
        for dy in [-4.0, 0.0, 4.0] {
            pinta.line_segment([Pos2::new(m.left() + 2.0, m.center().y + dy), Pos2::new(m.right() - 2.0, m.center().y + dy)], Stroke::new(1.0, Color32::from_gray(60)));
        }
    }
    // cabezal de la vista previa
    if cabezal >= *desde && cabezal <= *desde + *largo {
        let x = x_de(cabezal);
        pinta.line_segment([Pos2::new(x, r.top() + 3.0), Pos2::new(x, r.bottom() - 3.0)], Stroke::new(1.0, ACCENT2));
    }
    if resp.hovered() || resp.dragged() {
        let cur = match ui.data(|d| d.get_temp::<Agarre>(id)) {
            Some(Agarre::Todo(_)) => egui::CursorIcon::Grabbing,
            Some(_) => egui::CursorIcon::ResizeHorizontal,
            None => match resp.hover_pos() {
                Some(p) if (p.x - xa).abs() <= 10.0 || (p.x - xz).abs() <= 10.0 => egui::CursorIcon::ResizeHorizontal,
                Some(p) if p.x > xa && p.x < xz => egui::CursorIcon::Grab,
                _ => egui::CursorIcon::PointingHand,
            },
        };
        ui.ctx().set_cursor_icon(cur);
    }
    cambio
}

/// El tramo más fuerte de la canción con ese largo (suele ser el coro).
fn tramo_fuerte(b: &Buf, largo: f64) -> f64 {
    let sr = b.sr as f64;
    let paso = (sr * 0.5) as usize;
    let fr = b.frames();
    if fr == 0 {
        return 0.0;
    }
    // energía de cada medio segundo
    let bloques: Vec<f32> = (0..fr.div_ceil(paso))
        .map(|k| {
            let (a, z) = (k * paso, ((k + 1) * paso).min(fr));
            let mut s = 0.0f32;
            for i in (a..z).step_by(4) {
                let (l, r) = b.at(i);
                s += l * l + r * r;
            }
            s
        })
        .collect();
    let n = ((largo * 2.0) as usize).max(1);
    if bloques.len() <= n {
        return 0.0;
    }
    let mut mejor = (0usize, -1.0f32);
    let mut suma: f32 = bloques[..n].iter().sum();
    for k in 0..=bloques.len() - n {
        if k > 0 {
            suma += bloques[k + n - 1] - bloques[k - 1];
        }
        // los primeros 10 segundos casi nunca son el coro
        let peso = if (k as f64) < 20.0 { 0.85 } else { 1.0 };
        if suma * peso > mejor.1 {
            mejor = (k, suma * peso);
        }
    }
    // empieza un poquito antes, para entrar con el golpe
    (mejor.0 as f64 * 0.5 - 0.5).max(0.0)
}

impl StudioApp {
    pub(super) fn alternar_video(&mut self) {
        if !self.video.abierto && self.mix.abierto {
            self.alternar_mix();
        }
        if !self.video.abierto && self.lab.abierto {
            self.alternar_lab();
        }
        self.video.abierto = !self.video.abierto;
        if self.video.abierto {
            if !self.video.iniciado {
                self.video.iniciado = true;
                self.video.entera = false;
                self.video.largo = 30.0;
                self.video.aj = Ajustes::default();
            }
            if self.video.aj.titulo.is_empty() {
                self.video.aj.titulo = self.p.name.clone();
            }
            if self.video.letras.is_none() {
                self.video.letras = Some(vid::letras());
            }
            self.msg = "Video para redes: elige la canción, el estilo y el formato · F7 vuelve al estudio.".into();
        } else {
            self.video_parar();
        }
    }

    fn video_parar(&mut self) {
        if self.video.sonando {
            self.video.sonando = false;
            dj::enviar(DjCmd::Previa(None));
        }
    }

    /// Tramo elegido (desde, hasta) en segundos.
    fn video_tramo(&self) -> (f64, f64) {
        let dur = self.video.audio.as_ref().map(|b| b.secs() as f64).unwrap_or(0.0);
        if self.video.entera {
            (0.0, dur)
        } else {
            let d = self.video.desde.clamp(0.0, (dur - 1.0).max(0.0));
            (d, (d + self.video.largo.max(1.0)).min(dur))
        }
    }

    fn video_elegir_fuente(&mut self, f: Fuente) {
        self.video_parar();
        self.video.aviso = None;
        self.video.listo = None;
        self.video.karaoke.clear();
        self.video.dibujado = None;
        match &f {
            Fuente::MiCancion => {
                self.plugins_store_state();
                let mut bank = self.bank();
                media::ensure(&self.p, &self.plat.data_dir, &mut bank.files);
                let mut setup = self.export_setup();
                let proj = self.p.clone();
                let av = Arc::new(AtomicU32::new(0));
                let av2 = av.clone();
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let cancel = AtomicBool::new(false);
                    let data = crate::engine::render_song_with(&proj, &bank, 44_100.0, &av2, &cancel, &mut setup);
                    let r = if data.iter().all(|x| x.abs() < 1e-5) { Err("tu canción está en silencio (¿la Playlist está vacía?)".to_string()) } else { Ok(Buf { ch: 2, sr: 44_100.0, data }) };
                    let _ = tx.send(r);
                });
                self.video.cargando = Some((rx, av));
                self.video.audio = None;
                self.video.nombre = if self.p.name.trim().is_empty() { "Tu canción".into() } else { self.p.name.clone() };
                self.video.karaoke = self.p.karaoke.clone();
                self.video.aj.titulo = self.video.nombre.clone();
                self.video.aj.letra = !self.video.karaoke.is_empty();
            }
            Fuente::Plato(p) => {
                let Some(t) = &self.mix.platos[*p].pista else { return };
                self.video.audio = Some(t.buf.clone());
                self.video.nombre = t.nombre.clone();
                self.video.cargando = None;
                // «Artista - Título» en el nombre del archivo
                let (art, tit) = match t.nombre.split_once(" - ") {
                    Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
                    None => (String::new(), t.nombre.clone()),
                };
                self.video.aj.titulo = tit;
                self.video.aj.artista = art;
                self.video.aj.letra = false;
                self.video_al_cargar();
            }
            Fuente::Archivo(r) => {
                let r = r.clone();
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(media::decode(&r));
                });
                self.video.cargando = Some((rx, Arc::new(AtomicU32::new(0))));
                self.video.audio = None;
                let base = f.clone();
                if let Fuente::Archivo(r) = &base {
                    let n = r.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    self.video.nombre = n.clone();
                    let (art, tit) = match n.split_once(" - ") {
                        Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
                        None => (String::new(), n),
                    };
                    self.video.aj.titulo = tit;
                    self.video.aj.artista = art;
                    self.video.aj.letra = false;
                }
            }
        }
        self.video.fuente = Some(f);
    }

    /// Recién cargada la canción: arranca en su parte más fuerte.
    fn video_al_cargar(&mut self) {
        if let Some(b) = &self.video.audio {
            let dur = b.secs() as f64;
            if dur <= self.video.largo + 1.0 {
                self.video.entera = true;
            }
            self.video.largo = self.video.largo.min(dur);
            self.video.desde = tramo_fuerte(b, self.video.largo);
            self.video.t_vista = self.video.desde + 1.5;
            self.video.picos = picos_de(b, 240);
            self.video.dibujado = None;
        }
    }

    fn video_paso(&mut self, ctx: &egui::Context) {
        if let Some((rx, _)) = &self.video.cargando {
            match rx.try_recv() {
                Ok(Ok(b)) => {
                    self.video.cargando = None;
                    self.video.audio = Some(Arc::new(b));
                    self.video_al_cargar();
                }
                Ok(Err(e)) => {
                    self.video.cargando = None;
                    self.video.fuente = None;
                    self.video.aviso = Some(format!("No se pudo preparar la canción: {e}"));
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
                Err(_) => self.video.cargando = None,
            }
        }
        if let Some(tr) = &self.video.trabajo {
            match tr.rx.try_recv() {
                Ok(Ok(ruta)) => {
                    self.video.trabajo = None;
                    #[cfg(target_os = "android")]
                    audio::avisar_archivo_nuevo(&ruta);
                    self.msg = format!("Video listo: {}", ruta.display());
                    self.video.listo = Some(ruta);
                }
                Ok(Err(e)) => {
                    self.video.trabajo = None;
                    self.video.aviso = Some(if e == "cancelado" { "Se canceló el video.".into() } else { format!("No se pudo crear el video: {e}") });
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(150)),
                Err(_) => self.video.trabajo = None,
            }
        }
        // escucha: la vista previa sigue a la música
        if self.video.sonando {
            match dj::estado().previa() {
                Some(s) => {
                    let (desde, _) = self.video_tramo();
                    self.video.t_vista = desde + s;
                    ctx.request_repaint();
                }
                None => self.video.sonando = false,
            }
        }
    }

    fn video_escuchar(&mut self) {
        if self.video.sonando {
            self.video_parar();
            return;
        }
        let Some(b) = self.video.audio.clone() else { return };
        let (desde, hasta) = self.video_tramo();
        let tramo = if desde <= 0.0 && hasta >= b.secs() as f64 - 0.01 {
            b
        } else {
            let (a, z) = ((desde * b.sr as f64) as usize, ((hasta * b.sr as f64) as usize).min(b.frames()));
            Arc::new(Buf { ch: b.ch, sr: b.sr, data: b.data[a * b.ch..z * b.ch].to_vec() })
        };
        // si estaba sonando una escucha previa de MixEngine, se calla
        self.mix_previa_parar();
        dj::enviar(DjCmd::Previa(Some(tramo)));
        self.video.sonando = true;
        self.video.t_vista = desde;
    }

    fn video_crear(&mut self) {
        let Some(audio) = self.video.audio.clone() else { return };
        self.video_parar();
        let (desde, hasta) = self.video_tramo();
        let (_, _, w, h) = FORMATOS[self.video.aj.formato];
        let (w, h) = if self.video.calidad_720 { ((w * 2 / 3) & !1, (h * 2 / 3) & !1) } else { (w, h) };
        let dir = carpeta_videos(&self.plat);
        let base = limpio(&self.video.aj.titulo);
        let mut ruta = dir.join(format!("{base} - video.mp4"));
        let mut i = 2;
        while ruta.exists() {
            ruta = dir.join(format!("{base} - video ({i}).mp4"));
            i += 1;
        }
        let letras = self.video.letras.get_or_insert_with(vid::letras).clone();
        let karaoke = if self.video.aj.letra { self.video.karaoke.clone() } else { vec![] };
        let portada = self.video.portada.as_ref().map(|p| (*p.1).clone());
        self.video.listo = None;
        self.video.trabajo = Some(vid::armar(self.video.aj.clone(), (w, h), portada, letras, audio, karaoke, desde, hasta, ruta));
    }

    fn video_portada(&mut self, ctx: &egui::Context, ruta: PathBuf) {
        match vid::abrir_imagen(&ruta) {
            Ok(img) => {
                let chica = img.achicar(((img.w * 96) / img.w.max(img.h)).max(1), ((img.h * 96) / img.w.max(img.h)).max(1));
                let ci = egui::ColorImage::from_rgba_unmultiplied([chica.w, chica.h], &chica.px);
                self.video.miniatura = Some(ctx.load_texture("video_portada", ci, egui::TextureOptions::LINEAR));
                self.video.portada = Some((ruta, Arc::new(img)));
                self.video.escena = None;
                self.video.dibujado = None;
            }
            Err(e) => self.video.aviso = Some(e),
        }
    }

    /// Imágenes del teléfono (las más nuevas primero) para elegir la portada.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    fn video_buscar_imagenes(&mut self) {
        let mut v: Vec<(std::time::SystemTime, PathBuf)> = vec![];
        let raiz = PathBuf::from("/storage/emulated/0");
        for d in ["DCIM/Camera", "DCIM", "Pictures", "Pictures/Screenshots", "DCIM/Screenshots", "Download", "Pictures/WhatsApp", "Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Images"] {
            let Ok(rd) = std::fs::read_dir(raiz.join(d)) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                if matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
                    let t = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                    v.push((t, p));
                }
            }
        }
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v.dedup_by(|a, b| a.1 == b.1);
        self.video.imagenes = Some(v.into_iter().take(120).map(|x| x.1).collect());
    }

    /// La pantalla entera del Video.
    pub(crate) fn video_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.video_paso(&ctx);
        let compacto = self.plat.mobile || ctx.content_rect().width() < 900.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new("VIDEO PARA REDES").strong().size(if compacto { 13.0 } else { 15.0 }).color(Color32::WHITE));
            ui.add_space(8.0);
            ui.label(RichText::new("Tu canción con imagen, lista para subir a historias, Reels, TikTok o YouTube.").small().color(DIM));
        });
        ui.add_space(6.0);
        let disp = ui.available_rect_before_wrap();
        ui.allocate_rect(disp, Sense::hover());
        let ancho_lado = if compacto { (disp.width() * 0.52).max(300.0) } else { 380.0 };
        let r_vista = Rect::from_min_max(disp.min, Pos2::new(disp.right() - ancho_lado - 8.0, disp.bottom()));
        let r_lado = Rect::from_min_max(Pos2::new(r_vista.right() + 8.0, disp.top()), disp.max);
        self.video_vista(ui, r_vista);
        ui.painter().rect_filled(r_lado, 8, PANEL);
        // abajo, siempre a la vista: crear, el avance y el video listo
        let alto_abajo = if self.video.listo.is_some() { 150.0 } else { 86.0 };
        let r_abajo = Rect::from_min_max(Pos2::new(r_lado.left() + 10.0, r_lado.bottom() - alto_abajo), Pos2::new(r_lado.right() - 10.0, r_lado.bottom() - 8.0));
        let r_arriba = Rect::from_min_max(r_lado.min + Vec2::splat(10.0), Pos2::new(r_lado.right() - 10.0, r_abajo.top() - 6.0));
        ui.painter().line_segment([Pos2::new(r_lado.left() + 10.0, r_abajo.top() - 3.0), Pos2::new(r_lado.right() - 10.0, r_abajo.top() - 3.0)], Stroke::new(1.0, LINE));
        let mut lado = ui.new_child(egui::UiBuilder::new().max_rect(r_arriba));
        egui::ScrollArea::vertical().id_salt("video_lado").auto_shrink([false, false]).show(&mut lado, |ui| self.video_opciones(ui, &ctx));
        let mut abajo = ui.new_child(egui::UiBuilder::new().max_rect(r_abajo));
        self.video_crear_ui(&mut abajo);
    }

    fn video_vista(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter_at(r);
        p.rect_filled(r, 8, Color32::from_gray(8));
        let (_, _, fw, fh) = FORMATOS[self.video.aj.formato];
        // abajo queda lugar para escuchar y moverse
        let abajo = 58.0;
        let caja = Rect::from_min_max(r.min + Vec2::splat(10.0), Pos2::new(r.right() - 10.0, r.bottom() - abajo));
        let k = (caja.width() / fw as f32).min(caja.height() / fh as f32);
        let tam = Vec2::new(fw as f32 * k, fh as f32 * k);
        let marco = Rect::from_center_size(caja.center(), tam);
        if let Some((_, av)) = &self.video.cargando {
            let a = av.load(Ordering::Relaxed);
            p.text(marco.center(), Align2::CENTER_CENTER, if a > 0 { format!("Preparando la canción… {} %", a.min(100)) } else { "Preparando la canción…".into() }, FontId::proportional(14.0), ACCENT2);
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return;
        }
        let Some(audio) = self.video.audio.clone() else {
            p.rect_stroke(marco, 10, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
            p.text(marco.center(), Align2::CENTER_CENTER, "Elige una canción\n(a la derecha)", FontId::proportional(15.0), DIM);
            return;
        };
        // tamaño de la vista previa: lo que ocupa en pantalla (con tope, para que sea liviana)
        let ppp = ui.ctx().pixels_per_point();
        let esc = ((tam.x * ppp) / fw as f32).min(0.5);
        let (pw, ph) = (((fw as f32 * esc) as usize).max(32) & !1, ((fh as f32 * esc) as usize).max(32) & !1);
        let portada_id = self.video.portada.as_ref().map(|p| Arc::as_ptr(&p.1) as usize).unwrap_or(0);
        let rehacer = self.video.escena.as_ref().is_none_or(|(a, t, pid, _)| *a != self.video.aj || *t != (pw, ph) || *pid != portada_id);
        if rehacer {
            let letras = self.video.letras.get_or_insert_with(vid::letras).clone();
            let portada = self.video.portada.as_ref().map(|p| (*p.1).clone());
            let e = Escena::new(self.video.aj.clone(), pw, ph, portada, letras.0, letras.1);
            self.video.escena = Some((self.video.aj.clone(), (pw, ph), portada_id, e));
            self.video.lienzo = Some(Lienzo::new(pw, ph));
            self.video.dibujado = None;
        }
        let (desde, hasta) = self.video_tramo();
        let t = self.video.t_vista.clamp(desde, hasta.max(desde));
        let huella = huella_aj(&self.video.aj, portada_id) ^ (pw * 31 + ph) as u64;
        if self.video.dibujado != Some((t, huella)) {
            let son = self.video.oido.oir(&audio, t, escena::barras_de(self.video.aj.estilo));
            if let (Some((_, _, _, e)), Some(lz)) = (&self.video.escena, &mut self.video.lienzo) {
                let karaoke: &[Vec<crate::project::Palabra>] = if self.video.aj.letra { &self.video.karaoke } else { &[] };
                vid::cuadro_suelto(e, lz, &audio, &son, karaoke, t, desde, hasta);
                let ci = egui::ColorImage::from_rgba_unmultiplied([lz.w, lz.h], &lz.px);
                match &mut self.video.textura {
                    Some(tx) => tx.set(ci, egui::TextureOptions::LINEAR),
                    None => self.video.textura = Some(ui.ctx().load_texture("video_vista", ci, egui::TextureOptions::LINEAR)),
                }
            }
            self.video.dibujado = Some((t, huella));
        }
        if let Some(tx) = &self.video.textura {
            p.rect_filled(marco.translate(Vec2::new(0.0, 4.0)).expand(2.0), 12, Color32::from_black_alpha(120));
            p.image(tx.id(), marco, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            p.rect_stroke(marco, 2, Stroke::new(1.0, Color32::from_gray(50)), egui::StrokeKind::Outside);
        }
        // escuchar y moverse por el tramo
        let fila = Rect::from_min_max(Pos2::new(r.left() + 12.0, r.bottom() - abajo + 8.0), Pos2::new(r.right() - 12.0, r.bottom() - 8.0));
        let mut fu = ui.new_child(egui::UiBuilder::new().max_rect(fila).layout(Layout::left_to_right(Align::Center)));
        let txt = if self.video.sonando { "Parar" } else { "Escuchar" };
        if fu.add(egui::Button::new(RichText::new(txt).strong()).min_size(Vec2::new(110.0, 34.0))).on_hover_text("Escucha el tramo mientras ves cómo queda").clicked() {
            self.video_escuchar();
        }
        fu.add_space(8.0);
        let mut tv = t;
        let ancho = (fila.width() - 200.0).max(80.0);
        fu.spacing_mut().slider_width = ancho;
        let r = fu.add(egui::Slider::new(&mut tv, desde..=hasta.max(desde + 0.01)).show_value(false));
        if r.changed() {
            self.video_parar();
            self.video.t_vista = tv;
        }
        fu.label(RichText::new(format!("{} / {}", escena::mmss(t - desde), escena::mmss(hasta - desde))).color(ACCENT2));
    }

    fn video_opciones(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let titulo = |ui: &mut Ui, n: &str, t: &str| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 10.0, ACCENT);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, n.trim(), FontId::proportional(12.0), Color32::from_gray(15));
                ui.label(RichText::new(t).strong().size(14.0).color(Color32::WHITE));
            });
            ui.add_space(2.0);
        };
        // 1. canción
        titulo(ui, " 1 ", "La canción");
        ui.horizontal_wrapped(|ui| {
            let actual = self.video.fuente.clone();
            let sel = |f: Fuente| actual.as_ref() == Some(&f);
            if ui.selectable_label(sel(Fuente::MiCancion), "Tu canción").on_hover_text("La canción del proyecto, tal como sale al exportarla").clicked() {
                self.video_elegir_fuente(Fuente::MiCancion);
            }
            for p in 0..2 {
                if self.mix.platos[p].pista.is_some() && ui.selectable_label(sel(Fuente::Plato(p)), format!("Plato {} de MixEngine", if p == 0 { "A" } else { "B" })).on_hover_text(self.mix.platos[p].pista.as_ref().map(|t| t.nombre.clone()).unwrap_or_default()).clicked() {
                    self.video_elegir_fuente(Fuente::Plato(p));
                }
            }
            #[cfg(not(target_os = "android"))]
            if ui.button("Abrir audio…").clicked() {
                if let Some(f) = rfd::FileDialog::new().set_title("Canción para el video").add_filter("Audio", &media::AUDIO_EXT).set_directory(&self.plat.export_dir).pick_file() {
                    self.video_elegir_fuente(Fuente::Archivo(f));
                }
            }
        });
        #[cfg(target_os = "android")]
        ui.label(RichText::new("Otra canción: cárgala en un plato de MixEngine y elígela acá.").small().color(DIM));
        if let Some(b) = &self.video.audio {
            ui.label(RichText::new(format!("{} · {}", self.video.nombre, escena::mmss(b.secs() as f64))).color(ACCENT2));
        }
        if let Some(a) = self.video.aviso.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(a).color(RED));
                if ui.small_button("×").clicked() {
                    self.video.aviso = None;
                }
            });
        }
        ui.add_space(6.0);
        // 2. tramo
        titulo(ui, " 2 ", "Qué parte");
        let dur = self.video.audio.as_ref().map(|b| b.secs() as f64).unwrap_or(0.0);
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(self.video.entera, "Entera").clicked() {
                self.video_parar();
                self.video.entera = true;
                self.video.dibujado = None;
            }
            for s in [15.0, 30.0, 60.0] {
                if dur > 0.0 && s > dur {
                    continue;
                }
                if ui.selectable_label(!self.video.entera && self.video.largo == s, format!("{s:.0} s")).on_hover_text("Un tramo de ese largo (empieza en la parte más fuerte)").clicked() {
                    self.video_parar();
                    self.video.entera = false;
                    self.video.largo = s;
                    if let Some(b) = &self.video.audio {
                        self.video.desde = tramo_fuerte(b, s);
                    }
                    self.video.t_vista = self.video.desde;
                    self.video.dibujado = None;
                }
            }
            let libre = !self.video.entera && ![15.0, 30.0, 60.0].contains(&self.video.largo);
            if ui.selectable_label(libre, "A tu gusto").on_hover_text("Marca en la barra de abajo desde dónde hasta dónde").clicked() && !libre {
                self.video_parar();
                if self.video.entera {
                    // empieza con la canción entera marcada, para recortarla
                    self.video.desde = 0.0;
                    self.video.largo = dur;
                }
                self.video.entera = false;
                self.video.dibujado = None;
            }
        });
        if dur > 0.0 {
            // la barra: con «Entera» muestra toda marcada; al tocarla pasa a elegir a tu gusto
            let (mut d, mut l) = if self.video.entera { (0.0, dur) } else { (self.video.desde, self.video.largo.min(dur)) };
            let cab = self.video.t_vista;
            if let Some(ag) = barra_tramo(ui, &self.video.picos, dur, &mut d, &mut l, cab) {
                self.video_parar();
                self.video.entera = false;
                self.video.desde = d;
                self.video.largo = l;
                // la vista previa muestra el borde que mueves
                self.video.t_vista = match ag {
                    Agarre::Fin => (d + l - 1.5).max(d),
                    _ => d,
                };
                self.video.dibujado = None;
            }
            let (desde, hasta) = self.video_tramo();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Desde").small().color(DIM));
                let mut a = desde;
                let ra = ui.add(egui::DragValue::new(&mut a).range(0.0..=(dur - TRAMO_MIN).max(0.0)).speed(0.1).custom_formatter(|v, _| mmss_d(v)).custom_parser(leer_tiempo).update_while_editing(false));
                ui.label(RichText::new("hasta").small().color(DIM));
                let mut z = hasta;
                let rz = ui.add(egui::DragValue::new(&mut z).range(TRAMO_MIN.min(dur)..=dur).speed(0.1).custom_formatter(|v, _| mmss_d(v)).custom_parser(leer_tiempo).update_while_editing(false));
                ui.label(RichText::new(format!("· dura {}", escena::mmss(hasta - desde))).small().color(ACCENT2));
                if ra.changed() || rz.changed() {
                    self.video_parar();
                    let (mut a, mut z) = (a.clamp(0.0, dur), z.clamp(0.0, dur));
                    if ra.changed() && z - a < TRAMO_MIN {
                        z = (a + TRAMO_MIN).min(dur);
                        a = a.min(z - TRAMO_MIN.min(z));
                    } else if z - a < TRAMO_MIN {
                        a = (z - TRAMO_MIN).max(0.0);
                        z = z.max(a + TRAMO_MIN.min(dur));
                    }
                    self.video.entera = false;
                    self.video.desde = a;
                    self.video.largo = z - a;
                    self.video.t_vista = if rz.changed() { (z - 1.5).max(a) } else { a };
                    self.video.dibujado = None;
                }
            });
            if !self.video.entera && ui.small_button("Ir a la parte más fuerte").on_hover_text("Lleva el tramo, con su largo, a la parte que más suena (suele ser el coro)").clicked() {
                self.video_parar();
                if let Some(b) = &self.video.audio {
                    self.video.desde = tramo_fuerte(b, self.video.largo);
                    self.video.t_vista = self.video.desde;
                    self.video.dibujado = None;
                }
            }
        }
        ui.add_space(6.0);
        // 3. portada
        titulo(ui, " 3 ", "La portada");
        ui.horizontal(|ui| {
            if let Some(m) = &self.video.miniatura {
                ui.add(egui::Image::new(m).fit_to_exact_size(Vec2::splat(56.0)).corner_radius(6));
            }
            ui.vertical(|ui| {
                #[cfg(not(target_os = "android"))]
                if ui.button("Elegir imagen…").clicked() {
                    if let Some(f) = rfd::FileDialog::new().set_title("Portada del video").add_filter("Imagen", &["png", "jpg", "jpeg"]).pick_file() {
                        self.video_portada(ctx, f);
                    }
                }
                #[cfg(target_os = "android")]
                if ui.button("Elegir de tus fotos").clicked() {
                    audio::pedir_permisos(&["android.permission.READ_MEDIA_IMAGES", "android.permission.READ_EXTERNAL_STORAGE"]);
                    self.video_buscar_imagenes();
                }
                if self.video.portada.is_some() && ui.small_button("Quitar").clicked() {
                    self.video.portada = None;
                    self.video.miniatura = None;
                    self.video.dibujado = None;
                }
                if self.video.portada.is_none() {
                    ui.label(RichText::new("Sin portada se dibuja un cuadro con una nota.").small().color(DIM));
                }
            });
        });
        let _ = ctx;
        if let Some(lista) = self.video.imagenes.clone() {
            egui::Frame::new().fill(PANEL2).corner_radius(6).inner_margin(6).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Tus imágenes más nuevas").small().color(DIM));
                    if ui.small_button("Cerrar").clicked() {
                        self.video.imagenes = None;
                    }
                });
                if lista.is_empty() {
                    ui.label(RichText::new("No se encontraron (¿diste permiso a las fotos?). Toca otra vez «Elegir de tus fotos».").small().color(DIM));
                }
                egui::ScrollArea::vertical().max_height(180.0).id_salt("video_imgs").show(ui, |ui| {
                    for r in &lista {
                        let n = r.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        if ui.selectable_label(false, n).clicked() {
                            self.video.imagenes = None;
                            self.video_portada(ctx, r.clone());
                        }
                    }
                });
            });
        }
        ui.add_space(6.0);
        // 4. textos
        titulo(ui, " 4 ", "Los textos");
        egui::Grid::new("video_textos").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(RichText::new("Título").small().color(DIM));
            if ui.add(egui::TextEdit::singleline(&mut self.video.aj.titulo).desired_width(f32::INFINITY)).changed() {
                self.video.dibujado = None;
            }
            ui.end_row();
            ui.label(RichText::new("Artista").small().color(DIM));
            if ui.add(egui::TextEdit::singleline(&mut self.video.aj.artista).desired_width(f32::INFINITY).hint_text("Tu nombre artístico")).changed() {
                self.video.dibujado = None;
            }
            ui.end_row();
        });
        ui.add_enabled_ui(!self.video.karaoke.is_empty(), |ui| {
            ui.checkbox(&mut self.video.aj.letra, "Letra (karaoke)")
                .on_hover_text("La línea que se canta, palabra por palabra")
                .on_disabled_hover_text("Solo con «Tu canción» y la letra sincronizada (Herramientas › Sacar la letra, o el panel Karaoke)");
        });
        ui.checkbox(&mut self.video.aj.marca, "«Hecho con NoName Studio» en una esquina");
        ui.add_space(6.0);
        // 5. estilo
        titulo(ui, " 5 ", "El estilo");
        ui.horizontal_wrapped(|ui| {
            for (i, n) in ESTILOS.iter().enumerate() {
                let ayuda = ["La portada grande con barras que bailan", "La portada en un círculo rodeado de barras", "La onda del sonido cruzando la pantalla", "Un disco que gira con la portada al centro"][i];
                if ui.selectable_label(self.video.aj.estilo == i, *n).on_hover_text(ayuda).clicked() {
                    self.video.aj.estilo = i;
                }
            }
        });
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            for (i, n) in PALETAS.iter().enumerate() {
                if i == 0 && self.video.portada.is_none() && self.video.aj.paleta == 0 {
                    // sin portada, «De la portada» usa el rojo de la casa
                }
                if ui.selectable_label(self.video.aj.paleta == i, *n).clicked() {
                    self.video.aj.paleta = i;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(self.video.portada.is_some(), |ui| {
                ui.checkbox(&mut self.video.aj.fondo_portada, "Fondo con la portada difuminada");
            });
            ui.checkbox(&mut self.video.aj.particulas, "Puntitos de luz");
        });
        ui.add_space(6.0);
        // 6. formato
        titulo(ui, " 6 ", "El formato");
        for (i, (n, ayuda, w, h)) in FORMATOS.iter().enumerate() {
            if ui.selectable_label(self.video.aj.formato == i, format!("{n}  ·  {ayuda}")).on_hover_text(format!("{w} × {h}")).clicked() {
                self.video.aj.formato = i;
            }
        }
        ui.checkbox(&mut self.video.calidad_720, "Más liviano (720p)").on_hover_text("Se arma más rápido y pesa menos; se ve un poco menos nítido");
    }

    fn video_crear_ui(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        // crear
        if let Some(tr) = &self.video.trabajo {
            let a = tr.avance.load(Ordering::Relaxed) as f32 / 1000.0;
            let seg = tr.inicio.elapsed().as_secs_f32();
            let falta = if a > 0.03 { format!(" · faltan unos {}", escena::mmss((seg / a * (1.0 - a)) as f64)) } else { String::new() };
            ui.add(egui::ProgressBar::new(a).text(format!("Creando el video… {:.0} %{falta}", a * 100.0)));
            if ui.button("Cancelar").clicked() {
                tr.cancelar.store(true, Ordering::Relaxed);
            }
        } else {
            let listo = self.video.audio.is_some();
            let b = egui::Button::new(RichText::new("Crear video").strong().size(16.0).color(Color32::from_gray(15))).fill(ACCENT).min_size(Vec2::new(ui.available_width(), 40.0));
            if ui.add_enabled(listo, b).on_disabled_hover_text("Primero elige la canción").clicked() {
                self.video_crear();
            }
            if listo {
                let (d, h) = self.video_tramo();
                ui.label(RichText::new(format!("MP4 de {} con imagen y sonido · se guarda en «{}»", escena::mmss(h - d), carpeta_videos(&self.plat).display())).small().color(DIM));
            }
        }
        if let Some(r) = self.video.listo.clone() {
            ui.add_space(6.0);
            egui::Frame::new().fill(PANEL2).corner_radius(8).inner_margin(8).show(ui, |ui| {
                ui.label(RichText::new("¡Video listo!").strong().color(GREEN));
                ui.label(RichText::new(r.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).small());
                ui.horizontal(|ui| {
                    #[cfg(windows)]
                    if ui.button("Abrir carpeta").clicked() {
                        abrir_en_explorador(&r);
                    }
                    #[cfg(target_os = "android")]
                    if ui.button("Compartir").clicked() {
                        audio::compartir_archivo(&r);
                    }
                    if ui.small_button("Cerrar").clicked() {
                        self.video.listo = None;
                    }
                });
            });
        }
    }
}

//! Paleta: sugiere loops de tus carpetas que combinan con el proyecto (mismo tono o uno vecino y un
//! tempo cercano). Todo se analiza en tu equipo: el tempo y el tono salen del nombre del archivo o,
//! si no lo dice, de escuchar el audio. Al agregarlo, el loop se ajusta al tempo y al tono.
use super::*;
use crate::analisis;
use crate::media;

/// Un loop analizado.
#[derive(Clone, Debug)]
pub(super) struct ItemPaleta {
    pub ruta: PathBuf,
    /// tempo del loop (0 = sin ritmo claro)
    pub bpm: f32,
    /// (tónica, ¿menor?)
    pub tono: Option<(u8, bool)>,
    pub secs: f32,
}

/// Estado de la ventana.
#[derive(Default)]
pub(super) struct Paleta {
    pub items: Vec<ItemPaleta>,
    pub buscando: bool,
    pub buscado: bool,
    /// 0 = todo, 1 = con tono (melodías), 2 = sin tono (baterías)
    pub filtro: u8,
}

/// Qué tan bien combina un loop con el proyecto (0..1) y cuánto hay que moverlo de tono.
fn combina(it: &ItemPaleta, bpm: f32, key: u8, menor: bool) -> (f32, i32) {
    let tempo = if it.bpm > 0.0 {
        let r = it.bpm / bpm;
        let d = [r, r * 2.0, r / 2.0].iter().map(|x| x.ln().abs()).fold(f32::MAX, f32::min);
        (1.0 - d / 0.25).clamp(0.0, 1.0)
    } else {
        0.2
    };
    let (tono, semis) = match it.tono {
        None => (0.6, 0),
        Some((k, m)) => {
            // lo llevamos a la tonalidad del proyecto (o a su relativa) con el menor salto posible
            let destino = if m == menor { key as i32 } else if m { (key as i32 + 9) % 12 } else { (key as i32 + 3) % 12 };
            let mut s = (destino - k as i32).rem_euclid(12);
            if s > 6 {
                s -= 12;
            }
            let pena = s.abs() as f32 / 6.0;
            (1.0 - pena * 0.5, s)
        }
    };
    (tempo * 0.55 + tono * 0.45, semis)
}

fn nombre_tono(t: Option<(u8, bool)>) -> String {
    match t {
        Some((k, m)) => format!("{}{}", NOTE_NAMES[k as usize % 12], if m { "m" } else { "" }),
        None => "sin tono".into(),
    }
}

impl StudioApp {
    /// Carpetas donde buscar loops.
    fn paleta_carpetas(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = self.settings.fav_dirs.iter().chain(self.settings.kit_dirs.iter()).map(PathBuf::from).collect();
        dirs.push(media::samples_dir(&self.plat.data_dir));
        dirs.push(self.plat.data_dir.join("Mis sonidos"));
        if let Some(d) = &self.browser.dir {
            dirs.push(d.clone());
        }
        dirs.sort();
        dirs.dedup();
        dirs
    }

    /// Analiza los loops de tus carpetas en otro hilo.
    pub(super) fn paleta_buscar(&mut self) {
        let dirs = self.paleta_carpetas();
        let tx = self.file_tx.clone();
        let ctx = self.ctx.clone();
        self.paleta.buscando = true;
        self.paleta.buscado = true;
        std::thread::spawn(move || {
            let mut items = vec![];
            for p in super::herramientas_ui::candidatos(&dirs).into_iter().take(250) {
                let Ok(b) = media::decode(&p) else { continue };
                let secs = b.secs();
                // los loops duran de 1 a 40 segundos; lo más corto es un golpe suelto
                if !(1.0..=40.0).contains(&secs) {
                    continue;
                }
                let nombre = p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let low = nombre.to_lowercase();
                let bpm = if low.contains("bpm") { media::guess_bpm(&nombre, secs) } else { analisis::detectar_tempo(&b).unwrap_or(0.0) };
                let tono = analisis::tono_del_nombre(&nombre).or_else(|| analisis::detectar_tono(&b).filter(|t| t.2 > 0.15).map(|t| (t.0, t.1)));
                items.push(ItemPaleta { ruta: p, bpm, tono, secs });
            }
            let _ = tx.send(FileMsg::Paleta(items));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub(super) fn paleta_lista(&mut self, items: Vec<ItemPaleta>) {
        self.paleta.buscando = false;
        self.msg = format!("Paleta: {} loops analizados", items.len());
        self.paleta.items = items;
    }

    /// Agrega el loop en una pista libre donde está el cabezal, ajustado al tempo y al tono.
    fn paleta_agregar(&mut self, it: &ItemPaleta, semis: i32) {
        let desde = self.play_from;
        let track = self.free_track(desde, 4 * spb());
        let antes = self.p.audio_clips.len();
        self.import_to_playlist(&it.ruta, track, desde);
        if self.p.audio_clips.len() == antes {
            return;
        }
        let ss = self.p.step_secs() as f32;
        let pbpm = self.p.bpm;
        if let Some(c) = self.p.audio_clips.last_mut() {
            if it.bpm > 0.0 {
                // tempo del loop: lo que dura a tempo del proyecto
                let mut b = it.bpm;
                // si el loop va al doble o a la mitad, se usa el que queda más cerca
                if (b / pbpm).ln().abs() > (b / 2.0 / pbpm).ln().abs() {
                    b /= 2.0;
                } else if (b / pbpm).ln().abs() > (b * 2.0 / pbpm).ln().abs() {
                    b *= 2.0;
                }
                c.bpm = b;
                let largo = (it.secs * b / pbpm / ss).round().max(1.0) as u32;
                c.len = largo.div_ceil(4).max(1) * 4;
            }
            c.pitch = semis as f32;
        }
        self.msg = format!(
            "Loop agregado{}{}",
            if it.bpm > 0.0 { format!(" · ajustado a {:.0} bpm", pbpm) } else { String::new() },
            if semis != 0 { format!(" · {semis:+} semitonos para que quede en {}", self.p.key_label()) } else { String::new() }
        );
        self.send();
    }

    /// Ventana de la Paleta.
    pub(super) fn paleta_window(&mut self, ui: &mut Ui) {
        ui.set_width(if self.plat.mobile { 340.0 } else { 470.0 });
        if !self.paleta.buscado && !self.paleta.buscando {
            self.paleta_buscar();
        }
        let menor = SCALES[(self.p.scale as usize).min(SCALES.len() - 1)].1[3] && !SCALES[(self.p.scale as usize).min(SCALES.len() - 1)].1[4];
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Tu proyecto:").small().color(DIM));
            ui.label(RichText::new(format!("{} · {:.0} bpm", self.p.key_label(), self.p.bpm)).strong().color(ACCENT2));
        });
        if self.paleta.buscando {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Escuchando los loops de tus carpetas (tempo y tono)…");
            });
            return;
        }
        ui.horizontal(|ui| {
            for (i, n) in ["Todo", "Melodías", "Baterías"].iter().enumerate() {
                if ui.add(egui::Button::selectable(self.paleta.filtro == i as u8, *n)).clicked() {
                    self.paleta.filtro = i as u8;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Buscar de nuevo").on_hover_text("Vuelve a revisar tus carpetas (si agregaste sonidos)").clicked() {
                    self.paleta_buscar();
                }
            });
        });
        let mut lista: Vec<(ItemPaleta, f32, i32)> = self
            .paleta
            .items
            .iter()
            .filter(|it| match self.paleta.filtro {
                1 => it.tono.is_some(),
                2 => it.tono.is_none(),
                _ => true,
            })
            .map(|it| {
                let (c, s) = combina(it, self.p.bpm, self.p.key, menor);
                (it.clone(), c, s)
            })
            .collect();
        lista.sort_by(|a, b| b.1.total_cmp(&a.1));
        lista.truncate(40);
        if lista.is_empty() {
            ui.label(RichText::new("No se encontraron loops. Agrega carpetas con loops en el navegador de sonidos (favoritas o kits); se buscan hasta 3 carpetas adentro.").color(DIM));
            return;
        }
        ui.label(RichText::new("Primero lo que mejor combina · «Agregar» lo pone donde está el cabezal, ajustado al tempo y al tono.").small().color(DIM));
        let alto = if self.plat.mobile { 36.0 } else { 26.0 };
        let mut escuchar = None;
        let mut agregar = None;
        egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
            for (it, c, s) in &lista {
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new("Escuchar").min_size(Vec2::new(0.0, alto))).on_hover_text("Escuchar (tal como está)").clicked() {
                        escuchar = Some(it.ruta.clone());
                    }
                    if ui.add(egui::Button::new("Agregar").min_size(Vec2::new(0.0, alto))).clicked() {
                        agregar = Some((it.clone(), *s));
                    }
                    // barrita de qué tan bien combina
                    let (r, _) = ui.allocate_exact_size(Vec2::new(34.0, 6.0), Sense::hover());
                    ui.painter().rect_filled(r, 3, Color32::from_gray(45));
                    ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * c, r.height())), 3, if *c > 0.75 { GREEN } else { ACCENT2 });
                    let info = format!("{} · {}", nombre_tono(it.tono), if it.bpm > 0.0 { format!("{:.0} bpm", it.bpm) } else { "sin tempo".into() });
                    ui.label(RichText::new(info).monospace().small().color(DIM));
                    ui.add(egui::Label::new(it.ruta.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).truncate());
                });
            }
        });
        if let Some(p) = escuchar {
            self.preview_path(&p);
        }
        if let Some((it, s)) = agregar {
            self.paleta_agregar(&it, s);
        }
    }
}

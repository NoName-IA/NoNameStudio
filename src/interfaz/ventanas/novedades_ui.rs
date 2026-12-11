//! Ventana «Novedades»: qué trae cada versión. Se abre sola la primera vez que abres la app ya
//! actualizada (no en la primera instalación: ahí va el tutorial) y desde Archivo > «Novedades».
//! El texto sale de NOVEDADES.md (el mismo que se publica en GitHub con cada versión).
use super::*;

const TEXTO: &str = include_str!("../../../NOVEDADES.md");

/// Una versión: número y sus apartados (título y puntos).
struct Version {
    numero: String,
    apartados: Vec<(String, Vec<String>)>,
}

fn versiones() -> Vec<Version> {
    let mut v: Vec<Version> = vec![];
    for l in TEXTO.lines() {
        let l = l.trim_end();
        if let Some(n) = l.strip_prefix("## ") {
            v.push(Version { numero: n.trim().to_string(), apartados: vec![] });
        } else if let Some(t) = l.strip_prefix("### ") {
            if let Some(x) = v.last_mut() {
                x.apartados.push((t.trim().to_string(), vec![]));
            }
        } else if let Some(p) = l.trim_start().strip_prefix("- ") {
            if let Some(x) = v.last_mut() {
                if x.apartados.is_empty() {
                    x.apartados.push((String::new(), vec![]));
                }
                if let Some(a) = x.apartados.last_mut() {
                    a.1.push(p.trim().to_string());
                }
            }
        }
    }
    v
}

impl StudioApp {
    /// Al abrir: si es la primera vez con esta versión, muestra sus novedades.
    pub(super) fn novedades_al_abrir(&mut self) {
        let actual = env!("CARGO_PKG_VERSION");
        if self.settings.version_vista == actual {
            return;
        }
        // venía de otra versión: aviso animado «Se actualizó a …»
        if !self.settings.version_vista.is_empty() {
            self.actualiz.recien = Some((actual.to_string(), -1.0));
        }
        // en la primera instalación va el tutorial, no las novedades
        if self.settings.tutorial_done && versiones().iter().any(|v| v.numero == actual) {
            self.open_win(Win::Novedades);
        }
        self.settings.version_vista = actual.to_string();
        self.save_settings();
    }

    pub(super) fn novedades_window(&mut self, ui: &mut Ui) {
        let movil = self.plat.mobile;
        let ancho = if movil { 520.0 } else { 540.0 };
        ui.set_width(ancho);
        let todas = versiones();
        let actual = env!("CARGO_PKG_VERSION");
        let alto = (ui.ctx().content_rect().height() - 200.0).clamp(200.0, 480.0);
        let mut cerrar = false;
        egui::ScrollArea::vertical().max_height(alto).auto_shrink([false, true]).show(ui, |ui| {
            for (k, v) in todas.iter().enumerate() {
                let es_actual = v.numero == actual;
                let cuerpo = |ui: &mut Ui| {
                    for (titulo, puntos) in &v.apartados {
                        if !titulo.is_empty() {
                            ui.add_space(6.0);
                            ui.label(RichText::new(titulo).strong().size(14.0).color(ACCENT2));
                        }
                        for p in puntos {
                            ui.horizontal_top(|ui| {
                                // viñeta dibujada (la fuente no trae todas las viñetas)
                                let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 18.0), Sense::hover());
                                ui.painter().circle_filled(Pos2::new(r.center().x, r.top() + 9.0), 2.5, ACCENT2);
                                // ancho fijo: el texto no pasa por debajo de la barra de desplazamiento
                                ui.vertical(|ui| {
                                    ui.set_width(ancho - 44.0);
                                    ui.add(egui::Label::new(RichText::new(p).size(13.0)).wrap());
                                });
                            });
                        }
                    }
                };
                if k == 0 || es_actual {
                    ui.label(RichText::new(format!("Versión {}", v.numero)).strong().size(17.0).color(Color32::WHITE));
                    if es_actual {
                        ui.label(RichText::new("Es la que tienes ahora").small().color(DIM));
                    }
                    cuerpo(ui);
                    ui.add_space(10.0);
                } else {
                    egui::CollapsingHeader::new(RichText::new(format!("Versión {}", v.numero)).strong()).id_salt(("nov", &v.numero)).show(ui, |ui| cuerpo(ui));
                }
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("Entendido").strong()).min_size(Vec2::new(120.0, if movil { 38.0 } else { 30.0 }))).clicked() {
                    cerrar = true;
                }
            });
        });
        if cerrar {
            self.wins.retain(|w| *w != Win::Novedades);
        }
    }
}

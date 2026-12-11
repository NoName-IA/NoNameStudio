//! Pestañas de las vistas en la PC (Playlist · Channel Rack F1 · Piano Roll F2 · Mixer F3 · Pads F4 · MixEngine F5):
//! siempre en el mismo lugar (arriba de todo), también con el Piano Roll a pantalla completa.
//! Al cambiar de vista, la pastilla blanca se desliza hasta la pestaña nueva y el contenido aparece
//! con un fundido corto (solo al hacer clic: con las teclas F1…F4 el cambio es instantáneo).
use super::*;

/// Duración del deslizamiento de la pastilla y del fundido del contenido (segundos).
const DESLIZAR_S: f64 = 0.2;
const FUNDIDO_S: f64 = 0.16;

/// Curva que arranca rápido y frena al llegar.
fn salida(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

/// Estado de la animación de las pestañas.
#[derive(Default)]
pub(super) struct AnimVistas {
    /// posición y ancho desde donde sale la pastilla y hacia donde va, y cuándo empezó
    desde: Option<(f32, f32)>,
    hacia: (f32, f32),
    t0: f64,
    /// cuándo empezó el fundido del contenido (None = sin fundido)
    pub fundido: Option<f64>,
}

impl StudioApp {
    /// Qué pestaña está activa: 0 Playlist, 1 Channel Rack, 2 Piano Roll, 3 Mixer, 4 Pads.
    fn vista_activa(&self) -> usize {
        if self.mix.abierto {
            return 5;
        }
        if self.lab.abierto {
            return 6;
        }
        if self.video.abierto {
            return 7;
        }
        if self.roll_es_completo() {
            return 2;
        }
        if !self.ver_vista {
            return 0;
        }
        match self.view {
            View::Playlist | View::Rack => 1,
            View::Roll => 2,
            View::Mixer => 3,
            View::Pads => 4,
        }
    }

    /// Opacidad del contenido de la vista (fundido después de cambiar de pestaña con un clic).
    pub(super) fn opacidad_vista(&mut self, ctx: &egui::Context) -> f32 {
        let Some(t0) = self.anim_vistas.fundido else { return 1.0 };
        let t = ((ctx.input(|i| i.time) - t0) / FUNDIDO_S) as f32;
        if t >= 1.0 {
            self.anim_vistas.fundido = None;
            return 1.0;
        }
        ctx.request_repaint();
        0.25 + 0.75 * salida(t)
    }

    /// Franja de las pestañas (PC).
    pub(super) fn barra_vistas(&mut self, ui: &mut Ui) {
        let vistas: [(&str, &str); 8] = [("Playlist", ""), ("Channel Rack", "F1"), ("Piano Roll", "F2"), ("Mixer", "F3"), ("Pads", "F4"), ("MixEngine", "F5"), ("Laboratorio", "F6"), ("Video", "F7")];
        let ahora = ui.input(|i| i.time);
        // botones del pulgar del mouse: adelante = vista siguiente, atrás = anterior (entre F1 y F7,
        // MixEngine, Laboratorio y Video incluidos, dando la vuelta)
        let (atras, adelante) = ui.input(|i| (i.pointer.button_pressed(egui::PointerButton::Extra1), i.pointer.button_pressed(egui::PointerButton::Extra2)));
        if atras || adelante {
            let actual = self.vista_activa();
            let sig = match (actual, adelante) {
                // desde la Playlist sola: adelante abre Channel Rack (F1), atrás abre Video (F7)
                (0, true) => 1,
                (0, false) => 7,
                (a, true) => a % 7 + 1,
                (a, false) => (a + 5) % 7 + 1,
            };
            self.ir_a_vista(sig, ahora);
        }
        let activa = self.vista_activa();
        // medidas de cada pestaña
        let fuente = FontId::proportional(13.0);
        let fuente_tecla = FontId::proportional(10.0);
        let relleno = 14.0;
        let alto = 28.0;
        let medidas: Vec<(f32, f32)> = vistas
            .iter()
            .map(|(n, k)| {
                let w1 = ui.painter().layout_no_wrap(n.to_string(), fuente.clone(), Color32::WHITE).size().x;
                let w2 = if k.is_empty() { 0.0 } else { ui.painter().layout_no_wrap(k.to_string(), fuente_tecla.clone(), Color32::WHITE).size().x + 6.0 };
                (w1, w2)
            })
            .collect();
        let anchos: Vec<f32> = medidas.iter().map(|(a, b)| a + b + relleno * 2.0).collect();
        let total: f32 = anchos.iter().sum::<f32>() + 6.0;
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            let (caja, _) = ui.allocate_exact_size(Vec2::new(total, alto + 6.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(caja, 11, Color32::from_gray(24));
            // posiciones
            let mut x = caja.left() + 3.0;
            let mut rects = vec![];
            for w in &anchos {
                rects.push(Rect::from_min_size(Pos2::new(x, caja.top() + 3.0), Vec2::new(*w, alto)));
                x += w;
            }
            // pastilla blanca: se desliza de la pestaña anterior a la nueva
            let destino = (rects[activa].left(), rects[activa].width());
            if self.anim_vistas.hacia != destino {
                let actual = self.pastilla_actual(ahora);
                self.anim_vistas.desde = if self.anim_vistas.hacia.1 > 0.0 && !self.vista_por_tecla { Some(actual) } else { None };
                self.anim_vistas.hacia = destino;
                self.anim_vistas.t0 = ahora;
                self.vista_por_tecla = false;
            }
            let (px, pw) = self.pastilla_actual(ahora);
            if self.anim_vistas.desde.is_some() {
                ui.ctx().request_repaint();
            }
            let pastilla = Rect::from_min_size(Pos2::new(px, caja.top() + 3.0), Vec2::new(pw, alto));
            ui.painter().rect_filled(pastilla, 9, Color32::WHITE);
            // textos: oscuros donde los cubre la pastilla
            for (i, ((n, k), r)) in vistas.iter().zip(&rects).enumerate() {
                let resp = ui.interact(*r, ui.id().with(("vista", i)), Sense::click());
                let cubierta = pastilla.intersect(*r).width() / r.width().max(1.0);
                let claro = Color32::from_gray(if resp.hovered() && i != activa { 245 } else { 205 });
                let col = lerp_col(claro, Color32::from_gray(17), cubierta.clamp(0.0, 1.0));
                let col_k = lerp_col(Color32::from_gray(115), Color32::from_gray(95), cubierta.clamp(0.0, 1.0));
                let (w1, _) = medidas[i];
                let y = r.center().y;
                ui.painter().text(Pos2::new(r.left() + relleno, y), Align2::LEFT_CENTER, *n, fuente.clone(), col);
                if !k.is_empty() {
                    ui.painter().text(Pos2::new(r.left() + relleno + w1 + 6.0, y + 1.0), Align2::LEFT_CENTER, *k, fuente_tecla.clone(), col_k);
                }
                if i == 2 {
                    self.tut_mark("roll_tab", *r);
                }
                if i == 3 {
                    self.tut_mark("mixer", *r);
                }
                if i == 4 {
                    self.tut_mark("pads", *r);
                }
                let ayuda = match i {
                    0 => "Solo la Playlist (cierra la zona de abajo)".to_string(),
                    5 => "MixEngine (F5): mezcla canciones en vivo con dos platos".to_string(),
                    6 => "Laboratorio de sonido (F6): arma tu instrumento uniendo módulos con cables".to_string(),
                    7 => "Video para redes (F7): tu canción con imagen, en MP4".to_string(),
                    _ => format!("{n} ({k})"),
                };
                if resp.on_hover_text(ayuda).clicked() && i != activa {
                    self.ir_a_vista(i, ahora);
                }
            }
        });
    }

    /// Posición y ancho de la pastilla en este momento (con la animación).
    fn pastilla_actual(&mut self, ahora: f64) -> (f32, f32) {
        let a = &mut self.anim_vistas;
        let Some((x0, w0)) = a.desde else { return a.hacia };
        let t = ((ahora - a.t0) / DESLIZAR_S) as f32;
        if t >= 1.0 {
            a.desde = None;
            return a.hacia;
        }
        let k = salida(t);
        (x0 + (a.hacia.0 - x0) * k, w0 + (a.hacia.1 - w0) * k)
    }

    /// Cambia de vista desde una pestaña (con fundido del contenido).
    fn ir_a_vista(&mut self, i: usize, ahora: f64) {
        self.roll_menu = None;
        self.anim_vistas.fundido = Some(ahora);
        if i == 5 {
            if !self.mix.abierto {
                self.alternar_mix();
            }
            return;
        }
        if i == 6 {
            if !self.lab.abierto {
                self.alternar_lab();
            }
            return;
        }
        if i == 7 {
            if !self.video.abierto {
                self.alternar_video();
            }
            return;
        }
        if self.mix.abierto {
            self.alternar_mix();
        }
        if self.lab.abierto {
            self.alternar_lab();
        }
        if self.video.abierto {
            self.alternar_video();
        }
        if i == 0 {
            self.ver_vista = false;
            return;
        }
        let v = [View::Playlist, View::Rack, View::Roll, View::Mixer, View::Pads][i];
        if v == View::Roll && self.view != View::Roll {
            self.vista_antes_roll = self.view;
            self.roll_center = true;
        }
        self.view = v;
        self.vista_prev = v;
        self.ver_vista = true;
    }

    /// Con el zoom vinculado, acercar o alejar la Playlist hace lo mismo en el Piano Roll y al revés
    /// (los dos parten de su zoom normal: 72 puntos por compás en la Playlist, 1× en el Piano Roll).
    pub(super) fn zoom_sync(&mut self) {
        let (pl, roll) = (self.pl_bw, self.roll_zx);
        if self.settings.zoom_vinculado && self.zoom_prev.0 > 0.0 {
            if (pl - self.zoom_prev.0).abs() > 1e-3 {
                self.roll_zx = (pl / 72.0).clamp(0.4, 3.0);
                self.roll_zoom_manual = true;
            } else if self.zoom_toque && (roll - self.zoom_prev.1).abs() > 1e-3 {
                self.pl_bw = (roll * 72.0).clamp(16.0, 240.0);
            }
        }
        self.zoom_prev = (self.pl_bw, self.roll_zx);
        self.zoom_toque = false;
    }

    /// Botón «Vincular zoom» (en la Playlist y en el Piano Roll).
    pub(super) fn boton_vincular_zoom(&mut self, ui: &mut Ui) {
        let on = self.settings.zoom_vinculado;
        let r = ui.add(egui::Button::selectable(on, "Vincular zoom")).on_hover_text("El zoom de la Playlist y el del Piano Roll se mueven juntos");
        if r.clicked() {
            self.settings.zoom_vinculado = !on;
            if !on {
                // al prenderlo, el Piano Roll toma el zoom de la Playlist
                self.roll_zx = (self.pl_bw / 72.0).clamp(0.4, 3.0);
                self.roll_zoom_manual = true;
                self.zoom_prev = (self.pl_bw, self.roll_zx);
            }
            self.save_settings();
        }
    }
}

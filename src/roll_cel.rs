//! Piano Roll en el teléfono: la cuadrícula ocupa casi toda la pantalla; regla de compases arriba,
//! barra de transporte abajo, herramientas en un panel lateral (pestaña en el borde derecho) y un
//! teclado de piano para tocar en vivo con varios dedos.
use super::*;

/// Dibuja un ícono de piano chiquito (para el botón del teclado).
fn icono_piano(p: &egui::Painter, c: Pos2, col: Color32) {
    let r = Rect::from_center_size(c, Vec2::new(18.0, 13.0));
    p.rect_stroke(r, 2, Stroke::new(1.4, col), StrokeKind::Inside);
    for k in 1..4 {
        let x = r.left() + r.width() * k as f32 / 4.0;
        p.vline(x, r.y_range(), Stroke::new(1.0, col));
    }
    for k in [1.0f32, 2.0, 3.0] {
        let x = r.left() + r.width() * k / 4.0;
        p.rect_filled(Rect::from_center_size(Pos2::new(x, r.top() + 3.5), Vec2::new(3.0, 7.0)), 0, col);
    }
}

/// Botón redondo con un dibujo propio y un rótulo chiquito debajo (como en la barra de transporte).
fn boton_redondo(ui: &mut Ui, rotulo: &str, encendido: bool, dibujo: impl FnOnce(&egui::Painter, Pos2, Color32)) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(54.0, 52.0), Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || resp.is_pointer_button_down_on(), 0.1);
    let p = ui.painter();
    let c = Pos2::new(r.center().x, r.top() + 20.0);
    let fondo = if encendido { Color32::from_gray(230) } else { lerp_col(Color32::from_gray(30), Color32::from_gray(48), t) };
    p.circle_filled(c, 17.0, fondo);
    p.circle_stroke(c, 17.0, Stroke::new(1.0, Color32::from_gray(90)));
    let tinta = if encendido { Color32::from_gray(20) } else { Color32::from_gray(230) };
    dibujo(p, c, tinta);
    p.text(Pos2::new(r.center().x, r.bottom() - 6.0), Align2::CENTER_CENTER, rotulo, FontId::proportional(9.5), Color32::from_gray(160));
    resp
}

impl StudioApp {
    /// ¿El Piano Roll está a pantalla completa con el diseño estilo FL Studio? (teléfono y PC)
    pub(super) fn roll_cel(&self) -> bool {
        // la PC tiene su propio diseño (cabecera arriba, barra de herramientas y fuerza abajo)
        self.roll_es_completo() && self.plat.mobile
    }

    /// Barra de transporte de abajo: teclado, grabar, inicio, play, tempo, más y salir.
    pub(super) fn roll_transporte(&mut self, ui: &mut Ui) {
        // PC: Esc sale del Piano Roll (si no hay un menú abierto)
        if !self.plat.mobile && self.roll_menu.is_none() && !ui.ctx().any_popup_open() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.roll_volver();
            return;
        }
        egui::Panel::bottom("roll_transporte").exact_size(60.0).frame(Frame::new().fill(Color32::from_gray(14)).stroke(Stroke::new(1.0, Color32::from_gray(40)))).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(8.0);
                if boton_redondo(ui, "TECLADO", self.roll_teclado, |p, c, col| icono_piano(p, c, col)).clicked() {
                    self.roll_teclado = !self.roll_teclado;
                }
                if boton_redondo(ui, "FUERZA", self.roll_fuerza_cel, |p, c, col| {
                    for (k, h) in [4.0f32, 9.0, 6.0, 11.0].iter().enumerate() {
                        let x = c.x - 6.0 + k as f32 * 4.0;
                        p.vline(x, (c.y + 6.0 - h)..=(c.y + 6.0), Stroke::new(2.0, col));
                    }
                })
                .clicked()
                {
                    self.roll_fuerza_cel = !self.roll_fuerza_cel;
                }
                // dibujar o elegir notas, a la vista (antes estaba solo en el panel de herramientas)
                let elegir = self.roll_modo == 1;
                if boton_redondo(ui, if elegir { "ELEGIR" } else { "DIBUJAR" }, elegir, |p, c, col| {
                    if elegir {
                        // recuadro punteado
                        let r = Rect::from_center_size(c, Vec2::new(13.0, 11.0));
                        for (a, b) in [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())] {
                            for k in 0..3 {
                                let t0 = k as f32 / 3.0;
                                p.line_segment([a + (b - a) * t0, a + (b - a) * (t0 + 0.2)], Stroke::new(1.6, col));
                            }
                        }
                    } else {
                        // lápiz
                        p.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(4.0, -4.0)], Stroke::new(3.0, col));
                        p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-7.0, 7.0), c + Vec2::new(-6.5, 3.5), c + Vec2::new(-3.5, 6.5)], col, Stroke::NONE));
                    }
                })
                .on_hover_text("Dibujar: tocar pone notas · Elegir: arrastra un recuadro para elegir varias")
                .clicked()
                {
                    self.roll_modo = if elegir { 0 } else { 1 };
                    if self.roll_modo == 0 {
                        self.roll_sel.clear();
                    }
                }
                // el centro: grabar, inicio, play, tempo y más
                let ancho_centro = 5.0 * 58.0;
                let libre = ui.available_width() - ancho_centro - 70.0;
                // la barra de la izquierda (teclado, fuerza y dibujar) se descuenta para que el centro quede centrado
                ui.add_space((libre / 2.0 - 84.0).max(4.0));
                let grabando = self.rec_track.is_some() || self.midi_rec;
                if boton_redondo(ui, "GRABAR", grabando, |p, c, _| { p.circle_filled(c, 5.5, RED); }).on_hover_text("Grabar lo que toques en el teclado").clicked() {
                    self.midi_rec = !self.midi_rec;
                    if self.midi_rec && !self.playing() {
                        self.toggle_play();
                    }
                }
                if boton_redondo(ui, "INICIO", false, |p, c, col| {
                    p.vline(c.x - 5.0, (c.y - 5.0)..=(c.y + 5.0), Stroke::new(2.0, col));
                    p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(5.0, -5.5), c + Vec2::new(5.0, 5.5), c + Vec2::new(-3.0, 0.0)], col, Stroke::NONE));
                })
                .clicked()
                {
                    self.play_from = 0;
                    if self.playing() {
                        self.play(0);
                    }
                    self.roll_seguir = Some(0.0);
                }
                let sonando = self.playing();
                if boton_redondo(ui, if sonando { "PAUSA" } else { "PLAY" }, sonando, |p, c, col| {
                    if sonando {
                        p.rect_filled(Rect::from_center_size(c - Vec2::new(3.0, 0.0), Vec2::new(3.0, 11.0)), 1, col);
                        p.rect_filled(Rect::from_center_size(c + Vec2::new(3.0, 0.0), Vec2::new(3.0, 11.0)), 1, col);
                    } else {
                        p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-4.0, -6.5), c + Vec2::new(-4.0, 6.5), c + Vec2::new(6.5, 0.0)], col, Stroke::NONE));
                    }
                })
                .clicked()
                {
                    self.toggle_play();
                }
                // tempo: se cambia arrastrando el número
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    let mut bpm = self.p.bpm;
                    let r = ui.add_sized([54.0, 26.0], egui::DragValue::new(&mut bpm).range(50.0..=200.0).speed(0.25).fixed_decimals(0));
                    if r.changed() {
                        self.p.bpm = bpm.round();
                        self.cambios = true;
                        self.send();
                    }
                    ui.label(RichText::new("BPM").size(9.5).color(Color32::from_gray(160)));
                });
                if boton_redondo(ui, "MÁS", self.roll_panel, |p, c, col| {
                    for k in -1..=1 {
                        p.circle_filled(c + Vec2::new(k as f32 * 5.5, 0.0), 1.8, col);
                    }
                })
                .clicked()
                {
                    self.roll_panel = !self.roll_panel;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(8.0);
                    if boton_redondo(ui, "SALIR", false, |p, c, col| {
                        p.line_segment([c + Vec2::new(-5.0, -5.0), c + Vec2::new(5.0, 5.0)], Stroke::new(2.0, col));
                        p.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(5.0, -5.0)], Stroke::new(2.0, col));
                    })
                    .clicked()
                    {
                        self.roll_volver();
                    }
                    for (m, t) in [(true, "SONG"), (false, "PAT")] {
                        if ui.add(egui::Button::selectable(self.song_mode == m, t)).clicked() {
                            self.set_song_mode(m);
                        }
                    }
                });
            });
        });
    }

    /// Pestaña de medio círculo en el borde derecho que abre y cierra el panel de herramientas.
    pub(super) fn roll_pestana(&mut self, ctx: &egui::Context, borde: Rect) {
        let r = Rect::from_center_size(Pos2::new(borde.right() - 18.0, borde.center().y), Vec2::new(36.0, 74.0));
        let resp = egui::Area::new(egui::Id::new("roll_pestana")).order(egui::Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
            let (rr, resp) = ui.allocate_exact_size(r.size(), Sense::click());
            let p = ui.painter();
            let c = Pos2::new(rr.right(), rr.center().y);
            // medio círculo pegado al borde
            let mut pts = vec![];
            for k in 0..=24 {
                let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / 24.0;
                pts.push(c + Vec2::new(a.cos(), a.sin()) * 36.0);
            }
            p.add(egui::Shape::convex_polygon(pts, Color32::from_gray(232), Stroke::new(1.0, Color32::from_gray(120))));
            let d = if self.roll_panel { 1.0 } else { -1.0 };
            let m = Pos2::new(c.x - 16.0, c.y);
            let s = Stroke::new(2.2, Color32::from_gray(30));
            p.line_segment([m + Vec2::new(-4.0 * d, -9.0), m + Vec2::new(4.0 * d, 0.0)], s);
            p.line_segment([m + Vec2::new(4.0 * d, 0.0), m + Vec2::new(-4.0 * d, 9.0)], s);
            resp
        });
        if resp.inner.clicked() {
            self.roll_panel = !self.roll_panel;
        }
    }

    /// Regla de compases arriba de la cuadrícula (fija al desplazarse): marcas y número de cada compás.
    pub(super) fn roll_regla(&self, painter: &egui::Painter, rect: Rect, vp: Rect, gx: f32, cw: f32, steps: u32) {
        let alto = 24.0;
        // pegada arriba de lo que se ve (el pintor viene recortado a la vista)
        let _ = (rect, vp);
        let vista = painter.clip_rect();
        let banda = Rect::from_min_max(vista.min, Pos2::new(vista.right(), vista.top() + alto));
        painter.rect_filled(banda, 0, Color32::from_gray(16));
        painter.hline(banda.x_range(), banda.bottom() - 0.5, Stroke::new(1.0, Color32::from_gray(60)));
        for s in 0..=steps {
            let x = gx + s as f32 * cw;
            if x < banda.left() + KW - 2.0 || x > banda.right() {
                continue;
            }
            if s % spb() == 0 {
                painter.vline(x, (banda.bottom() - 9.0)..=banda.bottom(), Stroke::new(1.5, Color32::from_gray(170)));
                // número del compás en un circulito
                let c = Pos2::new(x, banda.top() + 9.0);
                painter.circle_filled(c, 8.0, Color32::from_gray(232));
                painter.text(c, Align2::CENTER_CENTER, format!("{}", s / spb() + 1), FontId::proportional(9.5), Color32::from_gray(20));
            } else if s % spt() == 0 {
                painter.vline(x, (banda.bottom() - 6.0)..=banda.bottom(), Stroke::new(1.0, Color32::from_gray(110)));
                // con espacio, el número de cada tiempo (1.2, 1.3…)
                if cw * spt() as f32 >= 46.0 {
                    painter.text(Pos2::new(x + 3.0, banda.top() + 9.0), Align2::LEFT_CENTER, format!("{}.{}", s / spb() + 1, (s % spb()) / spt() + 1), FontId::proportional(9.5), Color32::from_gray(140));
                }
            }
        }
        if let Some(ls) = self.local_step() {
            let x = gx + ls as f32 * cw;
            if x >= banda.left() + KW {
                painter.add(egui::Shape::convex_polygon(vec![Pos2::new(x - 5.0, banda.bottom() - 7.0), Pos2::new(x + 5.0, banda.bottom() - 7.0), Pos2::new(x, banda.bottom())], ACCENT2, Stroke::NONE));
            }
        }
    }

    /// Teclado de piano para tocar en vivo con varios dedos (el mismo piano horizontal de la PC).
    pub(super) fn roll_teclado_vivo(&mut self, ui: &mut Ui, ch: u32) {
        self.piano_horizontal(ui, ch);
    }

    /// Apaga las notas del teclado en vivo (al cerrarlo o salir del Piano Roll).
    pub(super) fn roll_teclado_soltar(&mut self, _ch: u32) {
        self.piano_horizontal_soltar();
    }
}

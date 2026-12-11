//! Piano Roll más fácil de usar:
//! - PC: barra de herramientas ordenada por grupos (canal · dibujar o seleccionar · qué se pone ·
//!   escala · zoom · más), una nota fantasma que muestra dónde va a caer la nota antes de hacer clic,
//!   la fila bajo el cursor iluminada, cursores que dicen qué va a pasar y una línea de ayuda abajo.
use super::*;

/// Fondo de un grupo de controles de la barra.
fn grupo<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().fill(Color32::from_gray(26)).corner_radius(9).inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| ui.horizontal(f).inner).inner
}

/// Rótulo chico de un control.
fn rotulo(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).size(11.5).color(Color32::from_gray(150)));
}

impl StudioApp {
    /// Línea de ayuda de abajo (PC): dice qué hace el clic donde está el cursor.
    pub(super) fn roll_ayuda_barra(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("roll_ayuda").exact_size(24.0).frame(Frame::new().fill(Color32::from_gray(16)).inner_margin(Margin::symmetric(12, 4))).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let t = if self.roll_ayuda.is_empty() { "Clic izquierdo: poner y mover notas · clic derecho: borrar (arrastra para borrar varias) · rueda apretada: elegir notas · Ctrl + rueda: zoom".to_string() } else { self.roll_ayuda.clone() };
                ui.label(RichText::new(t).size(11.5).color(Color32::from_gray(165)));
            });
        });
    }

    /// PC: nota fantasma donde va a caer la nota, fila iluminada, cursor y ayuda según dónde apuntas.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn roll_fantasma(&mut self, ui: &Ui, painter: &egui::Painter, rect: Rect, kx: f32, ch: u32, steps: u32, ns: &[Note], color: Color32) {
        self.roll_ayuda.clear();
        let Some(p) = ui.input(|i| i.pointer.hover_pos()).filter(|p| rect.contains(*p) && ui.clip_rect().contains(*p)) else { return };
        let (cw, rh) = (self.cw(), self.rh());
        let gx = rect.left() + KW;
        if p.x < kx + KW {
            self.roll_ayuda = "Clic en el teclado: escuchar la nota".into();
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            return;
        }
        let fx = (p.x - gx) / cw;
        let m = (HIGH as i32 - ((p.y - rect.top()) / rh).floor() as i32).clamp(LOW as i32, HIGH as i32) as u8;
        if fx < 0.0 || fx >= steps as f32 {
            return;
        }
        // fila bajo el cursor
        let y = rect.top() + (HIGH - m) as f32 * rh;
        painter.rect_filled(Rect::from_min_size(Pos2::new(gx, y), Vec2::new(steps as f32 * cw, rh)), 0, Color32::from_white_alpha(10));
        let arrastrando = self.roll_drag.is_some() || self.roll_marco.is_some() || self.roll_velocity_drag.is_some() || ui.input(|i| i.pointer.any_down());
        let sobre = ns.iter().rposition(|n| n.m == m && fx >= n.s as f32 && fx < (n.s + n.l) as f32);
        match sobre {
            Some(i) => {
                let n = ns[i];
                let borde = fx > (n.s + n.l) as f32 - 0.35;
                ui.ctx().set_cursor_icon(if borde { egui::CursorIcon::ResizeHorizontal } else if arrastrando { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                self.roll_ayuda = if borde {
                    format!("{} · arrastra a los lados para alargar o acortar la nota", nname(n.m))
                } else {
                    format!("{} · fuerza {:.0} % · arrastrar: mover · clic derecho: borrar · rueda apretada: elegirla · doble clic: opciones", nname(n.m), n.v * 100.0)
                };
            }
            None if !arrastrando => {
                // dónde caería la nota (o el acorde) con el imán, la escala y el largo elegidos
                let iman = self.roll_iman.max(1);
                let s = (fx.floor() as u32) / iman * iman;
                let base = if self.scale_snap { self.p.snap_scale(m as i32) } else { m as i32 };
                let largo = self.note_len.min(steps - s).max(1);
                let mut nombres = vec![];
                for d in CHORDS[self.tool].1 {
                    let mm = if self.scale_snap { self.p.snap_scale(base + d) } else { base + d };
                    if !(LOW as i32..=HIGH as i32).contains(&mm) {
                        continue;
                    }
                    let mm = mm as u8;
                    let r = Rect::from_min_size(Pos2::new(gx + s as f32 * cw + 1.0, rect.top() + (HIGH - mm) as f32 * rh + 1.0), Vec2::new(largo as f32 * cw - 2.0, rh - 2.0));
                    painter.rect_filled(r, 2, color.gamma_multiply(0.35));
                    painter.rect_stroke(r, 2, Stroke::new(1.0, color.gamma_multiply(0.9)), StrokeKind::Inside);
                    nombres.push(nname(mm));
                }
                if let Some(primera) = nombres.first() {
                    let r = Rect::from_min_size(Pos2::new(gx + s as f32 * cw + 1.0, rect.top() + (HIGH as i32 - base.clamp(LOW as i32, HIGH as i32)) as f32 * rh), Vec2::new(largo as f32 * cw, rh));
                    if r.width() > 30.0 {
                        painter.text(r.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, primera, FontId::proportional(9.5), Color32::WHITE);
                    }
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                self.roll_ayuda = format!(
                    "Clic: poner {} · arrastrar: ponerla y alargarla · rueda apretada y arrastrar: elegir varias · Ctrl + rueda: zoom",
                    if nombres.len() > 1 { format!("el acorde ({})", nombres.join(" ")) } else { nombres.first().cloned().unwrap_or_default() }
                );
            }
            None => {}
        }
    }
}

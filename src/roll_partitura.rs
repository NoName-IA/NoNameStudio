//! Partitura: las notas del Piano Roll en pentagrama (clave de sol arriba y de fa abajo), con el
//! compás, las barras de compás, las alteraciones y la figura más parecida al largo de cada nota.
//! Es para leer: las notas se siguen editando en el Piano Roll.
use super::*;

/// Separación entre líneas del pentagrama.
const G: f32 = 11.0;

/// (letra 0..6 = Do..Si, alteración: 1 = sostenido, -1 = bemol) de una nota.
fn deletrear(m: u8, bemoles: bool) -> (i32, i32) {
    let pc = m % 12;
    if bemoles {
        match pc {
            0 => (0, 0),
            1 => (1, -1),
            2 => (1, 0),
            3 => (2, -1),
            4 => (2, 0),
            5 => (3, 0),
            6 => (4, -1),
            7 => (4, 0),
            8 => (5, -1),
            9 => (5, 0),
            10 => (6, -1),
            _ => (6, 0),
        }
    } else {
        match pc {
            0 => (0, 0),
            1 => (0, 1),
            2 => (1, 0),
            3 => (1, 1),
            4 => (2, 0),
            5 => (3, 0),
            6 => (3, 1),
            7 => (4, 0),
            8 => (4, 1),
            9 => (5, 0),
            10 => (5, 1),
            _ => (6, 0),
        }
    }
}

/// ¿La tonalidad del proyecto se escribe con bemoles? (Fa, Si♭, Mi♭, La♭, Re♭ mayor y sus menores).
pub(super) fn usa_bemoles(p: &Project) -> bool {
    let menor = SCALES[(p.scale as usize).min(SCALES.len() - 1)].1[3];
    if menor {
        matches!(p.key, 2 | 7 | 0 | 5 | 10 | 3)
    } else {
        matches!(p.key, 5 | 10 | 3 | 8 | 1)
    }
}

/// Figura de un largo en pasos: (cabeza hueca, plica, corchetes, puntillo).
fn figura(l: u32) -> (bool, bool, u8, bool) {
    match l {
        24.. => (true, false, 0, true),
        16..=23 => (true, false, 0, false),
        12..=15 => (true, true, 0, true),
        8..=11 => (true, true, 0, false),
        6..=7 => (false, true, 0, true),
        4..=5 => (false, true, 0, false),
        3 => (false, true, 1, true),
        2 => (false, true, 1, false),
        _ => (false, true, 2, false),
    }
}

/// Clave de sol dibujada con trazos (centrada en la línea del Sol).
fn clave_sol(p: &egui::Painter, x: f32, y_sol: f32, col: Color32) {
    let st = Stroke::new(1.6, col);
    // espiral alrededor de la línea del sol
    let espiral: Vec<Pos2> = (0..=40)
        .map(|i| {
            let t = i as f32 / 40.0;
            let a = std::f32::consts::PI * (0.5 + 3.2 * t);
            let r = G * (0.35 + 0.9 * t);
            Pos2::new(x + a.cos() * r * 0.85, y_sol - a.sin() * r)
        })
        .collect();
    p.add(egui::Shape::line(espiral, st));
    // trazo vertical con el rulo de arriba y la cola de abajo
    p.line_segment([Pos2::new(x + G * 0.3, y_sol - G * 3.4), Pos2::new(x - G * 0.1, y_sol + G * 2.2)], st);
    let rulo: Vec<Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::PI * (i as f32 / 16.0) * 1.3 - 0.3;
            Pos2::new(x + G * 0.3 - a.sin() * G * 0.7, y_sol - G * 3.4 + (1.0 - a.cos()) * G * 0.5)
        })
        .collect();
    p.add(egui::Shape::line(rulo, st));
    p.circle_filled(Pos2::new(x - G * 0.55, y_sol + G * 2.1), 2.4, col);
}

/// Clave de fa: punto en la línea del Fa, arco y dos puntitos.
fn clave_fa(p: &egui::Painter, x: f32, y_fa: f32, col: Color32) {
    p.circle_filled(Pos2::new(x - G * 0.3, y_fa), 3.0, col);
    let arco: Vec<Pos2> = (0..=20)
        .map(|i| {
            let t = i as f32 / 20.0;
            let a = std::f32::consts::PI * (1.0 - 1.4 * t);
            Pos2::new(x + G * 0.3 + a.cos() * G * 0.9, y_fa - a.sin().max(-1.0) * G * 0.8 + t * t * G * 1.6)
        })
        .collect();
    p.add(egui::Shape::line(arco, Stroke::new(2.0, col)));
    p.circle_filled(Pos2::new(x + G * 1.6, y_fa - G * 0.5), 1.6, col);
    p.circle_filled(Pos2::new(x + G * 1.6, y_fa + G * 0.5), 1.6, col);
}

/// Sostenido (♯) o bemol (♭) dibujado con trazos, centrado en `c`.
fn alteracion(p: &egui::Painter, c: Pos2, sostenido: bool, col: Color32) {
    let st = Stroke::new(1.2, col);
    if sostenido {
        for dx in [-1.8f32, 1.8] {
            p.line_segment([c + Vec2::new(dx, -G * 0.9), c + Vec2::new(dx, G * 0.9)], st);
        }
        for dy in [-G * 0.3, G * 0.3] {
            p.line_segment([c + Vec2::new(-4.0, dy + 1.2), c + Vec2::new(4.0, dy - 1.2)], Stroke::new(2.0, col));
        }
    } else {
        p.line_segment([c + Vec2::new(-2.5, -G * 1.2), c + Vec2::new(-2.5, G * 0.45)], st);
        let panza: Vec<Pos2> = (0..=12)
            .map(|i| {
                let t = i as f32 / 12.0;
                // panza: sale del palo, se abre a la derecha y vuelve abajo
                c + Vec2::new(-2.5 + (std::f32::consts::PI * t).sin() * 5.5, -G * 0.2 + t * G * 0.65 - (std::f32::consts::PI * t).sin() * 1.5)
            })
            .collect();
        p.add(egui::Shape::line(panza, Stroke::new(1.5, col)));
    }
}

impl StudioApp {
    /// Dibuja la partitura del canal `ch` del patrón elegido.
    pub(super) fn roll_partitura_ver(&mut self, ui: &mut Ui, ch: u32) {
        let pat = self.cur_pat().clone();
        let steps = pat.len_steps();
        let notas = pat.notes.get(&ch).cloned().unwrap_or_default();
        let bemoles = usa_bemoles(&self.p);
        let paso = (14.0 * self.roll_zx.clamp(0.6, 3.0)).max(9.0);
        let margen = 104.0;
        let ancho = margen + steps as f32 * paso + 40.0;
        let alto: f32 = 360.0;
        egui::ScrollArea::both().id_salt(("partitura", pat.id)).auto_shrink([false, false]).show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ancho.max(ui.available_width()), alto.max(ui.available_height())), Sense::hover());
            let p = ui.painter_at(rect);
            // papel
            p.rect_filled(rect, 0, Color32::from_gray(236));
            let tinta = Color32::from_gray(25);
            let gris = Color32::from_gray(120);
            let arriba = rect.top() + (rect.height() - 15.0 * G).max(80.0) / 2.0;
            // líneas: sol (Mi4 abajo) y fa (Sol2 abajo)
            let base_sol = arriba + 4.0 * G;
            let base_fa = base_sol + 9.0 * G;
            let x0 = rect.left() + 18.0;
            let x1 = rect.left() + ancho - 20.0;
            for k in 0..5 {
                p.hline(x0..=x1, base_sol - k as f32 * G, Stroke::new(1.0, gris));
                p.hline(x0..=x1, base_fa - k as f32 * G, Stroke::new(1.0, gris));
            }
            // llave y barra de inicio
            p.vline(x0, (base_sol - 4.0 * G)..=base_fa, Stroke::new(1.5, tinta));
            clave_sol(&p, x0 + 20.0, base_sol - G, tinta);
            clave_fa(&p, x0 + 18.0, base_fa - 3.0 * G, tinta);
            // compás (4/4, 3/4…)
            let (num, den) = self.p.compas;
            for base in [base_sol, base_fa] {
                p.text(Pos2::new(x0 + 62.0, base - 3.0 * G), Align2::CENTER_CENTER, num.to_string(), FontId::proportional(21.0), tinta);
                p.text(Pos2::new(x0 + 62.0, base - G), Align2::CENTER_CENTER, den.to_string(), FontId::proportional(21.0), tinta);
            }
            let xs = |s: u32| rect.left() + margen + s as f32 * paso;
            // barras de compás y su número
            let cb = spb();
            for b in 0..=(steps / cb) {
                let x = xs(b * cb) - 2.0;
                let grosor = if b * cb == steps { 2.5 } else { 1.0 };
                p.vline(x, (base_sol - 4.0 * G)..=base_fa, Stroke::new(grosor, tinta));
                if b * cb < steps {
                    p.text(Pos2::new(x + 3.0, base_sol - 4.0 * G - 9.0), Align2::LEFT_CENTER, format!("{}", b + 1), FontId::proportional(10.0), gris);
                }
            }
            // nota → altura (en medias líneas desde la línea de abajo de su pentagrama)
            let pos = |m: u8| -> (f32, bool, i32) {
                let (letra, alt) = deletrear(m, bemoles);
                let oct = m as i32 / 12 - 1;
                let d = oct * 7 + letra;
                let sol = m >= 60;
                let (d0, base) = if sol { (4 * 7 + 2, base_sol) } else { (2 * 7 + 4, base_fa) };
                (base - (d - d0) as f32 * G / 2.0, sol, alt)
            };
            let sel = self.roll_sel.clone();
            for (i, n) in notas.iter().enumerate() {
                let (y, sol, alt) = pos(n.m);
                let x = xs(n.s) + 12.0;
                let base = if sol { base_sol } else { base_fa };
                let elegida = sel.contains(&i);
                let col = if elegida { ACCENT } else { tinta };
                // líneas adicionales
                let mut yl = base + G;
                while yl <= y + 0.1 {
                    p.hline((x - 8.0)..=(x + 8.0), yl, Stroke::new(1.0, gris));
                    yl += G;
                }
                let mut yl = base - 5.0 * G;
                while yl >= y - 0.1 {
                    p.hline((x - 8.0)..=(x + 8.0), yl, Stroke::new(1.0, gris));
                    yl -= G;
                }
                let (hueca, plica, corchetes, puntillo) = figura(n.l);
                // cabeza ovalada inclinada
                let cabeza: Vec<Pos2> = (0..24)
                    .map(|k| {
                        let a = k as f32 / 24.0 * std::f32::consts::TAU;
                        let (cx, cy) = (a.cos() * 5.6, a.sin() * 3.9);
                        let r = -0.35f32;
                        Pos2::new(x + cx * r.cos() - cy * r.sin(), y + cx * r.sin() + cy * r.cos())
                    })
                    .collect();
                if hueca {
                    p.add(egui::Shape::closed_line(cabeza, Stroke::new(1.6, col)));
                } else {
                    p.add(egui::Shape::convex_polygon(cabeza, col, Stroke::NONE));
                }
                if alt != 0 {
                    alteracion(&p, Pos2::new(x - 13.0, y), alt > 0, col);
                }
                if puntillo {
                    p.circle_filled(Pos2::new(x + 9.0, y - 1.5), 1.7, col);
                }
                if plica {
                    // plica arriba si la nota está debajo de la línea del medio
                    let arriba = y > base - 2.0 * G;
                    let (xp, y_fin) = if arriba { (x + 5.2, y - 3.4 * G) } else { (x - 5.2, y + 3.4 * G) };
                    p.vline(xp, if arriba { y_fin..=y } else { y..=y_fin }, Stroke::new(1.3, col));
                    for c in 0..corchetes {
                        let yc = if arriba { y_fin + c as f32 * 5.0 } else { y_fin - c as f32 * 5.0 };
                        let fin = Pos2::new(xp + 6.0, if arriba { yc + 9.0 } else { yc - 9.0 });
                        p.add(egui::Shape::line(vec![Pos2::new(xp, yc), Pos2::new(xp + 5.0, (yc + fin.y) / 2.0), fin], Stroke::new(1.6, col)));
                    }
                }
            }
            // cabezal mientras suena
            if let Some(s) = self.local_step() {
                let x = rect.left() + margen + s as f32 * paso;
                p.vline(x, (base_sol - 5.0 * G)..=(base_fa + G), Stroke::new(2.0, ACCENT));
                ui.ctx().request_repaint();
            }
            if notas.is_empty() {
                p.text(Pos2::new(rect.left() + margen + 20.0, base_sol + 2.5 * G), Align2::LEFT_CENTER, "Este instrumento todavía no tiene notas en el patrón.", FontId::proportional(13.0), gris);
            }
        });
    }

    /// Botón para ver las notas en partitura o volver a la cuadrícula.
    pub(super) fn boton_partitura(&mut self, ui: &mut Ui, ancho: f32, alto: f32) {
        let on = self.roll_partitura;
        if ui
            .add(egui::Button::selectable(on, if on { "Volver a la cuadrícula" } else { "Ver en partitura" }).min_size(Vec2::new(ancho, alto)))
            .on_hover_text("Muestra las notas de este instrumento en pentagrama, para leerlas o tocarlas")
            .clicked()
        {
            self.roll_partitura = !on;
        }
    }
}

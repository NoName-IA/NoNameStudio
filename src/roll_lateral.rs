//! Piano Roll en la PC, al estilo del editor MIDI de BandLab: panel lateral con la herramienta,
//! las notas nuevas, acciones sobre las notas elegidas (o todas), la escala y más; y en la cabecera
//! las pestañas de las vistas (F5…F8) y el zoom.
use super::*;

/// Título de una sección del panel lateral.
fn seccion(ui: &mut Ui, t: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(t).size(10.5).strong().color(Color32::from_gray(130)));
    ui.add_space(3.0);
}

/// Botón del panel lateral.
fn boton_lateral(ui: &mut Ui, t: &str, ancho: f32, ayuda: &str) -> bool {
    ui.add(egui::Button::new(t).min_size(Vec2::new(ancho, 28.0)).corner_radius(8)).on_hover_text(ayuda).clicked()
}

fn rotulo(t: &str) -> RichText {
    RichText::new(t).color(Color32::from_gray(170))
}

impl StudioApp {
    /// Notas a las que se aplican las acciones del panel: las elegidas o, si no hay, todas.
    fn roll_objetivo(&self, ch: u32) -> (Vec<usize>, bool) {
        let elegidas = self.roll_sel_validos(ch);
        if !elegidas.is_empty() {
            return (elegidas, true);
        }
        let n = self.p.pattern(self.sel_pat).and_then(|p| p.notes.get(&ch)).map(|v| v.len()).unwrap_or(0);
        ((0..n).collect(), false)
    }

    /// Cambia las notas objetivo (con deshacer); `f` recibe la nota y el largo del patrón en pasos.
    fn roll_editar(&mut self, ch: u32, f: impl Fn(&mut Note, u32)) {
        let (idx, _) = self.roll_objetivo(ch);
        if idx.is_empty() {
            return;
        }
        self.snap();
        let pid = self.sel_pat;
        if let Some(p) = self.p.pattern_mut(pid) {
            let largo = p.len_steps();
            if let Some(ns) = p.notes.get_mut(&ch) {
                for &i in &idx {
                    if let Some(n) = ns.get_mut(i) {
                        f(n, largo);
                        n.s = n.s.min(largo - 1);
                        n.l = n.l.clamp(1, largo - n.s);
                    }
                }
            }
        }
        self.send();
    }

    /// Panel lateral del Piano Roll en la PC. Al abrirlo o plegarlo se desliza como si cayera:
    /// acelera, golpea el tope, rebota un poco y se asienta (movimiento::caer).
    pub(super) fn roll_lateral(&mut self, ui: &mut Ui, ch: u32) {
        let ancho = 232.0;
        let (plegado, abierto) = (34.0, ancho + 26.0);
        let w = movimiento::caer(ui.ctx(), egui::Id::new("roll_lateral_ancho"), if self.roll_lateral { abierto } else { plegado });
        if !self.roll_lateral && w <= plegado + 0.5 {
            // plegado: una franja angosta con el botón para abrirlo
            egui::Panel::left("roll_lateral_plegado").exact_size(plegado).resizable(false).frame(Frame::new().fill(PANEL2).inner_margin(Margin::same(4))).show(ui, |ui| {
                ui.add_space(6.0);
                if ui.add(egui::Button::new("»").min_size(Vec2::new(26.0, 28.0))).on_hover_text("Mostrar las herramientas").clicked() {
                    self.roll_lateral = true;
                }
            });
            return;
        }
        // mientras se desliza el contenido mantiene su ancho y el panel lo recorta
        egui::Panel::left("roll_lateral")
            .exact_size(w.max(plegado))
            .resizable(false)
            .frame(Frame::new().fill(PANEL2).inner_margin(Margin::symmetric(12, 8)).stroke(Stroke::new(1.0, Color32::from_gray(34))))
            .show(ui, |ui| {
                let quieto = (w - abierto).abs() < 0.5;
                ui.add_enabled_ui(quieto || self.roll_lateral, |ui| {
                    egui::ScrollArea::vertical().id_salt("roll_lateral_scroll").show(ui, |ui| {
                        ui.set_width(ancho);
                        self.roll_lateral_contenido(ui, ch, ancho);
                    });
                });
            });
    }

    fn roll_lateral_contenido(&mut self, ui: &mut Ui, ch: u32, ancho: f32) {
        // ---- instrumento y plegar
        ui.horizontal(|ui| {
            let melodic = self.melodic();
            let chn = self.p.channel(ch).map(|c| c.name.clone()).unwrap_or_default();
            let mut sel = self.sel_ch;
            egui::ComboBox::from_id_salt("rollch_lat").width(ancho - 44.0).selected_text(RichText::new(chn).strong()).show_ui(ui, |ui| {
                for (id, n) in &melodic {
                    ui.selectable_value(&mut sel, *id, n);
                }
            });
            if sel != self.sel_ch {
                self.sel_ch = sel;
                self.roll_center = true;
                self.roll_sel.clear();
            }
            if ui.add(egui::Button::new("«").min_size(Vec2::new(28.0, 26.0))).on_hover_text("Plegar las herramientas").clicked() {
                self.roll_lateral = false;
            }
        });
        // ---- notas nuevas
        seccion(ui, "NOTAS NUEVAS");
        egui::Grid::new("roll_nuevas").num_columns(2).spacing(Vec2::new(8.0, 6.0)).show(ui, |ui| {
            ui.label(rotulo("Poner"));
            egui::ComboBox::from_id_salt("tool_lat").width(150.0).selected_text(CHORDS[self.tool].0).show_ui(ui, |ui| {
                for (i, (n, _)) in CHORDS.iter().enumerate() {
                    ui.selectable_value(&mut self.tool, i, *n);
                }
            });
            ui.end_row();
            ui.label(rotulo("Largo"));
            let lens = [(1, "1/16"), (2, "1/8"), (4, "1/4"), (8, "1/2"), (16, "1 compás")];
            let cur = lens.iter().find(|l| l.0 == self.note_len).map(|l| l.1).unwrap_or("…");
            egui::ComboBox::from_id_salt("len_lat").width(150.0).selected_text(cur).show_ui(ui, |ui| {
                for (v, n) in lens {
                    ui.selectable_value(&mut self.note_len, v, n);
                }
            });
            ui.end_row();
            ui.label(rotulo("Rejilla")).on_hover_text("Las notas se ponen, se mueven y se alargan de a este tamaño");
            let im = roll_extra::IMANES.iter().find(|x| x.0 == self.roll_iman).map(|x| x.1).unwrap_or("1/16");
            egui::ComboBox::from_id_salt("iman_lat").width(150.0).selected_text(im).show_ui(ui, |ui| {
                for (v, n) in roll_extra::IMANES {
                    ui.selectable_value(&mut self.roll_iman, v, n);
                }
            });
            ui.end_row();
            ui.label(rotulo("Fuerza"));
            ui.horizontal(|ui| {
                ui.spacing_mut().slider_width = 100.0;
                ui.add(egui::Slider::new(&mut self.note_vel, 0.1..=1.0).show_value(false));
                ui.label(RichText::new(format!("{:.0} %", self.note_vel * 100.0)).monospace().size(11.0));
            });
            ui.end_row();
        });
        ui.add_space(4.0);
        ui.checkbox(&mut self.roll_escuchar, "Escuchar al poner o mover notas");
        // ---- notas elegidas (o todas)
        let (idx, elegidas) = self.roll_objetivo(ch);
        seccion(ui, if elegidas { "NOTAS ELEGIDAS" } else { "TODAS LAS NOTAS" });
        let aviso = if elegidas {
            format!("{} notas elegidas", idx.len())
        } else if idx.is_empty() {
            "Todavía no hay notas".to_string()
        } else {
            format!("{} notas · para elegir algunas, arrastra con la rueda del mouse apretada", idx.len())
        };
        ui.label(RichText::new(aviso).size(11.0).color(DIM));
        ui.add_space(2.0);
        let ns = self.p.pattern(self.sel_pat).and_then(|p| p.notes.get(&ch)).cloned().unwrap_or_default();
        ui.add_enabled_ui(!idx.is_empty(), |ui| {
            // fuerza (promedio de las notas)
            let prom = if idx.is_empty() { 0.8 } else { idx.iter().filter_map(|&i| ns.get(i)).map(|n| n.v).sum::<f32>() / idx.len() as f32 };
            let mut v = prom;
            ui.horizontal(|ui| {
                ui.label(rotulo("Fuerza"));
                ui.spacing_mut().slider_width = 100.0;
                let r = ui.add(egui::Slider::new(&mut v, 0.05..=1.0).show_value(false));
                if r.drag_started() {
                    self.snap();
                }
                if r.changed() {
                    let d = v - prom;
                    let pid = self.sel_pat;
                    if let Some(ns) = self.p.pattern_mut(pid).and_then(|p| p.notes.get_mut(&ch)) {
                        for &i in &idx {
                            if let Some(n) = ns.get_mut(i) {
                                n.v = (n.v + d).clamp(0.05, 1.0);
                            }
                        }
                    }
                    self.send();
                }
                ui.label(RichText::new(format!("{:.0} %", v * 100.0)).monospace().size(11.0));
            });
            let mitad = (ancho - 6.0) / 2.0;
            ui.horizontal(|ui| {
                if boton_lateral(ui, "Aleatorizar", mitad, "Cada nota con una fuerza un poco distinta (suena más humano)") {
                    let seed = now_secs() as u32;
                    self.roll_editar(ch, move |n, _| {
                        let r = (crate::dsp::hash(seed, n.s * 131 + n.m as u32) >> 8) as f32 / (1u32 << 24) as f32;
                        n.v = (n.v * (0.8 + r * 0.4)).clamp(0.05, 1.0);
                    });
                }
                if boton_lateral(ui, "Humanizar", mitad, "Corre un poco el tiempo y la fuerza de cada nota") {
                    let seed = now_secs() as u32;
                    self.roll_editar(ch, move |n, _| {
                        let r1 = (crate::dsp::hash(seed, n.s * 7 + n.m as u32) >> 8) as f32 / (1u32 << 24) as f32;
                        let r2 = (crate::dsp::hash(seed ^ 0x5bd1, n.s * 7 + n.m as u32) >> 8) as f32 / (1u32 << 24) as f32;
                        n.o = (r1 * 0.14).min(0.99);
                        n.v = (n.v * (0.88 + r2 * 0.24)).clamp(0.05, 1.0);
                    });
                }
            });
            ui.horizontal(|ui| {
                if boton_lateral(ui, "Legato", mitad, "Cada nota llega hasta la siguiente") {
                    let mut inicios: Vec<u32> = idx.iter().filter_map(|&i| ns.get(i)).map(|n| n.s).collect();
                    inicios.sort();
                    inicios.dedup();
                    self.roll_editar(ch, move |n, largo| {
                        let sig = inicios.iter().copied().find(|s| *s > n.s).unwrap_or(largo);
                        n.l = sig - n.s;
                    });
                }
                if boton_lateral(ui, "Cuantizar", mitad, "Lleva cada nota a la rejilla elegida") {
                    let iman = self.roll_iman.max(1);
                    self.roll_editar(ch, move |n, _| {
                        let t = n.s as f32 + n.o;
                        n.s = ((t / iman as f32).round() as u32) * iman;
                        n.o = 0.0;
                    });
                }
            });
            ui.add_space(2.0);
            ui.label(rotulo("Transponer"));
            ui.horizontal(|ui| {
                let cuarto = (ancho - 18.0) / 4.0;
                for (t, d) in [("−12", -12i32), ("−1", -1), ("+1", 1), ("+12", 12)] {
                    if ui.add(egui::Button::new(t).min_size(Vec2::new(cuarto, 26.0)).corner_radius(7)).on_hover_text(if d.abs() == 12 { "Una octava" } else { "Un semitono" }).clicked() {
                        self.roll_editar(ch, move |n, _| n.m = (n.m as i32 + d).clamp(LOW as i32, HIGH as i32) as u8);
                    }
                }
            });
            if boton_lateral(ui, "Llevar a la escala", ancho, "Las notas fuera de la escala pasan a la más cercana") {
                let p = self.p.clone();
                self.roll_editar(ch, move |n, _| n.m = p.snap_scale(n.m as i32).clamp(LOW as i32, HIGH as i32) as u8);
            }
        });
        // ---- escala
        seccion(ui, "ESCALA");
        ui.horizontal(|ui| {
            let (mut k, mut s) = (self.p.key, self.p.scale);
            egui::ComboBox::from_id_salt("key_lat").width(56.0).selected_text(KEY_NAMES[(k % 12) as usize]).show_ui(ui, |ui| {
                for (i, n) in KEY_NAMES.iter().enumerate() {
                    ui.selectable_value(&mut k, i as u8, *n);
                }
            });
            egui::ComboBox::from_id_salt("scale_lat").width(ancho - 74.0).selected_text(SCALES[(s as usize).min(SCALES.len() - 1)].0).show_ui(ui, |ui| {
                for (i, (n, _)) in SCALES.iter().enumerate() {
                    ui.selectable_value(&mut s, i as u8, *n);
                }
            });
            if (k, s) != (self.p.key, self.p.scale) {
                self.snap();
                self.p.key = k;
                self.p.scale = s;
                self.send();
            }
        });
        ui.add_space(4.0);
        ui.checkbox(&mut self.scale_snap, "Notas nuevas solo de la escala").on_hover_text("Las filas claras son las notas de la escala");
        if boton_lateral(ui, "Adivinar la escala", ancho, "Elige la tonalidad y la escala que mejor calzan con las notas") {
            self.adivinar_escala();
        }
        // ---- más
        seccion(ui, "MÁS");
        ui.horizontal_wrapped(|ui| {
            self.roll_tools(ui, ch);
        });
        ui.add_space(4.0);
        // «Grabar MIDI», el teclado de la PC, el piano horizontal y las teclas inteligentes están
        // arriba, en la cabecera del Piano Roll
        self.boton_partitura(ui, ancho, 28.0);
        if ui.add(egui::Button::new(RichText::new("Vaciar el patrón").color(RED)).min_size(Vec2::new(ancho, 28.0))).on_hover_text("Borra todas las notas de este instrumento (se puede deshacer)").clicked() {
            self.snap();
            let pid = self.sel_pat;
            if let Some(p) = self.p.pattern_mut(pid) {
                p.notes.insert(ch, vec![]);
            }
            self.roll_sel.clear();
            self.send();
        }
    }

    /// Zoom en la cabecera del Piano Roll a pantalla completa (PC); las pestañas de las vistas van en
    /// su franja de siempre, arriba de todo.
    pub(super) fn roll_cabecera_extra(&mut self, ui: &mut Ui) {
        // tocar: grabar, teclado de la PC, piano horizontal y teclas inteligentes
        Frame::new().fill(Color32::from_gray(24)).corner_radius(10).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Tocar").size(11.5).color(Color32::from_gray(150)));
                let mr = self.midi_rec;
                let ayuda = if self.settings.piano_casilla {
                    "Con el patrón sonando, lo que toques se escribe aquí. Con «Sonidos de piano» activada, la pista pasa a sonar con ese piano"
                } else {
                    "Con el patrón sonando, lo que toques (teclado MIDI, de la PC o el piano) se escribe aquí"
                };
                if ui.add(egui::Button::selectable(mr, if mr { "Grabando MIDI" } else { "Grabar MIDI" })).on_hover_text(ayuda).clicked() {
                    self.grabar_midi_alternar();
                }
                self.teclado_pc_boton(ui, 0.0);
                let ti = self.wins.contains(&Win::Teclas);
                if ui.add(egui::Button::selectable(ti, "Teclas inteligentes")).on_hover_text("Toca notas de la escala y acordes con el teclado de la PC").clicked() {
                    if ti {
                        self.wins.retain(|w| *w != Win::Teclas);
                    } else {
                        self.open_win(Win::Teclas);
                    }
                }
            });
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            Frame::new().fill(Color32::from_gray(24)).corner_radius(10).inner_margin(Margin::symmetric(8, 3)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.small_button("+").on_hover_text("Filas más altas: más fácil de apuntar").clicked() {
                        self.roll_zy = (self.roll_zy * 1.2).min(2.5);
                    }
                    if ui.small_button("−").on_hover_text("Filas más bajas: se ven más notas").clicked() {
                        self.roll_zy = (self.roll_zy / 1.2).max(0.6);
                    }
                    ui.label(RichText::new("Alto").size(11.5).color(Color32::from_gray(150)));
                    ui.add_space(10.0);
                    if ui.add(egui::Button::selectable(!self.roll_zoom_manual, "Todo")).on_hover_text("Que entre todo el patrón a lo ancho").clicked() {
                        self.roll_zoom_manual = false;
                    }
                    if ui.small_button("+").on_hover_text("Acercar (Ctrl + rueda)").clicked() {
                        self.roll_zx = (self.roll_zx * 1.25).min(3.0);
                        self.roll_zoom_manual = true;
                        self.zoom_toque = true;
                    }
                    if ui.small_button("−").on_hover_text("Alejar (Ctrl + rueda)").clicked() {
                        self.roll_zx = (self.roll_zx / 1.25).max(0.4);
                        self.roll_zoom_manual = true;
                        self.zoom_toque = true;
                    }
                    ui.label(RichText::new("Zoom").size(11.5).color(Color32::from_gray(150)));
                    ui.add_space(6.0);
                    self.boton_vincular_zoom(ui);
                });
            });
        });
    }
}

//! Laboratorio de sonido (F6): armar un instrumento uniendo módulos con cables.
//!
//! Arriba, el instrumento que se edita (cada uno es un canal «Laboratorio» del Channel Rack), su
//! nombre y cómo suena (forma de la nota y onda). A la izquierda, los módulos para agregar y los
//! sonidos de fábrica. En el medio, el lienzo: cada módulo es una caja con sus perillas, entradas a
//! la izquierda y salidas a la derecha; se arrastra la salida de uno hasta la entrada de otro para
//! unirlos. Abajo, un teclado para probarlo. El sonido lo hace `crate::modular` en el motor.
use super::*;
use crate::modular::{self, Parche, Perilla, TipoMod};

const LIENZO: Color32 = Color32::from_gray(12);
const CAJA: Color32 = Color32::from_gray(22);
const BORDE: Color32 = Color32::from_gray(44);
const ANCHO_MOD: f32 = 188.0;
const CABEZA: f32 = 26.0;
const FILA_PUERTO: f32 = 19.0;
const PERILLA_W: f32 = 58.0;
const PERILLA_H: f32 = 66.0;

#[derive(Default)]
pub(super) struct Laboratorio {
    pub abierto: bool,
    /// canal «Laboratorio» que se está editando
    pub canal: Option<u32>,
    /// desplazamiento del lienzo
    vista: Vec2,
    /// cable que se está tirando desde una salida (módulo, salida)
    tirando: Option<(u32, u8)>,
    /// notas que suenan desde el teclado de la pantalla o de la PC
    sonando: Vec<u8>,
    tecla_raton: Option<u8>,
    octava: i32,
    /// forma de la nota y onda dibujadas (con la huella del parche del que salieron)
    muestra: Option<(u64, Vec<f32>, Vec<f32>)>,
    elegido: Option<u32>,
}

fn c32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn huella(p: &Parche) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_vec(&(&p.modulos, &p.cables)).unwrap_or_default().hash(&mut h);
    h.finish()
}

/// Tamaño de la caja de un módulo.
fn tam_modulo(t: TipoMod) -> Vec2 {
    let puertos = t.entradas().len().max(t.salidas().len()) as f32;
    let filas = t.perillas().len().div_ceil(3) as f32;
    Vec2::new(ANCHO_MOD, CABEZA + puertos * FILA_PUERTO + filas * PERILLA_H + 8.0)
}

fn pos_entrada(r: Rect, i: usize) -> Pos2 {
    Pos2::new(r.left(), r.top() + CABEZA + FILA_PUERTO * (i as f32 + 0.5))
}
fn pos_salida(r: Rect, i: usize) -> Pos2 {
    Pos2::new(r.right(), r.top() + CABEZA + FILA_PUERTO * (i as f32 + 0.5))
}

fn norm(p: &Perilla, v: f32) -> f32 {
    if p.log {
        ((v / p.min).ln() / (p.max / p.min).ln()).clamp(0.0, 1.0)
    } else {
        ((v - p.min) / (p.max - p.min)).clamp(0.0, 1.0)
    }
}
fn desnorm(p: &Perilla, u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let v = if p.log { p.min * (p.max / p.min).powf(u) } else { p.min + (p.max - p.min) * u };
    if p.entero { v.round() } else { v }
}

fn texto_valor(p: &Perilla, v: f32) -> String {
    if !p.opciones.is_empty() {
        return p.opciones.get(v.round() as usize).unwrap_or(&"").to_string();
    }
    if p.entero {
        return if v > 0.0 { format!("+{}", v as i32) } else { format!("{}", v as i32) };
    }
    match p.unidad {
        "Hz" if v >= 1000.0 => format!("{:.1} kHz", v / 1000.0),
        "Hz" if v < 10.0 => format!("{v:.2} Hz"),
        "Hz" => format!("{v:.0} Hz"),
        "s" if v < 1.0 => format!("{:.0} ms", v * 1000.0),
        "s" => format!("{v:.2} s"),
        "ct" => format!("{v:+.0} ct"),
        _ if p.max <= 1.0 && p.min >= 0.0 => format!("{:.0} %", v * 100.0),
        _ => format!("{v:.2}"),
    }
}

/// Perilla dibujada en `r`: arrastrar para mover, doble clic para volver al valor de fábrica; las de
/// opciones (onda, tipo) cambian con un clic.
fn perilla_lab(ui: &mut Ui, r: Rect, id: egui::Id, v: &mut f32, p: &Perilla, color: Color32) -> Response {
    let mut resp = ui.interact(r, id, Sense::click_and_drag());
    let opciones = !p.opciones.is_empty();
    if resp.dragged() {
        let d = resp.drag_delta();
        let paso = (d.x - d.y) / 150.0;
        if p.entero {
            // los valores enteros se mueven de a uno: se junta el arrastre hasta completar un paso
            let acum = ui.data_mut(|m| {
                let a = m.get_temp_mut_or(id.with("acum"), 0.0f32);
                *a += paso * (p.max - p.min).max(1.0) * if opciones { 0.6 } else { 1.0 };
                let pasos = a.trunc();
                *a -= pasos;
                pasos
            });
            if acum != 0.0 {
                let nv = (*v + acum).clamp(p.min, p.max);
                if nv != *v {
                    *v = nv;
                    resp.mark_changed();
                }
            }
        } else {
            let nv = desnorm(p, norm(p, *v) + paso);
            if nv != *v {
                *v = nv;
                resp.mark_changed();
            }
        }
    }
    if opciones && resp.clicked() {
        *v = if *v + 1.0 > p.max { p.min } else { *v + 1.0 };
        resp.mark_changed();
    } else if resp.double_clicked() {
        *v = p.def;
        resp.mark_changed();
    }
    let pt = ui.painter();
    pt.text(Pos2::new(r.center().x, r.top() + 6.0), Align2::CENTER_CENTER, p.nombre, FontId::proportional(9.5), DIM);
    let c = Pos2::new(r.center().x, r.top() + 27.0);
    let rad = 13.0;
    pt.circle_filled(c, rad, Color32::from_gray(14));
    let a0 = std::f32::consts::PI * 0.75;
    let span = std::f32::consts::PI * 1.5;
    let u = norm(p, *v);
    let arco = |de: f32, a: f32, col: Color32, w: f32| {
        let n = 20;
        let pts: Vec<Pos2> = (0..=n).map(|i| {
            let ang = de + (a - de) * i as f32 / n as f32;
            c + Vec2::new(ang.cos(), ang.sin()) * (rad - 1.5)
        }).collect();
        pt.add(egui::Shape::line(pts, Stroke::new(w, col)));
    };
    arco(a0, a0 + span, Color32::from_gray(40), 3.0);
    let cero = if p.min < 0.0 && p.max > 0.0 { norm(p, 0.0) } else { 0.0 };
    let (fa, fb) = if u >= cero { (cero, u) } else { (u, cero) };
    if fb - fa > 0.003 {
        arco(a0 + span * fa, a0 + span * fb, color, 3.0);
    }
    let ang = a0 + span * u;
    pt.line_segment([c, c + Vec2::new(ang.cos(), ang.sin()) * (rad - 4.0)], Stroke::new(2.0, Color32::WHITE));
    let caliente = resp.hovered() || resp.dragged();
    pt.text(Pos2::new(r.center().x, r.bottom() - 7.0), Align2::CENTER_CENTER, texto_valor(p, *v), FontId::proportional(9.5), if caliente { Color32::WHITE } else { ACCENT2 });
    let ayuda = if opciones { format!("{} — clic para cambiar", p.nombre) } else { format!("{} — arrastra para ajustar, doble clic para volver al valor de fábrica", p.nombre) };
    resp.on_hover_text(ayuda)
}

/// Curva de un cable (de una salida a una entrada).
fn cable(pt: &egui::Painter, a: Pos2, b: Pos2, col: Color32, ancho: f32) {
    let dx = ((b.x - a.x).abs() * 0.5).max(50.0);
    let caida = ((b - a).length() * 0.12).min(40.0);
    let pts = [a, Pos2::new(a.x + dx, a.y + caida), Pos2::new(b.x - dx, b.y + caida), b];
    pt.add(egui::epaint::CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(ancho + 2.5, Color32::from_black_alpha(140))));
    pt.add(egui::epaint::CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, Stroke::new(ancho, col)));
}

impl StudioApp {
    pub(super) fn alternar_lab(&mut self) {
        if !self.lab.abierto && self.mix.abierto {
            self.alternar_mix();
        }
        if !self.lab.abierto && self.video.abierto {
            self.alternar_video();
        }
        self.lab.abierto = !self.lab.abierto;
        if self.lab.abierto {
            if self.lab.octava == 0 {
                self.lab.octava = 4;
            }
            // edita el canal elegido si es del Laboratorio; si no, el primero que haya
            let elegido = self.p.channel(self.sel_ch).filter(|c| c.inst == Inst::Lab).map(|c| c.id);
            let vale = self.lab.canal.is_some_and(|id| self.p.channel(id).is_some_and(|c| c.inst == Inst::Lab));
            if let Some(id) = elegido {
                self.lab.canal = Some(id);
            } else if !vale {
                self.lab.canal = self.p.channels.iter().find(|c| c.inst == Inst::Lab).map(|c| c.id);
            }
            if let Some(id) = self.lab.canal {
                self.sel_ch = id;
            }
            self.msg = "Laboratorio de sonido: arrastra de una salida a una entrada para unir módulos · F6 vuelve al estudio.".into();
        } else {
            self.lab_silencio();
        }
    }

    /// Abre el Laboratorio con ese canal.
    pub(super) fn abrir_lab(&mut self, id: u32) {
        self.sel_ch = id;
        self.lab.canal = Some(id);
        if !self.lab.abierto {
            self.alternar_lab();
        }
    }

    /// Canal nuevo del Laboratorio (con el sonido de fábrica `sonido`), elegido para editar.
    fn lab_nuevo(&mut self, sonido: usize) {
        self.snap();
        let id = self.p.channels.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        let mut c = Channel::new(id, Inst::Lab);
        c.lab = Parche::fabrica(sonido);
        let n = self.p.channels.iter().filter(|c| c.inst == Inst::Lab).count();
        c.name = if n == 0 { "Laboratorio".into() } else { format!("Laboratorio {}", n + 1) };
        c.vol = 0.7;
        self.p.channels.push(c);
        self.lab.canal = Some(id);
        self.sel_ch = id;
        self.lab.vista = Vec2::ZERO;
        self.send();
        self.msg = "Instrumento nuevo en el Channel Rack: escríbele notas en el Piano Roll.".into();
    }

    fn lab_silencio(&mut self) {
        if let Some(id) = self.lab.canal {
            for m in std::mem::take(&mut self.lab.sonando) {
                self.cmd(Cmd::NoteOff { ch: id, m });
            }
        }
        self.lab.sonando.clear();
        self.lab.tecla_raton = None;
    }

    fn lab_nota(&mut self, m: u8, on: bool) {
        let Some(id) = self.lab.canal else { return };
        if on {
            if !self.lab.sonando.contains(&m) {
                self.lab.sonando.push(m);
                self.cmd(Cmd::NoteOn { ch: id, m, v: 0.85 });
                // con «Grabar» prendido y sonando, la nota se escribe en el patrón (o en la playlist)
                self.midi_record_start(id, m, 0.85);
            }
        } else if let Some(i) = self.lab.sonando.iter().position(|x| *x == m) {
            self.lab.sonando.remove(i);
            self.cmd(Cmd::NoteOff { ch: id, m });
            if let Some((c, start, v)) = self.midi_held.remove(&m) {
                self.midi_record_note(c, m, start, v);
            }
        }
    }

    /// Teclas de la PC mientras el Laboratorio está abierto: Z S X D C V G B H N J M = una octava,
    /// Q 2 W 3 E R 5 T 6 Y 7 U = la siguiente; flechas izquierda y derecha cambian de octava.
    pub(super) fn lab_teclas(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.teclado_pc_activo() {
            return;
        }
        const FILA1: [Key; 12] = [Key::Z, Key::S, Key::X, Key::D, Key::C, Key::V, Key::G, Key::B, Key::H, Key::N, Key::J, Key::M];
        const FILA2: [Key; 12] = [Key::Q, Key::Num2, Key::W, Key::Num3, Key::E, Key::R, Key::Num5, Key::T, Key::Num6, Key::Y, Key::Num7, Key::U];
        let eventos: Vec<(Key, bool, bool)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, physical_key, pressed, repeat, modifiers } if !modifiers.command && !modifiers.alt => Some((physical_key.unwrap_or(*key), *pressed, *repeat)),
                    _ => None,
                })
                .collect()
        });
        for (k, on, rep) in eventos {
            if rep {
                continue;
            }
            if on && k == Key::ArrowLeft {
                self.lab_silencio();
                self.lab.octava = (self.lab.octava - 1).max(1);
            } else if on && k == Key::ArrowRight {
                self.lab_silencio();
                self.lab.octava = (self.lab.octava + 1).min(7);
            }
            let base = (self.lab.octava * 12) as i32;
            let nota = FILA1.iter().position(|x| *x == k).map(|i| base + i as i32).or_else(|| FILA2.iter().position(|x| *x == k).map(|i| base + 12 + i as i32));
            if let Some(n) = nota {
                self.lab_nota(n.clamp(0, 127) as u8, on);
            }
        }
    }

    /// La pantalla entera del Laboratorio.
    pub(crate) fn laboratorio(&mut self, ui: &mut Ui) {
        let compacto = self.plat.mobile || ui.ctx().content_rect().width() < 900.0;
        // el canal pudo haberse borrado (o deshecho)
        if self.lab.canal.is_some_and(|id| !self.p.channel(id).is_some_and(|c| c.inst == Inst::Lab)) {
            self.lab_silencio();
            self.lab.canal = self.p.channels.iter().find(|c| c.inst == Inst::Lab).map(|c| c.id);
        }
        self.lab_barra(ui, compacto);
        ui.add_space(6.0);
        let Some(id) = self.lab.canal else {
            self.lab_bienvenida(ui);
            return;
        };
        let Some(original) = self.p.channel(id).map(|c| c.lab.clone()) else { return };
        let mut parche = original.clone();
        let mut deshacer = false;
        let alto_teclado = if compacto { 70.0 } else { 86.0 };
        let disponible = ui.available_rect_before_wrap();
        let lado = if compacto { 132.0 } else { 168.0 };
        let r_lado = Rect::from_min_size(disponible.min, Vec2::new(lado, disponible.height() - alto_teclado - 6.0));
        let r_lienzo = Rect::from_min_max(Pos2::new(r_lado.right() + 6.0, disponible.top()), Pos2::new(disponible.right(), r_lado.bottom()));
        let r_teclado = Rect::from_min_max(Pos2::new(disponible.left(), r_lado.bottom() + 6.0), disponible.max);
        ui.allocate_rect(disponible, Sense::hover());
        // columna de la izquierda: módulos para agregar y sonidos de fábrica
        let mut lado_ui = ui.new_child(egui::UiBuilder::new().max_rect(r_lado));
        ui.painter().rect_filled(r_lado, 8, PANEL);
        lado_ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("lab_lado").show(&mut lado_ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.set_width(lado - 18.0);
                    ui.label(RichText::new("AGREGAR").small().color(DIM));
                    for t in TipoMod::TODOS {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(lado - 18.0, 24.0), Sense::click());
                        let p = ui.painter();
                        if resp.hovered() {
                            p.rect_filled(r, 5, PANEL2);
                        }
                        p.circle_filled(Pos2::new(r.left() + 9.0, r.center().y), 4.5, c32(t.color()));
                        p.text(Pos2::new(r.left() + 20.0, r.center().y), Align2::LEFT_CENTER, t.nombre(), FontId::proportional(12.5), ACCENT);
                        if resp.on_hover_text(t.ayuda()).clicked() {
                            deshacer = true;
                            // aparece en el medio de lo que se ve, un poco corrido si ya hay otro ahí
                            let n = parche.modulos.len() as f32;
                            let c = r_lienzo.center() - r_lienzo.min - self.lab.vista - tam_modulo(t) * 0.5 + Vec2::splat((n % 6.0) * 18.0 - 45.0);
                            let nuevo = parche.agregar(t, c.x, c.y);
                            self.lab.elegido = Some(nuevo);
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("SONIDOS").small().color(DIM));
                    for (i, n) in modular::SONIDOS.iter().enumerate() {
                        let sel = parche.nombre == *n;
                        if ui.selectable_label(sel, *n).on_hover_text("Reemplaza los módulos por este sonido de fábrica").clicked() {
                            deshacer = true;
                            parche = Parche::fabrica(i);
                            self.lab.vista = Vec2::ZERO;
                            self.lab.elegido = None;
                        }
                    }
                    ui.add_space(8.0);
                    if ui.button("Ordenar").on_hover_text("Acomoda los módulos de izquierda a derecha según el camino del sonido").clicked() {
                        deshacer = true;
                        ordenar(&mut parche);
                        self.lab.vista = Vec2::ZERO;
                    }
                    if ui.button("Vaciar").on_hover_text("Deja solo la salida").clicked() {
                        deshacer = true;
                        parche.modulos.clear();
                        parche.cables.clear();
                        parche.agregar(TipoMod::Salida, 500.0, 120.0);
                    }
                });
            });
        });
        self.lab_lienzo(ui, r_lienzo, &mut parche, &mut deshacer);
        self.lab_teclado(ui, r_teclado);
        if parche != original {
            if deshacer {
                self.snap();
            }
            if let Some(c) = self.p.channel_mut(id) {
                c.lab = parche;
            }
            self.send();
        }
    }

    /// Barra de arriba: título, instrumento que se edita, nombre y cómo suena.
    fn lab_barra(&mut self, ui: &mut Ui, compacto: bool) {
        let canales: Vec<(u32, String)> = self.p.channels.iter().filter(|c| c.inst == Inst::Lab).map(|c| (c.id, c.name.clone())).collect();
        let actual = self.lab.canal.and_then(|id| canales.iter().find(|c| c.0 == id)).map(|c| c.1.clone());
        ui.horizontal(|ui| {
            ui.label(RichText::new("LABORATORIO DE SONIDO").strong().size(if compacto { 13.0 } else { 15.0 }).color(Color32::WHITE));
            ui.add_space(10.0);
            if !canales.is_empty() {
                egui::ComboBox::from_id_salt("lab_canal").selected_text(actual.clone().unwrap_or_default()).width(150.0).show_ui(ui, |ui| {
                    for (id, n) in &canales {
                        if ui.selectable_label(self.lab.canal == Some(*id), n).clicked() {
                            self.lab_silencio();
                            self.lab.canal = Some(*id);
                            self.sel_ch = *id;
                            self.lab.vista = Vec2::ZERO;
                        }
                    }
                });
                if let Some(id) = self.lab.canal {
                    let mut nombre = self.p.channel(id).map(|c| c.name.clone()).unwrap_or_default();
                    let r = ui.add(egui::TextEdit::singleline(&mut nombre).desired_width(120.0).hint_text("Nombre"));
                    if r.changed() {
                        if let Some(c) = self.p.channel_mut(id) {
                            c.name = nombre;
                        }
                        self.send();
                    }
                    let mr = self.midi_rec;
                    if ui.add(egui::Button::selectable(mr, if mr { "Grabando" } else { "Grabar" })).on_hover_text("Dale Play y toca: lo que toques se escribe en el patrón elegido, o en la playlist si suena la canción").clicked() {
                        self.midi_rec = !mr;
                        self.sel_ch = id;
                    }
                    if ui.button("Abrir en el Piano Roll").on_hover_text("Escribe notas para este instrumento").clicked() {
                        self.alternar_lab();
                        self.ver_vista = false;
                        self.alternar_vista(View::Roll);
                        return;
                    }
                }
            }
            if ui.button("+ Instrumento nuevo").on_hover_text("Un canal más del Laboratorio en el Channel Rack").clicked() {
                self.lab_nuevo(0);
            }
            // cómo suena (a la derecha)
            if let Some(id) = self.lab.canal {
                let Some(parche) = self.p.channel(id).map(|c| c.lab.clone()) else { return };
                let h = huella(&parche);
                if self.lab.muestra.as_ref().is_none_or(|m| m.0 != h) {
                    let sr = 22_050.0;
                    let s = modular::muestra(&parche, 48.0, 1.6, 0.9, sr);
                    // forma: el pico de cada tramo; onda: 30 ms desde los 120 ms
                    let tramos = 120;
                    let largo = s.len() / tramos;
                    let forma: Vec<f32> = (0..tramos).map(|i| s[i * largo..(i + 1) * largo].iter().fold(0.0f32, |a, x| a.max(x.abs()))).collect();
                    let a = (0.12 * sr) as usize;
                    let onda = s[a..(a + (0.03 * sr) as usize).min(s.len())].to_vec();
                    self.lab.muestra = Some((h, forma, onda));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some((_, forma, onda)) = &self.lab.muestra {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(if compacto { 90.0 } else { 150.0 }, 30.0), Sense::hover());
                        let (r2, _) = ui.allocate_exact_size(Vec2::new(if compacto { 90.0 } else { 150.0 }, 30.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, 5, Color32::from_gray(14));
                        let pico = onda.iter().fold(0.05f32, |a, x| a.max(x.abs()));
                        let pts: Vec<Pos2> = onda.iter().enumerate().map(|(i, x)| Pos2::new(r.left() + r.width() * i as f32 / onda.len().max(1) as f32, r.center().y - x / pico * r.height() * 0.42)).collect();
                        p.add(egui::Shape::line(pts, Stroke::new(1.4, Color32::from_rgb(70, 196, 214))));
                        p.rect_filled(r2, 5, Color32::from_gray(14));
                        let top = forma.iter().fold(0.05f32, |a, x| a.max(*x));
                        let mut pts = vec![Pos2::new(r2.left(), r2.bottom())];
                        pts.extend(forma.iter().enumerate().map(|(i, x)| Pos2::new(r2.left() + r2.width() * i as f32 / forma.len() as f32, r2.bottom() - x / top * (r2.height() - 4.0))));
                        pts.push(Pos2::new(r2.right(), r2.bottom()));
                        p.add(egui::Shape::line(pts, Stroke::new(1.4, Color32::from_rgb(240, 96, 84))));
                        // marca de cuándo se suelta la tecla
                        let xs = r2.left() + r2.width() * 0.9 / 1.6;
                        p.line_segment([Pos2::new(xs, r2.top() + 3.0), Pos2::new(xs, r2.bottom() - 3.0)], Stroke::new(1.0, Color32::from_gray(70)));
                        ui.label(RichText::new("Cómo suena").small().color(DIM)).on_hover_text("Forma de la nota (se suelta en la raya) y su onda");
                    }
                });
            }
        });
    }

    /// Sin instrumentos todavía: explica y ofrece crear uno.
    fn lab_bienvenida(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.18);
            ui.label(RichText::new("Arma tu propio instrumento").size(22.0).strong().color(Color32::WHITE));
            ui.add_space(6.0);
            ui.label(RichText::new("Une osciladores, filtros, envolventes y efectos con cables.\nLo que armes queda como un canal más del Channel Rack para tocarlo en el Piano Roll.").color(ACCENT2));
            ui.add_space(14.0);
            if ui.add(egui::Button::new(RichText::new("Empezar con un sonido simple").size(15.0)).min_size(Vec2::new(260.0, 36.0))).clicked() {
                self.lab_nuevo(0);
            }
            ui.add_space(10.0);
            ui.label(RichText::new("o parte de uno de fábrica:").small().color(DIM));
            // centrados: se mide el ancho de la fila antes de dibujarla
            let fuente = egui::TextStyle::Button.resolve(ui.style());
            let ancho: f32 = modular::SONIDOS.iter().skip(1).map(|n| ui.painter().layout_no_wrap(n.to_string(), fuente.clone(), Color32::WHITE).size().x + ui.spacing().button_padding.x * 2.0 + ui.spacing().item_spacing.x).sum();
            ui.horizontal(|ui| {
                ui.add_space(((ui.available_width() - ancho) / 2.0).max(0.0));
                for (i, n) in modular::SONIDOS.iter().enumerate().skip(1) {
                    if ui.button(*n).clicked() {
                        self.lab_nuevo(i);
                    }
                }
            });
        });
    }

    /// El lienzo con los módulos y los cables.
    fn lab_lienzo(&mut self, ui: &mut Ui, r: Rect, parche: &mut Parche, deshacer: &mut bool) {
        let fondo = ui.interact(r, egui::Id::unique("laboratorio").with("lab_fondo"), Sense::click_and_drag());
        if fondo.dragged() && self.lab.tirando.is_none() {
            self.lab.vista += fondo.drag_delta();
        }
        if fondo.clicked() {
            self.lab.elegido = None;
        }
        let pt = ui.painter_at(r);
        pt.rect_filled(r, 8, LIENZO);
        // puntitos de la cuadrícula (se mueven con el lienzo)
        let paso = 28.0;
        let ox = (self.lab.vista.x % paso + paso) % paso;
        let oy = (self.lab.vista.y % paso + paso) % paso;
        let mut y = r.top() + oy;
        while y < r.bottom() {
            let mut x = r.left() + ox;
            while x < r.right() {
                pt.circle_filled(Pos2::new(x, y), 0.9, Color32::from_gray(34));
                x += paso;
            }
            y += paso;
        }
        let origen = r.min + self.lab.vista;
        let caja_de = |m: &modular::Modulo| Rect::from_min_size(origen + Vec2::new(m.x, m.y), tam_modulo(m.tipo));
        // cables (debajo de los módulos)
        for c in &parche.cables {
            let (Some(a), Some(b)) = (parche.modulo(c.de.0), parche.modulo(c.a.0)) else { continue };
            let col = c32(a.tipo.color());
            let vivo = !self.lab.sonando.is_empty();
            cable(&pt, pos_salida(caja_de(a), c.de.1 as usize), pos_entrada(caja_de(b), c.a.1 as usize), if vivo { col } else { col.gamma_multiply(0.8) }, if vivo { 3.2 } else { 2.6 });
        }
        let puntero = ui.input(|i| i.pointer.interact_pos());
        let soltado = ui.input(|i| i.pointer.any_released());
        let mut quitar = None;
        let mut sobre_entrada: Option<(u32, u8)> = None;
        let mut empezar_tiro: Option<(u32, u8)> = None;
        let mut levantar: Option<(u32, u8)> = None;
        let ids: Vec<u32> = parche.modulos.iter().map(|m| m.id).collect();
        for mid in ids {
            let Some(m) = parche.modulo(mid).cloned() else { continue };
            let caja = caja_de(&m);
            if !caja.intersects(r) {
                continue;
            }
            let col = c32(m.tipo.color());
            let elegido = self.lab.elegido == Some(mid);
            // cabeza: se arrastra para mover el módulo
            let cabeza = Rect::from_min_size(caja.min, Vec2::new(caja.width(), CABEZA));
            let rc = ui.interact(cabeza, egui::Id::unique("laboratorio").with(("lab_mod", mid)), Sense::click_and_drag());
            if rc.drag_started() {
                *deshacer = true;
                self.lab.elegido = Some(mid);
            }
            if rc.dragged() {
                if let Some(md) = parche.modulo_mut(mid) {
                    md.x += rc.drag_delta().x;
                    md.y += rc.drag_delta().y;
                }
            }
            if rc.clicked() {
                self.lab.elegido = Some(mid);
            }
            pt.rect_filled(caja.translate(Vec2::new(0.0, 3.0)), 9, Color32::from_black_alpha(90));
            pt.rect_filled(caja, 9, CAJA);
            pt.rect_stroke(caja, 9, Stroke::new(if elegido { 1.6 } else { 1.0 }, if elegido { col } else { BORDE }), egui::StrokeKind::Inside);
            pt.rect_filled(Rect::from_min_size(caja.min, Vec2::new(caja.width(), 3.0)), egui::CornerRadius { nw: 9, ne: 9, sw: 0, se: 0 }, col);
            pt.text(Pos2::new(caja.left() + 10.0, cabeza.center().y + 1.0), Align2::LEFT_CENTER, m.tipo.nombre(), FontId::proportional(12.5), Color32::WHITE);
            let rc = rc.on_hover_text(m.tipo.ayuda());
            let _ = rc;
            // cerrar (la salida no se borra si es la única)
            let unica_salida = m.tipo == TipoMod::Salida && parche.modulos.iter().filter(|x| x.tipo == TipoMod::Salida).count() == 1;
            if !unica_salida {
                let rx = Rect::from_center_size(Pos2::new(caja.right() - 13.0, cabeza.center().y + 1.0), Vec2::splat(18.0));
                let bx = ui.interact(rx, egui::Id::unique("laboratorio").with(("lab_x", mid)), Sense::click());
                pt.text(rx.center(), Align2::CENTER_CENTER, "×", FontId::proportional(15.0), if bx.hovered() { Color32::WHITE } else { DIM });
                if bx.on_hover_text("Quitar el módulo").clicked() {
                    quitar = Some(mid);
                }
            }
            // entradas
            for (i, n) in m.tipo.entradas().iter().enumerate() {
                let pp = pos_entrada(caja, i);
                let zona = Rect::from_center_size(pp, Vec2::splat(20.0));
                let rp = ui.interact(zona, egui::Id::unique("laboratorio").with(("lab_in", mid, i)), Sense::click_and_drag());
                let conectado = parche.cables.iter().find(|c| c.a == (mid, i as u8)).copied();
                if puntero.is_some_and(|q| zona.contains(q)) {
                    sobre_entrada = Some((mid, i as u8));
                }
                // tirar de una entrada con cable lo levanta (para llevarlo a otra o soltarlo y quitarlo)
                if rp.drag_started() {
                    if let Some(c) = conectado {
                        levantar = Some(c.a);
                        empezar_tiro = Some(c.de);
                    }
                }
                if rp.secondary_clicked() || rp.double_clicked() {
                    if let Some(c) = conectado {
                        levantar = Some(c.a);
                    }
                }
                let resaltada = self.lab.tirando.is_some() && zona.contains(puntero.unwrap_or(Pos2::ZERO));
                let cc = conectado.and_then(|c| parche.modulo(c.de.0)).map(|x| c32(x.tipo.color()));
                pt.circle_filled(pp, if resaltada { 7.5 } else { 6.0 }, Color32::from_gray(10));
                pt.circle_stroke(pp, if resaltada { 7.5 } else { 6.0 }, Stroke::new(1.5, cc.unwrap_or(Color32::from_gray(90))));
                if let Some(cc) = cc {
                    pt.circle_filled(pp, 3.0, cc);
                }
                pt.text(pp + Vec2::new(11.0, 0.0), Align2::LEFT_CENTER, *n, FontId::proportional(10.5), ACCENT2);
                let _ = rp.on_hover_text(if conectado.is_some() { "Entrada con cable: arrástralo a otra entrada, o suéltalo afuera (o doble clic) para quitarlo" } else { "Entrada: suelta acá un cable que viene de una salida" });
            }
            // salidas
            for (i, n) in m.tipo.salidas().iter().enumerate() {
                let pp = pos_salida(caja, i);
                let zona = Rect::from_center_size(pp, Vec2::splat(20.0));
                let rp = ui.interact(zona, egui::Id::unique("laboratorio").with(("lab_out", mid, i)), Sense::drag());
                if rp.drag_started() {
                    empezar_tiro = Some((mid, i as u8));
                }
                pt.circle_filled(pp, 6.0, col);
                pt.circle_filled(pp, 2.5, Color32::from_gray(15));
                pt.text(pp - Vec2::new(11.0, 0.0), Align2::RIGHT_CENTER, *n, FontId::proportional(10.5), ACCENT2);
                let _ = rp.on_hover_text("Salida: arrástrala hasta una entrada para unirlas");
            }
            // perillas
            let puertos = m.tipo.entradas().len().max(m.tipo.salidas().len()) as f32;
            let y0 = caja.top() + CABEZA + puertos * FILA_PUERTO + 4.0;
            let x0 = caja.left() + (caja.width() - PERILLA_W * 3.0) / 2.0;
            for (k, per) in m.tipo.perillas().iter().enumerate() {
                let rr = Rect::from_min_size(Pos2::new(x0 + (k % 3) as f32 * PERILLA_W, y0 + (k / 3) as f32 * PERILLA_H), Vec2::new(PERILLA_W, PERILLA_H));
                let mut v = m.val(k);
                let resp = perilla_lab(ui, rr, egui::Id::unique("laboratorio").with(("lab_k", mid, k)), &mut v, per, col);
                if resp.drag_started() || (resp.changed() && !resp.dragged()) {
                    *deshacer = true;
                    self.lab.elegido = Some(mid);
                }
                if resp.changed() {
                    if let Some(md) = parche.modulo_mut(mid) {
                        while md.v.len() <= k {
                            let d = md.tipo.perillas()[md.v.len()].def;
                            md.v.push(d);
                        }
                        md.v[k] = v;
                    }
                }
            }
        }
        if let Some(a) = levantar {
            *deshacer = true;
            parche.cables.retain(|c| c.a != a);
        }
        if let Some(t) = empezar_tiro {
            self.lab.tirando = Some(t);
        }
        // cable en el aire siguiendo al puntero
        if let (Some(de), Some(q)) = (self.lab.tirando, puntero) {
            if let Some(m) = parche.modulo(de.0) {
                let a = pos_salida(caja_de(m), de.1 as usize);
                let b = sobre_entrada.and_then(|e| parche.modulo(e.0).map(|x| pos_entrada(caja_de(x), e.1 as usize))).unwrap_or(q);
                cable(&pt, a, b, c32(m.tipo.color()), 3.0);
            }
            ui.ctx().request_repaint();
        }
        if soltado {
            if let Some(de) = self.lab.tirando.take() {
                if let Some(a) = sobre_entrada {
                    *deshacer = true;
                    parche.conectar(de, a);
                }
            }
        }
        if let Some(mid) = quitar {
            *deshacer = true;
            parche.quitar(mid);
            if self.lab.elegido == Some(mid) {
                self.lab.elegido = None;
            }
        }
        // Supr borra el módulo elegido
        if let Some(mid) = self.lab.elegido {
            let borrar = !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Delete));
            let es_unica_salida = parche.modulo(mid).is_some_and(|m| m.tipo == TipoMod::Salida) && parche.modulos.iter().filter(|x| x.tipo == TipoMod::Salida).count() == 1;
            if borrar && !es_unica_salida {
                *deshacer = true;
                parche.quitar(mid);
                self.lab.elegido = None;
            }
        }
        if parche.modulos.len() <= 1 {
            pt.text(r.center(), Align2::CENTER_CENTER, "Agrega módulos desde la izquierda y únelos con cables hasta la Salida", FontId::proportional(14.0), DIM);
        }
    }

    /// Teclado para probar el instrumento (dos octavas; con el ratón o el dedo).
    fn lab_teclado(&mut self, ui: &mut Ui, r: Rect) {
        let pt = ui.painter_at(r);
        pt.rect_filled(r, 8, PANEL);
        // octava: botones a la izquierda
        let r_oct = Rect::from_min_size(r.min + Vec2::new(8.0, 8.0), Vec2::new(70.0, r.height() - 16.0));
        let mut cu = ui.new_child(egui::UiBuilder::new().max_rect(r_oct));
        cu.vertical_centered(|ui| {
            ui.label(RichText::new(format!("Octava {}", self.lab.octava - 1)).small().color(DIM));
            ui.horizontal(|ui| {
                if ui.small_button("‹").on_hover_text("Octava más grave (flecha izquierda)").clicked() {
                    self.lab_silencio();
                    self.lab.octava = (self.lab.octava - 1).max(1);
                }
                if ui.small_button("›").on_hover_text("Octava más aguda (flecha derecha)").clicked() {
                    self.lab_silencio();
                    self.lab.octava = (self.lab.octava + 1).min(7);
                }
            });
        });
        let teclas = Rect::from_min_max(Pos2::new(r_oct.right() + 8.0, r.top() + 6.0), Pos2::new(r.right() - 8.0, r.bottom() - 6.0));
        let base = (self.lab.octava * 12) as u8;
        let blancas: Vec<u8> = (0..24u8).filter(|n| ![1, 3, 6, 8, 10].contains(&(n % 12))).collect();
        let w = teclas.width() / blancas.len() as f32;
        let resp = ui.interact(teclas, egui::Id::unique("laboratorio").with("lab_teclas"), Sense::click_and_drag());
        let q = ui.input(|i| i.pointer.interact_pos());
        let abajo = resp.is_pointer_button_down_on() || resp.dragged();
        // ¿qué tecla está bajo el puntero? primero las negras (están encima)
        let mut bajo: Option<u8> = None;
        if let Some(q) = q.filter(|q| teclas.contains(*q)) {
            for (i, n) in blancas.iter().enumerate() {
                let x = teclas.left() + i as f32 * w;
                if [0, 2, 5, 7, 9].contains(&(n % 12)) && n + 1 < 24 {
                    let rn = Rect::from_min_size(Pos2::new(x + w * 0.65, teclas.top()), Vec2::new(w * 0.7, teclas.height() * 0.6));
                    if rn.contains(q) {
                        bajo = Some(base + n + 1);
                    }
                }
            }
            if bajo.is_none() {
                let i = ((q.x - teclas.left()) / w) as usize;
                bajo = blancas.get(i).map(|n| base + n);
            }
        }
        let quiere = if abajo { bajo } else { None };
        if quiere != self.lab.tecla_raton {
            if let Some(m) = self.lab.tecla_raton.take() {
                self.lab_nota(m, false);
            }
            if let Some(m) = quiere {
                self.lab_nota(m, true);
                self.lab.tecla_raton = Some(m);
            }
        }
        let suena = |m: u8| self.lab.sonando.contains(&m);
        for (i, n) in blancas.iter().enumerate() {
            let x = teclas.left() + i as f32 * w;
            let rb = Rect::from_min_size(Pos2::new(x + 1.0, teclas.top()), Vec2::new(w - 2.0, teclas.height()));
            pt.rect_filled(rb, 4, if suena(base + n) { Color32::from_rgb(240, 96, 84) } else { Color32::from_gray(225) });
            if n % 12 == 0 {
                pt.text(Pos2::new(rb.center().x, rb.bottom() - 9.0), Align2::CENTER_CENTER, format!("C{}", (base + n) / 12 - 1), FontId::proportional(9.5), Color32::from_gray(90));
            }
        }
        for (i, n) in blancas.iter().enumerate() {
            let x = teclas.left() + i as f32 * w;
            if [0, 2, 5, 7, 9].contains(&(n % 12)) && n + 1 < 24 {
                let rn = Rect::from_min_size(Pos2::new(x + w * 0.65, teclas.top()), Vec2::new(w * 0.7, teclas.height() * 0.6));
                pt.rect_filled(rn, 3, if suena(base + n + 1) { Color32::from_rgb(200, 70, 60) } else { Color32::from_gray(24) });
            }
        }
        let _ = resp.on_hover_text("Toca para probar · en la PC: Z S X D C… y Q 2 W 3 E…, flechas para la octava");
    }
}

/// Acomoda los módulos en columnas según la distancia a las fuentes de sonido.
fn ordenar(p: &mut Parche) {
    let n = p.modulos.len();
    let mut col = vec![0usize; n];
    // varias pasadas: cada módulo queda una columna después del que lo alimenta (con tope por si hay vueltas)
    for _ in 0..n {
        let mut cambio = false;
        for c in &p.cables {
            let (Some(a), Some(b)) = (p.modulos.iter().position(|m| m.id == c.de.0), p.modulos.iter().position(|m| m.id == c.a.0)) else { continue };
            if a != b && col[b] < col[a] + 1 && col[a] + 1 < n {
                col[b] = col[a] + 1;
                cambio = true;
            }
        }
        if !cambio {
            break;
        }
    }
    // la salida siempre al final
    let ultima = col.iter().copied().max().unwrap_or(0);
    for (i, m) in p.modulos.iter().enumerate() {
        if m.tipo == TipoMod::Salida {
            col[i] = ultima.max(1);
        }
    }
    let mut alto = vec![20.0f32; n + 1];
    for (i, m) in p.modulos.iter_mut().enumerate() {
        m.x = 30.0 + col[i] as f32 * (ANCHO_MOD + 60.0);
        m.y = alto[col[i]];
        alto[col[i]] += tam_modulo(m.tipo).y + 24.0;
    }
}

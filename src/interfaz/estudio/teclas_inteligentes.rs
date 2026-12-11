//! Teclas inteligentes y Smart Chords: tocar el canal elegido con el teclado de la PC (o con los
//! botones de la ventana, también en el teléfono) sin salirse de la escala del proyecto.
//! - Notas: la fila A S D F G H J K L Ñ toca las notas de la escala, de grave a agudo.
//! - Acordes: A S D F G H J tocan los 7 acordes de la escala (I a VII); la fila Q W E R T Y U los
//!   toca con séptima. Z y X bajan y suben una octava.
//! Mientras la ventana está abierta y «Tocar con el teclado» está prendido, esas teclas no hacen sus
//! atajos de siempre (por ejemplo, la M no prende el metrónomo).
use super::*;

/// Fila de las notas y de los acordes.
const FILA_NOTAS: [Key; 10] = [Key::A, Key::S, Key::D, Key::F, Key::G, Key::H, Key::J, Key::K, Key::L, Key::Semicolon];
const FILA_SEPTIMAS: [Key; 7] = [Key::Q, Key::W, Key::E, Key::R, Key::T, Key::Y, Key::U];
const ROMANOS: [&str; 7] = ["I", "II", "III", "IV", "V", "VI", "VII"];
const DISPOSICIONES: [(&str, &str); 4] = [
    ("Cerrada", "Las notas del acorde juntas"),
    ("Abierta", "La nota del medio sube una octava: suena más amplio"),
    ("Con bajo", "Suma la nota base una octava abajo"),
    ("Invertida", "La nota base sube una octava: el acorde queda más agudo"),
];

/// Estado de las teclas inteligentes.
pub(super) struct TeclasInt {
    /// 0 = notas de la escala, 1 = acordes
    pub modo: u8,
    pub octava: i32,
    pub disposicion: u8,
    /// el acorde sigue sonando al soltar, hasta tocar otro
    pub sostener: bool,
    /// tocar con el teclado de la PC
    pub teclado: bool,
    /// qué suena: (origen, notas) — origen = tecla o botón
    sonando: Vec<(Origen, Vec<u8>)>,
    /// canal al que se mandaron las notas que suenan
    canal: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Origen {
    Tecla(Key),
    Boton(usize),
    Sostenido,
}

impl Default for TeclasInt {
    fn default() -> Self {
        TeclasInt { modo: 1, octava: 0, disposicion: 0, sostener: false, teclado: true, sonando: vec![], canal: 0 }
    }
}

/// Escala de 7 notas para los acordes: la del proyecto si tiene 7; si no, la mayor o la menor natural.
pub(super) fn escala7(p: &Project) -> Vec<i32> {
    let s = SCALES[(p.scale as usize).min(SCALES.len() - 1)].1;
    let notas: Vec<i32> = (0..12).filter(|&i| s[i as usize]).collect();
    if notas.len() == 7 {
        return notas;
    }
    let base = if s[3] && !s[4] { 1 } else { 0 };
    (0..12).filter(|&i| SCALES[base].1[i as usize]).collect()
}

/// Notas de la escala del proyecto (las que haya: 5, 7, 12…).
fn escala(p: &Project) -> Vec<i32> {
    let s = SCALES[(p.scale as usize).min(SCALES.len() - 1)].1;
    (0..12).filter(|&i| s[i as usize]).collect()
}

/// Acorde del grado `g` (0..6), con o sin séptima, sobre la octava `base` (MIDI de la tónica).
fn acorde(p: &Project, g: usize, septima: bool, base: i32, disposicion: u8) -> Vec<u8> {
    let e = escala7(p);
    let nota = |k: usize| base + p.key as i32 + e[k % 7] + 12 * (k / 7) as i32;
    let mut v = vec![nota(g), nota(g + 2), nota(g + 4)];
    if septima {
        v.push(nota(g + 6));
    }
    match disposicion {
        1 => v[1] += 12,
        2 => v.insert(0, v[0] - 12),
        3 => v[0] += 12,
        _ => {}
    }
    v.sort();
    v.into_iter().filter(|m| (0..=127).contains(m)).map(|m| m as u8).collect()
}

/// Nombre del acorde del grado `g` («Am», «G7», «Bdim»…).
pub(super) fn nombre_acorde(p: &Project, g: usize, septima: bool) -> String {
    let e = escala7(p);
    let iv = |k: usize| (e[(g + k) % 7] - e[g]).rem_euclid(12);
    let (tercera, quinta, sept) = (iv(2), iv(4), iv(6));
    const BEMOLES: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
    let pc = ((p.key as i32 + e[g]) % 12) as usize;
    let raiz = if super::roll_partitura::usa_bemoles(p) { BEMOLES[pc] } else { NOTE_NAMES[pc] };
    let calidad = match (tercera, quinta) {
        (4, 7) => "",
        (3, 7) => "m",
        (3, 6) => "dim",
        (4, 8) => "aum",
        _ => "",
    };
    if !septima {
        return format!("{raiz}{calidad}");
    }
    let s = match (calidad, sept) {
        ("", 11) => "maj7",
        ("", _) => "7",
        ("m", 11) => "m(maj7)",
        ("m", _) => "m7",
        ("dim", 9) => "dim7",
        ("dim", _) => "m7b5",
        _ => "7",
    };
    format!("{raiz}{s}")
}

impl StudioApp {
    /// Canal donde suenan las teclas (el elegido; si es de batería, igual toca su sonido).
    fn teclas_canal(&self) -> Option<Channel> {
        self.p.channel(self.sel_ch).cloned()
    }

    /// Notas de la tecla `i` de la fila de notas (modo notas).
    fn teclas_nota(&self, i: usize) -> u8 {
        let e = escala(&self.p);
        let n = e.len().max(1);
        let base = 60 + 12 * self.teclas_int.octava + self.p.key as i32;
        (base + e[i % n] + 12 * (i / n) as i32).clamp(0, 127) as u8
    }

    /// Prende un acorde o nota (y lo graba si está grabando MIDI).
    fn teclas_prender(&mut self, origen: Origen, notas: Vec<u8>) {
        let Some(c) = self.teclas_canal() else { return };
        // con «Sostener», un acorde nuevo apaga el que seguía sonando
        if self.teclas_int.sostener {
            let viejos: Vec<_> = self.teclas_int.sonando.iter().filter(|(o, _)| *o == Origen::Sostenido).map(|(_, n)| n.clone()).collect();
            self.teclas_int.sonando.retain(|(o, _)| *o != Origen::Sostenido);
            for n in viejos {
                self.teclas_apagar_notas(&n);
            }
        }
        let v = self.note_vel;
        for &m in &notas {
            if c.inst.is_drum() {
                self.preview(c.id, m, v);
            } else {
                self.cmd(Cmd::NoteOn { ch: c.id, m, v });
            }
            if self.midi_rec && self.playing() && !self.song_mode {
                if let Some(pos) = self.local_step() {
                    self.midi_held.insert(m, (c.id, pos, v));
                }
            }
        }
        self.teclas_int.canal = c.id;
        self.teclas_int.sonando.push((origen, notas));
    }

    fn teclas_apagar_notas(&mut self, notas: &[u8]) {
        let ch = self.teclas_int.canal;
        for &m in notas {
            // si otra tecla sigue tocando la misma nota, no se apaga
            if self.teclas_int.sonando.iter().any(|(_, n)| n.contains(&m)) {
                continue;
            }
            self.cmd(Cmd::NoteOff { ch, m });
            if let Some((c, start, v)) = self.midi_held.remove(&m) {
                self.midi_record_note(c, m, start, v);
            }
        }
    }

    /// Suelta lo que tocaba ese origen (con «Sostener», el acorde se queda sonando).
    fn teclas_soltar(&mut self, origen: Origen) {
        let Some(i) = self.teclas_int.sonando.iter().position(|(o, _)| *o == origen) else { return };
        let (_, notas) = self.teclas_int.sonando.remove(i);
        if self.teclas_int.sostener && self.teclas_int.modo == 1 {
            self.teclas_int.sonando.push((Origen::Sostenido, notas));
            return;
        }
        self.teclas_apagar_notas(&notas);
    }

    /// Apaga todo lo que suena.
    pub(super) fn teclas_silencio(&mut self) {
        let todo: Vec<u8> = self.teclas_int.sonando.drain(..).flat_map(|(_, n)| n).collect();
        self.teclas_apagar_notas(&todo);
    }

    /// Notas que toca la tecla (None = esa tecla no toca nada en este modo).
    fn teclas_de(&self, k: Key) -> Option<Vec<u8>> {
        let base = 48 + 12 * self.teclas_int.octava;
        if self.teclas_int.modo == 0 {
            return FILA_NOTAS.iter().position(|x| *x == k).map(|i| vec![self.teclas_nota(i)]);
        }
        if let Some(g) = FILA_NOTAS[..7].iter().position(|x| *x == k) {
            return Some(acorde(&self.p, g, false, base, self.teclas_int.disposicion));
        }
        FILA_SEPTIMAS.iter().position(|x| *x == k).map(|g| acorde(&self.p, g, true, base, self.teclas_int.disposicion))
    }

    /// Cada cuadro, antes de los atajos: con la ventana abierta y el teclado prendido, las teclas de
    /// la fila tocan notas o acordes y no hacen su atajo de siempre.
    pub(super) fn teclas_int_paso(&mut self, ctx: &egui::Context) {
        let abierta = self.wins.contains(&Win::Teclas);
        if !abierta {
            if !self.teclas_int.sonando.is_empty() {
                self.teclas_silencio();
            }
            return;
        }
        if !self.teclas_int.teclado || ctx.egui_wants_keyboard_input() {
            return;
        }
        let eventos: Vec<(Key, bool, bool)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed, repeat, modifiers, .. } if !modifiers.command && !modifiers.alt => Some((*key, *pressed, *repeat)),
                    _ => None,
                })
                .collect()
        });
        let mut usadas = vec![];
        for (k, apretada, repite) in eventos {
            if k == Key::Z || k == Key::X {
                if apretada && !repite {
                    self.teclas_int.octava = (self.teclas_int.octava + if k == Key::Z { -1 } else { 1 }).clamp(-3, 3);
                }
                usadas.push(k);
                continue;
            }
            let Some(notas) = self.teclas_de(k) else { continue };
            usadas.push(k);
            if repite {
                continue;
            }
            if apretada {
                self.teclas_soltar(Origen::Tecla(k));
                self.teclas_prender(Origen::Tecla(k), notas);
            } else {
                self.teclas_soltar(Origen::Tecla(k));
            }
        }
        if !usadas.is_empty() {
            // que esas teclas no disparen atajos (metrónomo, bucle, pads…)
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key, .. } if usadas.contains(key))));
        }
    }

    /// Ventana de las teclas inteligentes.
    pub(super) fn teclas_window(&mut self, ui: &mut Ui) {
        let movil = self.plat.mobile;
        ui.set_width(if movil { 340.0 } else { 520.0 });
        let canal = self.teclas_canal().map(|c| c.name.clone()).unwrap_or_else(|| "—".into());
        ui.horizontal(|ui| {
            ui.label(RichText::new("Suena en").small().color(DIM));
            ui.label(RichText::new(canal).strong());
            ui.label(RichText::new(format!("· {}", self.p.key_label())).color(ACCENT2));
        });
        ui.add_space(4.0);
        let mut modo = self.teclas_int.modo;
        ui.horizontal(|ui| {
            for (i, n) in ["Notas de la escala", "Acordes"].iter().enumerate() {
                if ui.add(egui::Button::selectable(modo == i as u8, *n).min_size(Vec2::new(0.0, 26.0))).clicked() {
                    modo = i as u8;
                }
            }
        });
        if modo != self.teclas_int.modo {
            self.teclas_silencio();
            self.teclas_int.modo = modo;
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("OCTAVA").small().color(DIM));
            if ui.button("−").clicked() {
                self.teclas_int.octava = (self.teclas_int.octava - 1).max(-3);
            }
            ui.label(RichText::new(format!("{:+}", self.teclas_int.octava)).monospace());
            if ui.button("+").clicked() {
                self.teclas_int.octava = (self.teclas_int.octava + 1).min(3);
            }
            if self.teclas_int.modo == 1 {
                ui.add_space(8.0);
                ui.label(RichText::new("DISPOSICIÓN").small().color(DIM));
                let actual = DISPOSICIONES[self.teclas_int.disposicion as usize].0;
                egui::ComboBox::from_id_salt("teclas_disp").width(90.0).selected_text(actual).show_ui(ui, |ui| {
                    for (i, (n, a)) in DISPOSICIONES.iter().enumerate() {
                        ui.selectable_value(&mut self.teclas_int.disposicion, i as u8, *n).on_hover_text(*a);
                    }
                });
                ui.add_space(8.0);
                let antes = self.teclas_int.sostener;
                ui.checkbox(&mut self.teclas_int.sostener, "Sostener").on_hover_text("El acorde sigue sonando al soltar, hasta que toques otro");
                if antes && !self.teclas_int.sostener {
                    let viejos: Vec<_> = self.teclas_int.sonando.iter().filter(|(o, _)| *o == Origen::Sostenido).map(|(_, n)| n.clone()).collect();
                    self.teclas_int.sonando.retain(|(o, _)| *o != Origen::Sostenido);
                    for n in viejos {
                        self.teclas_apagar_notas(&n);
                    }
                }
            }
        });
        ui.add_space(6.0);
        // botones grandes: se tocan con el mouse o el dedo
        let pulsado = ui.input(|i| i.pointer.primary_down()) || ui.input(|i| i.any_touches());
        let base = 48 + 12 * self.teclas_int.octava;
        let suena: Vec<Origen> = self.teclas_int.sonando.iter().map(|(o, _)| *o).collect();
        let n_botones = if self.teclas_int.modo == 1 { 7 } else { 10 };
        let por_fila = if movil { if self.teclas_int.modo == 1 { 4 } else { 5 } } else { n_botones };
        let ancho = ((ui.available_width() - 6.0 * (por_fila as f32 - 1.0)) / por_fila as f32).max(36.0);
        let filas_sept = self.teclas_int.modo == 1;
        let mut tocar: Option<(usize, bool)> = None;
        let mut sueltos = vec![];
        for fila in 0..if filas_sept { 2 } else { 1 } {
            if filas_sept {
                ui.label(RichText::new(if fila == 0 { "ACORDES" } else { "CON SÉPTIMA" }).small().color(DIM));
            }
            for inicio in (0..n_botones).step_by(por_fila) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for i in inicio..(inicio + por_fila).min(n_botones) {
                        let idx = i + fila * 10;
                        let (titulo, sub, tecla) = if self.teclas_int.modo == 1 {
                            let tecla = if fila == 0 { FILA_NOTAS[i] } else { FILA_SEPTIMAS[i] };
                            (nombre_acorde(&self.p, i, fila == 1), ROMANOS[i].to_string(), tecla)
                        } else {
                            let m = self.teclas_nota(i);
                            (nname(m), format!("{}", i + 1), FILA_NOTAS[i])
                        };
                        let encendido = suena.contains(&Origen::Boton(idx)) || suena.contains(&Origen::Tecla(tecla));
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ancho, if movil { 54.0 } else { 58.0 }), Sense::click_and_drag());
                        let t = ui.ctx().animate_bool_with_time(resp.id, encendido, 0.08);
                        let hover = resp.hovered() && !encendido;
                        let p = ui.painter();
                        let fondo = lerp_col(Color32::from_gray(if hover { 40 } else { 30 }), Color32::from_gray(232), t);
                        p.rect_filled(r, 10, fondo);
                        p.rect_stroke(r, 10, Stroke::new(1.0, Color32::from_gray(70)), StrokeKind::Inside);
                        let tinta = lerp_col(Color32::from_gray(235), Color32::from_gray(20), t);
                        p.text(Pos2::new(r.center().x, r.top() + 22.0), Align2::CENTER_CENTER, &titulo, FontId::proportional(15.0), tinta);
                        let pie = if movil || !self.teclas_int.teclado { sub } else { format!("{sub} · {}", tecla_txt(tecla)) };
                        p.text(Pos2::new(r.center().x, r.bottom() - 13.0), Align2::CENTER_CENTER, pie, FontId::proportional(10.0), lerp_col(Color32::from_gray(130), Color32::from_gray(80), t));
                        if resp.is_pointer_button_down_on() && !suena.contains(&Origen::Boton(idx)) {
                            tocar = Some((idx, fila == 1));
                        } else if suena.contains(&Origen::Boton(idx)) && (!pulsado || !resp.is_pointer_button_down_on()) {
                            sueltos.push(idx);
                        }
                    }
                });
                ui.add_space(4.0);
            }
        }
        for idx in sueltos {
            self.teclas_soltar(Origen::Boton(idx));
        }
        if let Some((idx, sept)) = tocar {
            let i = idx % 10;
            let notas = if self.teclas_int.modo == 1 { acorde(&self.p, i, sept, base, self.teclas_int.disposicion) } else { vec![self.teclas_nota(i)] };
            self.teclas_prender(Origen::Boton(idx), notas);
        }
        if !self.teclas_int.sonando.is_empty() {
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
        if !movil {
            ui.checkbox(&mut self.teclas_int.teclado, "Tocar con el teclado de la PC");
            let ayuda = if self.teclas_int.modo == 1 {
                "A S D F G H J: acordes · Q W E R T Y U: con séptima · Z / X: octava abajo / arriba"
            } else {
                "A S D F G H J K L Ñ: notas de la escala · Z / X: octava abajo / arriba"
            };
            ui.label(RichText::new(ayuda).small().color(DIM));
        }
        ui.label(RichText::new("Para grabar lo que toques: prende «Grabar MIDI» en el Piano Roll y dale play.").small().color(DIM));
    }
}

/// Texto corto de una tecla.
fn tecla_txt(k: Key) -> &'static str {
    match k {
        Key::Semicolon => "Ñ",
        k => k.name(),
    }
}

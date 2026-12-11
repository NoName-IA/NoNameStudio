//! Tocar el Piano Roll con el teclado de la PC (el de escribir) y con el piano horizontal.
//!
//! Dos esquemas de teclas (se elige en el piano horizontal o en el panel del Piano Roll):
//! - «A S D F…» (el de Ableton, Logic y GarageBand): la fila del medio (A S D F G H J K L Ñ) son las
//!   teclas blancas y la de arriba (W E T Y U O P) las negras. Z y X bajan y suben una octava; C y V
//!   bajan y suben la fuerza.
//! - «1 2 3… Q W E…» (el de los pianos virtuales): 1 2 3 … 0, Q … P, A … L y Z … M son 36 teclas
//!   blancas seguidas (5 octavas, de C2 a C7); con Shift, la negra que sigue.
//! Se lee la tecla física (la posición, no la letra), así anda igual con el teclado en español, inglés
//! u otro idioma. Al dejar apretada una tecla no se repite la nota: suena mientras la mantienes y se
//! apaga al soltarla (o sigue, con «Mantener»). Si la ventana pierde el foco, se apaga todo.
//! Con «Grabar MIDI» y el patrón sonando, lo que tocas se escribe en el Piano Roll.
//! El piano tiene su propio volumen (de 0 a 200 %) y transposición, que valen para todo lo que tocas.
use super::*;

/// Esquema «A S D F…»: tecla física y semitono desde el Do de la octava elegida.
const TECLAS_ASDF: [(Key, i32); 18] = [
    (Key::A, 0),
    (Key::W, 1),
    (Key::S, 2),
    (Key::E, 3),
    (Key::D, 4),
    (Key::F, 5),
    (Key::T, 6),
    (Key::G, 7),
    (Key::Y, 8),
    (Key::H, 9),
    (Key::U, 10),
    (Key::J, 11),
    (Key::K, 12),
    (Key::O, 13),
    (Key::L, 14),
    (Key::P, 15),
    (Key::Semicolon, 16),
    (Key::Quote, 17),
];

/// Esquema «1 2 3…»: las 36 teclas blancas en orden (de C2 a C7).
const BLANCAS_123: [Key; 36] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
    Key::Num0,
    Key::Q,
    Key::W,
    Key::E,
    Key::R,
    Key::T,
    Key::Y,
    Key::U,
    Key::I,
    Key::O,
    Key::P,
    Key::A,
    Key::S,
    Key::D,
    Key::F,
    Key::G,
    Key::H,
    Key::J,
    Key::K,
    Key::L,
    Key::Z,
    Key::X,
    Key::C,
    Key::V,
    Key::B,
    Key::N,
    Key::M,
];
/// Do más grave del esquema «1 2 3…» (C2).
const BASE_123: i32 = 36;
const PASO_BLANCA: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

/// Semitono (desde C2) de la blanca `i` del esquema «1 2 3…».
fn blanca_123(i: usize) -> i32 {
    (i / 7) as i32 * 12 + PASO_BLANCA[i % 7]
}

/// ¿Esa blanca tiene una negra a la derecha? (no la tienen Mi y Si)
fn tiene_negra(semi: i32) -> bool {
    !matches!(semi.rem_euclid(12), 4 | 11)
}

/// Letra que se ve en el teclado español para cada tecla física (con Shift, lo que escribe).
fn letra(k: Key, shift: bool) -> String {
    let digito = |n: char, con: char| if shift { con.to_string() } else { n.to_string() };
    match k {
        Key::Num1 => digito('1', '!'),
        Key::Num2 => digito('2', '"'),
        Key::Num3 => digito('3', '·'),
        Key::Num4 => digito('4', '$'),
        Key::Num5 => digito('5', '%'),
        Key::Num6 => digito('6', '&'),
        Key::Num7 => digito('7', '/'),
        Key::Num8 => digito('8', '('),
        Key::Num9 => digito('9', ')'),
        Key::Num0 => digito('0', '='),
        Key::Semicolon => "Ñ".into(),
        Key::Quote => "´".into(),
        _ if shift => k.name().to_string(),
        _ => k.name().to_lowercase(),
    }
}

/// Estado del teclado de la PC y del piano horizontal.
pub(super) struct TecladoPc {
    /// octava del esquema «A S D F…»: 0 = la A toca el Do central (C4)
    pub octava: i32,
    /// teclas apretadas: tecla física, nota de la tecla (sin transponer) y nota que suena
    pub sonando: Vec<(Key, u8, u8)>,
    /// canal donde sonaban (para apagarlas ahí aunque cambies de canal)
    pub canal: u32,
    /// «Mantener»: lo que sueltas sigue sonando hasta apagar «Mantener» (como el pedal del piano)
    pub mantener: bool,
    /// notas que siguen sonando por «Mantener»
    pub sostenidas: Vec<u8>,
}

impl Default for TecladoPc {
    fn default() -> Self {
        TecladoPc { octava: 0, sonando: vec![], canal: 0, mantener: false, sostenidas: vec![] }
    }
}

impl StudioApp {
    /// ¿El teclado de la PC está tocando el Piano Roll ahora?
    pub(super) fn teclado_pc_activo(&self) -> bool {
        self.settings.teclado_pc && !self.plat.mobile && self.view == View::Roll
    }

    /// Nota del Do donde empieza el esquema «A S D F…».
    fn teclado_pc_base(&self) -> i32 {
        60 + 12 * self.teclado_pc.octava
    }

    /// Nota que toca una tecla física (sin transponer). None si esa tecla no toca nada.
    fn teclado_pc_nota(&self, k: Key, shift: bool) -> Option<u8> {
        let n = if self.settings.piano_esquema == 1 {
            let i = BLANCAS_123.iter().position(|x| *x == k)?;
            let s = blanca_123(i);
            if shift {
                // la negra que sigue (la última tecla, M, no tiene)
                if !tiene_negra(s) || i + 1 == BLANCAS_123.len() {
                    return None;
                }
                BASE_123 + s + 1
            } else {
                BASE_123 + s
            }
        } else {
            self.teclado_pc_base() + TECLAS_ASDF.iter().find(|t| t.0 == k)?.1
        };
        u8::try_from(n).ok().filter(|m| *m <= 127)
    }

    /// Notas (sin transponer) que tienen tecla, con su letra (para dibujarlas en los pianos).
    pub(super) fn teclado_pc_letras(&self) -> Vec<(u8, String)> {
        let mut v = vec![];
        if self.settings.piano_esquema == 1 {
            for (i, k) in BLANCAS_123.iter().enumerate() {
                let s = blanca_123(i);
                v.push(((BASE_123 + s) as u8, letra(*k, false)));
                if tiene_negra(s) && i + 1 < BLANCAS_123.len() {
                    v.push(((BASE_123 + s + 1) as u8, letra(*k, true)));
                }
            }
        } else {
            let base = self.teclado_pc_base();
            v.extend(TECLAS_ASDF.iter().filter_map(|&(k, s)| u8::try_from(base + s).ok().filter(|m| *m <= 127).map(|m| (m, letra(k, true)))));
        }
        v
    }

    /// Programa General MIDI del piano real elegido (None = suena el instrumento del canal).
    pub(super) fn piano_real(&self) -> Option<(u16, f32, bool)> {
        self.piano_elegido().map(|p| (p.1, p.3, p.4))
    }

    /// El piano de «Sonidos de piano» si la casilla está activada.
    fn piano_elegido(&self) -> Option<&'static (&'static str, u16, &'static str, f32, bool)> {
        if !self.settings.piano_casilla {
            return None;
        }
        PIANOS_REALES.get((self.settings.piano_sonido as usize).max(1) - 1)
    }

    /// Prende o apaga «Grabar MIDI». Con «Sonidos de piano» activada, la pista pasa a sonar con el
    /// piano elegido, así lo que grabas suena igual que lo que tocaste.
    pub(super) fn grabar_midi_alternar(&mut self) {
        self.midi_rec = !self.midi_rec;
        if self.midi_rec {
            self.piano_a_la_pista();
        }
    }

    /// Pone el piano elegido como instrumento de la pista del Piano Roll (se puede deshacer).
    fn piano_a_la_pista(&mut self) {
        let Some(&(nombre, prog, _, _, sala)) = self.piano_elegido() else { return };
        let Some(ch) = self.roll_ch() else { return };
        self.teclado_pc_silencio();
        self.piano_horizontal_soltar();
        self.snap();
        if let Some(c) = self.p.channel_mut(ch) {
            c.inst = Inst::Banco;
            c.gm = prog;
            c.name = nombre.to_string();
            if sala && !c.efectos.iter().any(|e| e.tipo == crate::efectos::TipoEfecto::Convolucion) {
                let mut cadena = crate::efectos::cadena_gran_concierto();
                // en vivo el Gran concierto suena unos 12 dB más fuerte: la salida del estéreo lo compensa
                if let Some(e) = cadena.iter_mut().find(|e| e.tipo == crate::efectos::TipoEfecto::Spreader) {
                    e.p[3] = 0.95;
                }
                c.efectos.extend(cadena);
            }
        }
        // ya suena con la pista: la casilla se apaga y lo que tocas es lo que se graba
        self.settings.piano_casilla = false;
        self.save_settings();
        self.msg = format!("La pista ahora suena con «{nombre}»: lo que grabes suena igual que lo que tocas (Ctrl+Z para deshacer).");
        self.cambios = true;
        self.send();
    }

    /// Clic en una tecla del piano vertical: suena corta con el sonido elegido (o el del canal).
    pub(super) fn piano_clic(&mut self, ch: u32, m: u8, v: f32) {
        match self.piano_real() {
            Some((prog, nivel, sala)) => self.cmd(Cmd::PianoReal { on: true, m, v, g: self.settings.piano_vol * nivel, prog, sala, corto: true }),
            None => self.cmd(Cmd::Preview { ch, m, v }),
        }
    }

    /// Apaga una nota del piano en el canal y en el piano real (lo que esté sonando).
    fn piano_apagar(&mut self, ch: u32, m: u8) {
        self.cmd(Cmd::NoteOff { ch, m });
        self.cmd(Cmd::PianoReal { on: false, m, v: 0.0, g: 1.0, prog: 0, sala: false, corto: false });
    }

    /// Prende una nota del piano (`tecla` sin transponer) en el canal `ch`; devuelve la que suena.
    pub(super) fn piano_prender(&mut self, ch: u32, tecla: u8) -> Option<u8> {
        let m = u8::try_from(tecla as i32 + self.settings.piano_transp).ok().filter(|m| *m <= 127)?;
        // si seguía sonando por «Mantener», se vuelve a tocar desde cero
        if let Some(i) = self.teclado_pc.sostenidas.iter().position(|x| *x == m) {
            self.teclado_pc.sostenidas.remove(i);
            self.piano_apagar(self.teclado_pc.canal, m);
        }
        let v = self.note_vel;
        self.teclado_pc.canal = ch;
        match self.piano_real() {
            Some((prog, nivel, sala)) => self.cmd(Cmd::PianoReal { on: true, m, v, g: self.settings.piano_vol * nivel, prog, sala, corto: false }),
            None => self.cmd(Cmd::NoteOnVol { ch, m, v, g: self.settings.piano_vol }),
        }
        if self.midi_rec && self.playing() && !self.song_mode {
            if let Some(pos) = self.local_step() {
                self.midi_held.insert(m, (ch, pos, v));
            }
        }
        Some(m)
    }

    /// Suelta una nota del piano (la que suena). Con «Mantener», sigue sonando.
    pub(super) fn piano_soltar(&mut self, m: u8) {
        // si otra tecla sigue tocando la misma nota, no se apaga
        if self.teclado_pc.sonando.iter().any(|t| t.2 == m) || self.roll_tocando.values().any(|x| *x == m) {
            return;
        }
        // lo grabado termina al soltar la tecla, aunque siga sonando por «Mantener»
        if let Some((c, start, v)) = self.midi_held.remove(&m) {
            self.midi_record_note(c, m, start, v);
        }
        if self.teclado_pc.mantener {
            if !self.teclado_pc.sostenidas.contains(&m) {
                self.teclado_pc.sostenidas.push(m);
            }
            return;
        }
        let ch = self.teclado_pc.canal;
        self.piano_apagar(ch, m);
    }

    /// Prende o apaga «Mantener» (al apagarlo se callan las notas que seguían sonando).
    pub(super) fn piano_mantener(&mut self, on: bool) {
        self.teclado_pc.mantener = on;
        if !on {
            let ch = self.teclado_pc.canal;
            for m in std::mem::take(&mut self.teclado_pc.sostenidas) {
                if !self.teclado_pc.sonando.iter().any(|t| t.2 == m) && !self.roll_tocando.values().any(|x| *x == m) {
                    self.piano_apagar(ch, m);
                }
            }
        }
    }

    /// Apaga todas las notas del teclado de la PC (y las que seguían por «Mantener»).
    pub(super) fn teclado_pc_silencio(&mut self) {
        let notas: Vec<u8> = self.teclado_pc.sonando.drain(..).map(|t| t.2).collect();
        let mantener = self.teclado_pc.mantener;
        self.teclado_pc.mantener = false;
        for m in notas {
            self.piano_soltar(m);
        }
        self.piano_mantener(false);
        self.teclado_pc.mantener = mantener;
    }

    /// Cada cuadro, antes de los atajos: las teclas del piano tocan notas y no hacen su atajo de siempre.
    pub(super) fn teclado_pc_paso(&mut self, ctx: &egui::Context) {
        let activo = self.teclado_pc_activo() && !ctx.egui_wants_keyboard_input() && !(self.wins.contains(&Win::Teclas) && self.teclas_int.teclado);
        if !activo {
            if !self.teclado_pc.sonando.is_empty() {
                self.teclado_pc_silencio();
            }
            return;
        }
        let Some(ch) = self.roll_ch() else { return };
        if ch != self.teclado_pc.canal && !self.teclado_pc.sonando.is_empty() {
            self.teclado_pc_silencio();
        }
        // (tecla física, apretada, repetición, Shift); se pierde el foco = se suelta todo
        let mut sin_foco = false;
        let eventos: Vec<(Key, bool, bool, bool)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, physical_key, pressed, repeat, modifiers } if !modifiers.command && !modifiers.alt && !modifiers.ctrl => Some((physical_key.unwrap_or(*key), *pressed, *repeat, modifiers.shift)),
                    egui::Event::WindowFocused(false) => {
                        sin_foco = true;
                        None
                    }
                    _ => None,
                })
                .collect()
        });
        if sin_foco {
            self.teclado_pc_silencio();
            return;
        }
        let asdf = self.settings.piano_esquema == 0;
        let mut usadas: Vec<Key> = vec![];
        for (k, apretada, repite, shift) in eventos {
            if asdf {
                match k {
                    Key::Z | Key::X => {
                        if apretada && !repite {
                            let antes = self.teclado_pc.octava;
                            self.teclado_pc.octava = (antes + if k == Key::Z { -1 } else { 1 }).clamp(-3, 3);
                            if self.teclado_pc.octava != antes {
                                self.msg = format!("Teclado de la PC: la A toca {}.", nname(self.teclado_pc_base() as u8));
                            }
                        }
                        usadas.push(k);
                        continue;
                    }
                    Key::C | Key::V => {
                        if apretada {
                            self.note_vel = (self.note_vel + if k == Key::C { -0.1 } else { 0.1 }).clamp(0.1, 1.0);
                            self.msg = format!("Fuerza de las notas: {:.0} %", self.note_vel * 100.0);
                        }
                        usadas.push(k);
                        continue;
                    }
                    _ => {}
                }
            }
            // al soltar vale la tecla física, aunque ya no esté apretado Shift
            if !apretada {
                if let Some(i) = self.teclado_pc.sonando.iter().position(|t| t.0 == k) {
                    let (_, _, m) = self.teclado_pc.sonando.remove(i);
                    self.piano_soltar(m);
                    usadas.push(k);
                } else if self.teclado_pc_nota(k, shift).is_some() {
                    usadas.push(k);
                }
                continue;
            }
            let Some(tecla) = self.teclado_pc_nota(k, shift) else { continue };
            usadas.push(k);
            if repite || self.teclado_pc.sonando.iter().any(|t| t.0 == k) {
                continue;
            }
            if let Some(m) = self.piano_prender(ch, tecla) {
                self.teclado_pc.sonando.push((k, tecla, m));
            }
        }
        if !usadas.is_empty() {
            // que esas teclas no disparen atajos (por ejemplo, la L no prende el bucle)
            ctx.input_mut(|i| {
                i.events.retain(|e| !matches!(e, egui::Event::Key { key, physical_key, modifiers, .. } if !modifiers.command && !modifiers.alt && !modifiers.ctrl && usadas.contains(&physical_key.unwrap_or(*key))))
            });
        }
    }

    /// Botones del Piano Roll: teclado de la PC (con su esquema) y piano horizontal.
    /// `ancho` > 0: botones a lo ancho (panel lateral).
    pub(super) fn teclado_pc_boton(&mut self, ui: &mut Ui, ancho: f32) {
        if self.plat.mobile {
            return;
        }
        let on = self.settings.teclado_pc;
        let ayuda = "Toca el Piano Roll con el teclado de escribir.\n\
                     Esquema «A S D F…»: A S D F G H J K L Ñ = blancas, W E T Y U O P = negras, Z / X = octava, C / V = fuerza.\n\
                     Esquema «1 2 3…»: 1 … 0, Q … P, A … L y Z … M = blancas (de C2 a C7); con Shift, la negra.\n\
                     Con «Grabar MIDI» y el patrón sonando, lo que tocas se escribe aquí.\n\
                     Mientras está prendido, esas teclas no hacen sus atajos.";
        let boton = if ancho > 0.0 {
            egui::Button::selectable(on, if on { "Tocando con el teclado de la PC" } else { "Tocar con el teclado de la PC" }).min_size(Vec2::new(ancho, 28.0))
        } else {
            egui::Button::selectable(on, "Teclado PC")
        };
        if ui.add(boton).on_hover_text(ayuda).clicked() {
            self.settings.teclado_pc = !on;
            self.save_settings();
            if on {
                self.teclado_pc_silencio();
            }
        }
        if on && ancho > 0.0 {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Teclas").small().color(DIM));
                self.piano_esquema_combo(ui, "lateral");
            });
        } else if self.settings.teclado_pc {
            // en una barra: el esquema justo al lado de su botón
            self.piano_esquema_combo(ui, "barra");
        }
        // piano horizontal (el vertical del Piano Roll sigue siendo el principal)
        let h = self.settings.piano_horizontal;
        let boton = if ancho > 0.0 { egui::Button::selectable(h, "Piano horizontal").min_size(Vec2::new(ancho, 28.0)) } else { egui::Button::selectable(h, "Piano horizontal") };
        if ui.add(boton).on_hover_text("Un piano acostado debajo del Piano Roll, con su volumen, transposición y «Mantener». Se toca con el mouse o con el teclado").clicked() {
            self.settings.piano_horizontal = !h;
            self.save_settings();
        }
    }

    /// Elegir el esquema de teclas.
    fn piano_esquema_combo(&mut self, ui: &mut Ui, donde: &str) {
        let nombres = ["A S D F…", "1 2 3… Q W E…"];
        let antes = self.settings.piano_esquema.min(1);
        let mut e = antes;
        egui::ComboBox::from_id_salt(("piano_esquema", donde))
            .width(120.0)
            .selected_text(nombres[e as usize])
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut e, 0, "A S D F… (como Ableton)").on_hover_text("Fila del medio = blancas, fila de arriba = negras. Z / X: octava; C / V: fuerza");
                ui.selectable_value(&mut e, 1, "1 2 3… Q W E… (piano virtual)").on_hover_text("1 … M = 36 blancas (de C2 a C7); con Shift, la negra");
            })
            .response
            .on_hover_text("Qué teclas tocan qué notas");
        if e != antes {
            self.teclado_pc_silencio();
            self.settings.piano_esquema = e;
            self.save_settings();
        }
    }

    /// Cabecera del piano horizontal: octava, transposición, «Mantener», volumen, esquema e instrumento.
    fn piano_cabecera(&mut self, ui: &mut Ui, ch: u32) {
        let barra = Frame::new().fill(Color32::from_gray(26)).corner_radius(6).inner_margin(Margin::symmetric(8, 4));
        barra.show(ui, |ui| {
            // en el teléfono, si no entra, sigue en otra fila
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                // octava (lo que se ve del piano; en «1 2 3…» se ven las 5 octavas de las teclas)
                if self.piano_123_fijo() {
                    ui.label(RichText::new("C2 a C7").small().color(DIM)).on_hover_text("Las notas que tocan las teclas 1 … M");
                } else if self.plat.mobile {
                    ui.label(RichText::new("OCTAVA").small().color(DIM));
                    if ui.small_button("−").clicked() {
                        self.roll_octava = (self.roll_octava - 1).max(1);
                    }
                    ui.label(RichText::new(format!("C{}", self.roll_octava)).strong());
                    if ui.small_button("+").clicked() {
                        self.roll_octava = (self.roll_octava + 1).min(6);
                    }
                } else {
                    ui.label(RichText::new("OCTAVA").small().color(DIM));
                    if ui.small_button("−").on_hover_text("Bajar una octava (Z)").clicked() {
                        self.teclado_pc_silencio();
                        self.teclado_pc.octava = (self.teclado_pc.octava - 1).max(-3);
                    }
                    ui.label(RichText::new(format!("A = {}", nname(self.teclado_pc_base() as u8))).strong()).on_hover_text("Nota que toca la A");
                    if ui.small_button("+").on_hover_text("Subir una octava (X)").clicked() {
                        self.teclado_pc_silencio();
                        self.teclado_pc.octava = (self.teclado_pc.octava + 1).min(3);
                    }
                }
                ui.separator();
                // transposición en semitonos (vale para todo lo que se toca en el piano)
                if ui.small_button("<").on_hover_text("Bajar un semitono").clicked() {
                    self.teclado_pc_silencio();
                    self.settings.piano_transp = (self.settings.piano_transp - 1).max(-24);
                    self.save_settings();
                }
                let t = self.settings.piano_transp;
                let r = ui.add(egui::Label::new(RichText::new(format!("Transposición: {}{t}", if t > 0 { "+" } else { "" })).strong()).sense(Sense::click()));
                if r.on_hover_text("Semitonos que se sube o baja todo lo que tocas. Doble clic: volver a 0").double_clicked() {
                    self.teclado_pc_silencio();
                    self.settings.piano_transp = 0;
                    self.save_settings();
                }
                if ui.small_button(">").on_hover_text("Subir un semitono").clicked() {
                    self.teclado_pc_silencio();
                    self.settings.piano_transp = (self.settings.piano_transp + 1).min(24);
                    self.save_settings();
                }
                ui.separator();
                let m = self.teclado_pc.mantener;
                if ui.add(egui::Button::selectable(m, "Mantener")).on_hover_text("Como el pedal del piano: lo que sueltas sigue sonando hasta apagarlo (Shift + Espacio)").clicked() {
                    self.piano_mantener(!m);
                }
                ui.separator();
                ui.label(RichText::new("VOLUMEN").small().color(DIM));
                let mut vol = self.settings.piano_vol * 100.0;
                let r = ui.add(egui::Slider::new(&mut vol, 0.0..=200.0).show_value(false)).on_hover_text("Volumen del piano al tocarlo (100 % = normal, hasta el doble). No cambia lo que ya está escrito en el patrón. Doble clic: 100 %");
                if r.double_clicked() {
                    vol = 100.0;
                }
                ui.label(RichText::new(format!("{vol:.0} %")).small());
                if (vol / 100.0 - self.settings.piano_vol).abs() > 1e-4 {
                    self.settings.piano_vol = vol / 100.0;
                }
                if r.drag_stopped() || r.double_clicked() || (r.changed() && !r.dragged()) {
                    self.save_settings();
                }
                ui.separator();
                self.piano_sonido_combo(ui);
                if !self.plat.mobile && self.settings.teclado_pc {
                    ui.separator();
                    ui.label(RichText::new("TECLAS").small().color(DIM));
                    self.piano_esquema_combo(ui, "cabecera");
                }
                if self.midi_rec {
                    ui.label(RichText::new("Grabando en el patrón").small().color(RED));
                }
                // a la derecha: el instrumento que suena (en el teléfono ya se ve arriba)
                if self.plat.mobile {
                    return;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // lo que suena de verdad al tocar: el piano elegido o la pista
                    let nombre = match self.piano_elegido() {
                        Some(p) => p.0.to_string(),
                        None => self.p.channel(ch).map(|c| c.name.clone()).unwrap_or_default(),
                    };
                    Frame::new().fill(Color32::from_gray(12)).corner_radius(4).inner_margin(Margin::symmetric(10, 2)).show(ui, |ui| {
                        ui.label(RichText::new(nombre).strong().color(Color32::WHITE));
                    });
                });
            });
        });
    }

    /// Elegir con qué suena el piano al tocarlo: el instrumento del canal (lo normal) o un piano real.
    pub(super) fn piano_sonido_combo(&mut self, ui: &mut Ui) {
        // casilla: apagada = suena el instrumento de la pista; prendida = el piano elegido
        let mut casilla = self.settings.piano_casilla;
        if ui
            .checkbox(&mut casilla, "Sonidos de piano")
            .on_hover_text("Apagada: el piano suena con el instrumento de la pista.\nPrendida: suena con el piano que elijas al lado. Si grabas MIDI así, la pista pasa a sonar con ese piano.")
            .changed()
        {
            self.teclado_pc_silencio();
            self.piano_horizontal_soltar();
            self.settings.piano_casilla = casilla;
            self.save_settings();
            if casilla {
                crate::banco::cargar_de_fondo();
            }
        }
        let actual = (self.settings.piano_sonido as usize).max(1);
        let mut nuevo = actual;
        ui.add_enabled_ui(casilla, |ui| {
            let texto = PIANOS_REALES.get(actual - 1).map_or("", |p| p.0);
            egui::ComboBox::from_id_salt("piano_sonido").selected_text(texto).width(170.0).show_ui(ui, |ui| {
                for (i, (nombre, _, ayuda, _, _)) in PIANOS_REALES.iter().enumerate() {
                    ui.selectable_value(&mut nuevo, i + 1, *nombre).on_hover_text(*ayuda);
                }
            });
        });
        if nuevo != actual {
            self.teclado_pc_silencio();
            self.piano_horizontal_soltar();
            self.settings.piano_sonido = nuevo as u8;
            self.save_settings();
        }
    }

    /// Con el esquema «1 2 3…» en la PC, el piano horizontal muestra fijas las 5 octavas de las teclas.
    fn piano_123_fijo(&self) -> bool {
        self.settings.piano_esquema == 1 && self.settings.teclado_pc && !self.plat.mobile
    }

    /// Apaga lo que tocaba el mouse o los dedos en el piano horizontal (al cerrarlo o salir).
    pub(super) fn piano_horizontal_soltar(&mut self) {
        let notas: Vec<u8> = self.roll_tocando.drain().map(|(_, m)| m).collect();
        for m in notas {
            self.piano_soltar(m);
        }
        self.roll_dedos.clear();
    }

    /// Piano horizontal: se toca con el mouse (o varios dedos en el teléfono) y muestra lo que tocas con
    /// el teclado de la PC, con la letra de cada tecla.
    pub(super) fn piano_horizontal(&mut self, ui: &mut Ui, ch: u32) {
        self.piano_cabecera(ui, ch);
        ui.add_space(4.0);
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        // qué teclas se ven: con «1 2 3…» en la PC, las 36 blancas de las letras; si no, según el ancho
        let (primera, blancas) = if self.piano_123_fijo() {
            (BASE_123, 36usize)
        } else {
            let blancas = ((rect.width() / 46.0).floor() as usize).max(14);
            // en la PC sigue a la octava del teclado (Z / X), con una octava de aire a la izquierda
            let primera = if self.plat.mobile { (self.roll_octava + 1) * 12 } else { self.teclado_pc_base() - if blancas >= 21 { 12 } else { 0 } };
            (primera, blancas)
        };
        let wkw = rect.width() / blancas as f32;
        let nota_blanca = |k: usize| primera + (k / 7) as i32 * 12 + PASO_BLANCA[k % 7];
        let con_negra = |k: usize| !matches!(k % 7, 2 | 6) && k + 1 < blancas;
        let negra_rect = |k: usize| Rect::from_min_size(Pos2::new(rect.left() + (k as f32 + 1.0) * wkw - wkw * 0.3, rect.top()), Vec2::new(wkw * 0.6, rect.height() * 0.6));
        let nota_en = |p: Pos2| -> Option<u8> {
            if !rect.contains(p) {
                return None;
            }
            for k in 0..blancas {
                if con_negra(k) && negra_rect(k).contains(p) {
                    return Some((nota_blanca(k) + 1).clamp(0, 127) as u8);
                }
            }
            let k = (((p.x - rect.left()) / wkw).floor() as usize).min(blancas - 1);
            Some(nota_blanca(k).clamp(0, 127) as u8)
        };
        // cada dedo (o el mouse) toca su nota; al deslizar cambia de tecla
        let mut ahora: std::collections::HashMap<u64, u8> = Default::default();
        ui.input(|i| {
            for e in &i.events {
                if let egui::Event::Touch { id, phase, pos, .. } = e {
                    match phase {
                        egui::TouchPhase::Start | egui::TouchPhase::Move => {
                            self.roll_dedos.insert(id.0, *pos);
                        }
                        _ => {
                            self.roll_dedos.remove(&id.0);
                        }
                    }
                }
            }
        });
        for (id, p) in &self.roll_dedos {
            if let Some(n) = nota_en(*p) {
                ahora.insert(*id, n);
            }
        }
        if self.roll_dedos.is_empty() && resp.is_pointer_button_down_on() {
            if let Some(n) = resp.interact_pointer_pos().and_then(nota_en) {
                ahora.insert(u64::MAX, n);
            }
        }
        // roll_tocando guarda la nota que suena de cada dedo (ya transpuesta)
        let transp = self.settings.piano_transp;
        let antes = std::mem::take(&mut self.roll_tocando);
        let mut sigue: std::collections::HashMap<u64, u8> = Default::default();
        let mut soltar = vec![];
        for (id, m) in &antes {
            if ahora.get(id).is_some_and(|t| *t as i32 + transp == *m as i32) {
                sigue.insert(*id, *m);
            } else {
                soltar.push(*m);
            }
        }
        self.roll_tocando = sigue;
        for m in soltar {
            self.piano_soltar(m);
        }
        for (id, tecla) in &ahora {
            if self.roll_tocando.contains_key(id) {
                continue;
            }
            if let Some(m) = self.piano_prender(ch, *tecla) {
                self.roll_tocando.insert(*id, m);
                // en el teléfono se graba con el largo de las notas nuevas (no hay tecla que soltar a tiempo)
                if self.plat.mobile {
                    if let Some(pp) = self.midi_held.remove(&m).map(|h| h.1) {
                        let paso = pp.round() as u32;
                        let largo = self.note_len.max(1);
                        let vel = self.note_vel;
                        let pid = self.sel_pat;
                        if let Some(pat) = self.p.pattern_mut(pid) {
                            let len = pat.len_steps();
                            pat.notes.entry(ch).or_default().push(Note { s: paso % len, l: largo.min(len - paso % len), m, v: vel, o: 0.0 });
                        }
                        self.cambios = true;
                        self.send();
                    }
                }
            }
        }
        if !self.roll_tocando.is_empty() || !self.roll_dedos.is_empty() {
            ui.ctx().request_repaint();
        }
        // dibujo: blancas con su letra y su nombre abajo, negras encima con su letra
        let mut apretadas: Vec<u8> = self.roll_tocando.values().filter_map(|m| u8::try_from(*m as i32 - transp).ok()).collect();
        apretadas.extend(self.teclado_pc.sonando.iter().map(|t| t.1));
        let letras = if self.teclado_pc_activo() { self.teclado_pc_letras() } else { vec![] };
        let letra_de = |n: i32| letras.iter().find(|l| l.0 as i32 == n).map(|l| l.1.as_str());
        let ctx = ui.ctx().clone();
        // cuánto está apretada cada tecla (0 a 1): baja rápido y sube suave al soltarla.
        // Discreto, en los grises de la app: la tecla apenas se hunde y cambia de tono
        let hundida = |n: i32, on: bool| -> f32 {
            let id = egui::Id::new(("piano_h_tecla", n));
            let antes: f32 = ctx.data(|d| d.get_temp(id)).unwrap_or(0.0);
            let dt = ctx.input(|i| i.stable_dt).min(0.05);
            let v = if on { (antes + dt / 0.05).min(1.0) } else { (antes - dt / 0.22).max(0.0) };
            ctx.data_mut(|d| d.insert_temp(id, v));
            v
        };
        let mut animando = false;
        let p = ui.painter();
        let alto_letra = (wkw * 0.42).clamp(9.0, 14.0);
        for k in 0..blancas {
            let n = nota_blanca(k);
            let r = Rect::from_min_size(Pos2::new(rect.left() + k as f32 * wkw, rect.top()), Vec2::new(wkw, rect.height()));
            let on = apretadas.contains(&(n as u8));
            let h = hundida(n, on);
            animando |= h > 0.0 && h < 1.0;
            let color = lerp_col(Color32::from_gray(238), Color32::from_gray(190), h);
            let r = Rect::from_min_max(r.min + Vec2::new(0.0, h * 3.0), r.max);
            p.rect_filled(r.shrink2(Vec2::new(0.5, 0.0)), CornerRadius { nw: 0, ne: 0, sw: 3, se: 3 }, color);
            if h > 0.0 {
                p.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width(), 6.0)), 0, Color32::from_black_alpha((70.0 * h) as u8));
            }
            p.vline(r.left(), r.y_range(), Stroke::new(1.0, Color32::from_gray(120)));
            if let Some(l) = letra_de(n) {
                p.text(Pos2::new(r.center().x, r.bottom() - 26.0), Align2::CENTER_CENTER, l, FontId::proportional(alto_letra), Color32::from_gray(if on { 45 } else { 110 }));
            }
            let es_do = n % 12 == 0;
            if es_do || wkw >= 34.0 {
                let nombre = if es_do { format!("C{}", n / 12 - 1) } else { ["C", "D", "E", "F", "G", "A", "B"][k % 7].to_string() };
                p.text(Pos2::new(r.center().x, r.bottom() - 10.0), Align2::CENTER_CENTER, nombre, FontId::proportional(if es_do { 11.0 } else { 9.5 }), Color32::from_gray(if es_do { 30 } else { 150 }));
            }
            if es_do {
                p.rect_filled(Rect::from_min_size(Pos2::new(r.left() + 3.0, r.bottom() - 3.0), Vec2::new(r.width() - 6.0, 3.0)), 1, ACCENT);
            }
        }
        for k in 0..blancas {
            if con_negra(k) {
                let n = nota_blanca(k) + 1;
                let on = apretadas.contains(&(n as u8));
                let h = hundida(n, on);
                animando |= h > 0.0 && h < 1.0;
                let r = negra_rect(k);
                let r = Rect::from_min_max(r.min, r.max + Vec2::new(0.0, h * 2.0));
                p.rect_filled(r, CornerRadius { nw: 0, ne: 0, sw: 3, se: 3 }, lerp_col(Color32::from_gray(14), Color32::from_gray(78), h));
                p.hline(r.left() + 1.0..=r.right() - 1.0, r.top() + 1.5, Stroke::new(1.0, lerp_col(Color32::from_gray(50), Color32::from_gray(170), h)));
                if let Some(l) = letra_de(n) {
                    p.text(Pos2::new(r.center().x, r.bottom() - 12.0), Align2::CENTER_CENTER, l, FontId::proportional(alto_letra * 0.9), Color32::from_gray(215));
                }
            }
        }
        // sombra arriba, como la tapa del piano
        p.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width(), 5.0)), 0, Color32::from_black_alpha(90));
        if animando {
            ctx.request_repaint();
        }
    }
}

/// Pianos e instrumentos de verdad para tocar en vivo:
/// (nombre, programa General MIDI de NN Banco, descripción, nivel, con sala de conciertos).
/// Son muestras grabadas de instrumentos reales (banco GeneralUser GS); el nivel iguala el volumen.
pub(super) const PIANOS_REALES: [(&str, u16, &str, f32, bool); 13] = [
    ("Gran concierto", 0, "Piano de cola en un teatro lleno: sala de conciertos grande, ancho y con mucho volumen", 5.0, true),
    ("Piano de cola (clásico)", 0, "Piano acústico de cola, tal cual, sin sala", 1.0, false),
    ("Piano brillante", 1, "Piano acústico con más agudos: corta mejor en la mezcla (pop, rock)", 1.0, false),
    ("Piano de bar", 3, "Piano vertical algo desafinado, como el de una cantina o un saloon", 1.1, false),
    ("Piano de cola eléctrico", 2, "Piano eléctrico de cuerdas (estilo Yamaha CP), de los 70 y 80", 0.9, false),
    ("Eléctrico", 4, "Piano eléctrico de lengüetas (Rhodes): suave, para soul, R&B y lo-fi", 2.2, false),
    ("Piano eléctrico FM", 5, "El piano eléctrico de los 80 (estilo DX7): brillante y de campana", 1.05, false),
    ("Clavecín", 6, "Clavecín barroco: cuerdas punteadas", 0.95, false),
    ("Clavinet", 7, "Clavinet: teclado funk, percusivo", 1.8, false),
    ("Vibráfono", 11, "Láminas de metal con motor: suave y con vibrato, para jazz y lo-fi", 1.0, false),
    ("Sitar", 104, "Sitar de la India: cuerdas que zumban", 0.8, false),
    ("Caja de música", 10, "Caja de música de cuerda: dulce y tintineante", 1.2, false),
    ("Kalimba", 108, "Piano de pulgar africano: láminas punteadas, cálido", 0.6, false),
];

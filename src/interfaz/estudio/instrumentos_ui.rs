//! Explorador de instrumentos: una sola ventana para agregar (o cambiar) el instrumento de un canal.
//! A la izquierda las categorías (Batería, Del estudio y las 16 familias de NN Banco), arriba un
//! buscador y a la derecha los sonidos en fichas del mismo tamaño. Tocar una ficha la hace sonar;
//! doble clic (o «Agregar») la usa. La ventana tiene tamaño fijo: cambiar de categoría no la mueve.
use super::*;
use crate::banco::{self, FAMILIAS, KIT};
use crate::dsp::Voice;
use crate::media::Buf;

/// Un sonido que se puede elegir.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Sonido {
    /// instrumento sintetizado del estudio
    Estudio(Inst),
    /// instrumento de NN Banco (0..127 o KIT)
    Banco(u16),
}

/// Para qué se abrió el explorador.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum ParaQue {
    /// canal nuevo en el Channel Rack
    #[default]
    Canal,
    /// canal nuevo con su pista en la playlist (desde «+ Añadir pista»)
    Pista,
    /// cambiar el instrumento de un canal que ya existe
    Cambiar(u32),
}

#[derive(Default)]
pub(super) struct NavInst {
    pub para: ParaQue,
    pub cat: usize,
    pub buscar: String,
    pub elegido: Option<Sonido>,
    /// vista previa esperando a que el banco termine de leerse
    pendiente: Option<Sonido>,
}

const CAT_BATERIA: usize = 0;
const CAT_ESTUDIO: usize = 1;
const N_CATS: usize = 2 + FAMILIAS.len();
/// los últimos instrumentos que agregaste (va arriba de todo)
const CAT_RECIENTES: usize = 100;
const MAX_RECIENTES: usize = 8;

/// Sonido guardado en los ajustes como texto: «b:27» (NN Banco) o «e:Kick» (del estudio).
fn a_texto(s: Sonido) -> String {
    match s {
        Sonido::Banco(p) => format!("b:{p}"),
        Sonido::Estudio(i) => format!("e:{}", i.name()),
    }
}

fn de_texto(t: &str) -> Option<Sonido> {
    if let Some(p) = t.strip_prefix("b:") {
        return p.parse().ok().filter(|p| *p <= KIT).map(Sonido::Banco);
    }
    let n = t.strip_prefix("e:")?;
    Inst::ALL.iter().copied().chain([Inst::Plugin]).find(|i| i.name() == n).map(Sonido::Estudio)
}

fn nombre_cat(c: usize) -> &'static str {
    match c {
        CAT_BATERIA => "Batería",
        CAT_ESTUDIO => "Del estudio",
        CAT_RECIENTES => "Recientes",
        _ => FAMILIAS[c - 2],
    }
}

fn nombre(s: Sonido) -> &'static str {
    match s {
        Sonido::Estudio(i) => i.name(),
        Sonido::Banco(p) => banco::nombre(p),
    }
}

fn detalle(s: Sonido) -> &'static str {
    match s {
        Sonido::Estudio(Inst::Synth) => "Sintetizador editable",
        Sonido::Estudio(Inst::Vocal) => "Graba tu voz",
        Sonido::Estudio(Inst::Sampler) => "Tu propio sonido",
        Sonido::Estudio(Inst::Audio) => "Grabar o importar audio",
        Sonido::Estudio(Inst::Plugin) => "Plugin CLAP o VST3",
        Sonido::Estudio(_) => "Sintetizado",
        Sonido::Banco(KIT) => "Batería completa",
        Sonido::Banco(_) => "NN Banco",
    }
}

/// Sonidos que no tienen vista previa (necesitan grabar o cargar algo).
fn sin_previa(s: Sonido) -> bool {
    matches!(s, Sonido::Estudio(Inst::Vocal | Inst::Sampler | Inst::Audio | Inst::Plugin))
}

fn categoria_de(s: Sonido) -> usize {
    match s {
        Sonido::Estudio(i) if i.is_drum() => CAT_BATERIA,
        Sonido::Estudio(_) => CAT_ESTUDIO,
        Sonido::Banco(KIT) => CAT_BATERIA,
        Sonido::Banco(p) => 2 + (p as usize / 8).min(FAMILIAS.len() - 1),
    }
}

/// Los sonidos de una categoría. Al cambiar el instrumento de un canal no se ofrecen los que
/// necesitan grabación o un archivo (voz, sampler, audio, plugin).
fn sonidos(cat: usize, cambiar: bool) -> Vec<Sonido> {
    match cat {
        CAT_BATERIA => {
            let mut v = vec![Sonido::Banco(KIT)];
            v.extend(Inst::ALL.iter().filter(|i| i.is_drum()).map(|i| Sonido::Estudio(*i)));
            v
        }
        CAT_ESTUDIO => {
            let mut v: Vec<Sonido> = [Inst::Rhodes, Inst::Pad, Inst::Bass, Inst::Bell, Inst::Synth].into_iter().map(Sonido::Estudio).collect();
            if !cambiar {
                v.extend([Inst::Vocal, Inst::Sampler, Inst::Audio].into_iter().map(Sonido::Estudio));
                #[cfg(windows)]
                v.push(Sonido::Estudio(Inst::Plugin));
            }
            v
        }
        c => {
            let f = (c - 2) as u16;
            (f * 8..f * 8 + 8).map(Sonido::Banco).collect()
        }
    }
}

/// Minúsculas y sin tildes, para buscar.
fn plano(t: &str) -> String {
    t.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

/// Audio corto para escuchar un sonido antes de elegirlo (mono).
fn previa(s: Sonido, sr: f32) -> Option<Vec<f32>> {
    let mut data = match s {
        Sonido::Banco(KIT) => {
            // un compás de ritmo: bombo, charles, caja, charles
            let n = [(0.0, 36), (0.0, 42), (0.25, 42), (0.5, 38), (0.5, 42), (0.75, 42), (0.875, 36), (1.0, 36), (1.0, 49)];
            let notas: Vec<(f32, f32, u8, f32)> = n.iter().map(|&(t, m)| (t, t + 0.1, m, 0.85)).collect();
            banco::tocar(KIT, &notas, 1.9, sr)?
        }
        Sonido::Banco(p) => {
            let fam = p / 8;
            let notas: Vec<(f32, f32, u8, f32)> = match fam {
                // bajos: grave
                4 => vec![(0.0, 0.4, 36, 0.85), (0.45, 0.85, 43, 0.85), (0.9, 1.5, 48, 0.85)],
                // percusión y efectos: un solo golpe
                14 | 15 => vec![(0.0, 0.8, 60, 0.85)],
                // el resto: un acorde arpegiado y sostenido
                _ => vec![(0.0, 1.4, 60, 0.8), (0.18, 1.4, 64, 0.8), (0.36, 1.4, 67, 0.8), (0.54, 1.4, 72, 0.8)],
            };
            banco::tocar(p, &notas, 2.2, sr)?
        }
        Sonido::Estudio(i) if sin_previa(s) => {
            let _ = i;
            return None;
        }
        Sonido::Estudio(i) => {
            let dur = 2.0f32;
            let mut out = vec![0f32; (dur * sr) as usize];
            let notas: Vec<(f32, f32, f32)> = if i.is_drum() {
                vec![(0.0, 60.0, 0.3), (0.5, 60.0, 0.3)]
            } else if i == Inst::Bass {
                vec![(0.0, 36.0, 0.4), (0.45, 43.0, 0.4), (0.9, 48.0, 0.6)]
            } else {
                vec![(0.0, 60.0, 1.2), (0.18, 64.0, 1.0), (0.36, 67.0, 0.8)]
            };
            for (k, (t0, m, len)) in notas.into_iter().enumerate() {
                let mut v = if i == Inst::Synth {
                    Voice::synth(0, 0, 0.85, m, len, SynthP::default(), 7 + k as u32, sr, None)
                } else {
                    Voice::new(0, i, 0, 0.85, m, len, 0.0, 1.0, 7 + k as u32, sr)
                };
                for x in out.iter_mut().skip((t0 * sr) as usize) {
                    *x += v.next(sr);
                }
            }
            out
        }
    };
    // a un volumen parejo entre sonidos
    let pico = data.iter().fold(0f32, |a, x| a.max(x.abs()));
    if pico > 1e-4 {
        let g = 0.6 / pico;
        data.iter_mut().for_each(|x| *x *= g);
    }
    // final suave (las notas largas no se cortan de golpe)
    let n = data.len();
    let f = (sr * 0.08) as usize;
    for k in 0..f.min(n) {
        data[n - 1 - k] *= k as f32 / f as f32;
    }
    Some(data)
}

impl StudioApp {
    /// Abre el explorador. Al cambiar el instrumento de un canal arranca en la categoría de ese canal.
    pub(super) fn abrir_instrumentos(&mut self, para: ParaQue) {
        banco::cargar_de_fondo();
        let actual = match para {
            ParaQue::Cambiar(id) => self.p.channel(id).map(|c| if c.inst == Inst::Banco { Sonido::Banco(c.gm) } else { Sonido::Estudio(c.inst) }),
            _ => None,
        };
        let hay_recientes = !self.settings.inst_recientes.is_empty();
        let n = &mut self.nav_inst;
        n.para = para;
        n.buscar.clear();
        n.pendiente = None;
        n.elegido = actual;
        if let Some(s) = actual {
            n.cat = categoria_de(s);
        } else if hay_recientes {
            // para agregar: primero lo que usaste hace poco
            n.cat = CAT_RECIENTES;
        } else if n.cat >= N_CATS {
            n.cat = 0;
        }
        self.open_win(Win::Instrumentos);
    }

    fn escuchar_sonido(&mut self, s: Sonido) {
        if sin_previa(s) {
            return;
        }
        if matches!(s, Sonido::Banco(_)) && banco::lista().is_none() {
            // el banco todavía se está leyendo: suena en cuanto esté
            banco::cargar_de_fondo();
            self.nav_inst.pendiente = Some(s);
            return;
        }
        let sr = 44_100f32;
        if let Some(data) = previa(s, sr) {
            self.cmd(Cmd::PreviewFile(Some(Arc::new(Buf { ch: 1, sr, data }))));
        }
    }

    /// Usa el sonido: canal nuevo (y pista) o cambia el del canal.
    fn usar_sonido(&mut self, s: Sonido) {
        let (inst, gm) = match s {
            Sonido::Estudio(i) => (i, 0),
            Sonido::Banco(p) => (Inst::Banco, p),
        };
        if inst == Inst::Banco {
            banco::cargar_de_fondo();
        }
        self.cmd(Cmd::PreviewFile(None));
        // a «Recientes» (el más nuevo primero, sin repetir)
        let t = a_texto(s);
        self.settings.inst_recientes.retain(|x| *x != t);
        self.settings.inst_recientes.insert(0, t);
        self.settings.inst_recientes.truncate(MAX_RECIENTES);
        self.save_settings();
        match self.nav_inst.para {
            ParaQue::Cambiar(id) => {
                self.snap();
                if let Some(c) = self.p.channel_mut(id) {
                    // si el canal se llamaba como su instrumento, toma el nombre del nuevo
                    let viejo = if c.inst == Inst::Banco { banco::nombre(c.gm) } else { c.inst.name() };
                    if c.name == viejo || c.name == Inst::Banco.name() {
                        c.name = nombre(s).to_string();
                    }
                    c.inst = inst;
                    c.gm = gm;
                    if inst == Inst::Lab && c.lab.modulos.is_empty() {
                        c.lab = crate::modular::Parche::fabrica(0);
                    }
                }
                self.cambios = true;
                self.msg = format!("Instrumento cambiado a «{}».", nombre(s));
                self.send();
            }
            para => {
                if self.p.channels.len() >= crate::engine::MAX_CH {
                    self.msg = "No caben más canales.".into();
                    return;
                }
                self.snap();
                let id = self.p.new_id();
                let mut c = Channel::new(id, inst);
                c.gm = gm;
                if inst == Inst::Banco {
                    c.name = nombre(s).to_string();
                }
                self.p.channels.push(c);
                self.sel_ch = id;
                if para == ParaQue::Pista {
                    let pista = self.p.tracks.len() as u32;
                    self.ensure_tracks(pista + 1);
                    self.p.tracks[pista as usize] = nombre(s).into();
                }
                self.msg = format!("«{}» agregado: tócalo con el teclado o ábrelo en el piano roll.", nombre(s));
                self.send();
                match inst {
                    Inst::Sampler => self.open_win(Win::Sampler(id)),
                    Inst::Plugin => self.open_win(Win::Inserts(id)),
                    _ => {}
                }
            }
        }
        self.wins.retain(|w| *w != Win::Instrumentos);
    }

    /// Teléfono: pantalla completa (no una ventana flotante encima de la barra). Devuelve false al cerrarla.
    pub(super) fn instrumentos_pantalla(&mut self, ctx: &egui::Context) -> bool {
        let r = ctx.content_rect();
        let mut abierto = true;
        egui::Area::new(egui::Id::new("inst_pantalla")).order(egui::Order::Foreground).fixed_pos(r.min).show(ctx, |ui| {
            Frame::new().fill(PANEL).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_min_size(r.size() - Vec2::new(28.0, 20.0));
                ui.set_max_size(r.size() - Vec2::new(28.0, 20.0));
                abierto = self.instrumentos_window(ui);
            });
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            abierto = false;
        }
        abierto && self.wins.contains(&Win::Instrumentos)
    }

    /// Contenido (ventana en la PC, pantalla completa en el teléfono). Devuelve false si se tocó «Cerrar».
    pub(super) fn instrumentos_window(&mut self, ui: &mut Ui) -> bool {
        let mut abierto = true;
        // vista previa que esperaba al banco
        if let Some(s) = self.nav_inst.pendiente {
            if banco::lista().is_some() {
                self.nav_inst.pendiente = None;
                self.escuchar_sonido(s);
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
        }
        let movil = self.plat.mobile;
        let pantalla = ui.ctx().content_rect();
        // tamaño fijo: así nada se mueve al cambiar de categoría o al buscar
        let _ = pantalla;
        let (ancho, alto) = if movil { (ui.available_width(), ui.available_height()) } else { (760.0, 470.0) };
        let cambiar = matches!(self.nav_inst.para, ParaQue::Cambiar(_));
        let alto_fila = if movil { 40.0 } else { 30.0 };
        let mut usar = None;
        let mut escuchar = None;
        ui.set_width(ancho);
        ui.set_height(alto);

        // buscador (en el teléfono, en la misma fila que el título y «Cerrar»)
        ui.horizontal(|ui| {
            if movil {
                if ui.add(egui::Button::new("Cerrar").min_size(Vec2::new(90.0, alto_fila))).clicked() {
                    abierto = false;
                }
                ui.add_space(6.0);
                let titulo = if cambiar { "Cambiar instrumento" } else { "Agregar instrumento" };
                ui.label(RichText::new(titulo).strong().size(16.0));
                ui.add_space(12.0);
            }
            let r = ui.add_sized([if movil { (ui.available_width() - 120.0).max(160.0) } else { ancho * 0.5 }, alto_fila - 4.0], egui::TextEdit::singleline(&mut self.nav_inst.buscar).hint_text("Buscar instrumento… (piano, guitarra, violín)"));
            if !self.nav_inst.buscar.is_empty() && ui.add_sized([alto_fila + 40.0, alto_fila - 4.0], egui::Button::new("Borrar")).clicked() {
                self.nav_inst.buscar.clear();
                r.request_focus();
            }
            if banco::lista().is_none() {
                ui.label(RichText::new("Cargando NN Banco…").small().color(DIM));
            }
        });
        ui.add_space(6.0);

        let buscar = plano(self.nav_inst.buscar.trim());
        let recientes: Vec<Sonido> = self.settings.inst_recientes.iter().filter_map(|t| de_texto(t)).filter(|s| !(cambiar && sin_previa(*s))).collect();
        if self.nav_inst.cat == CAT_RECIENTES && recientes.is_empty() {
            self.nav_inst.cat = 0;
        }
        let lista: Vec<Sonido> = if buscar.is_empty() && self.nav_inst.cat == CAT_RECIENTES {
            recientes.clone()
        } else if buscar.is_empty() {
            sonidos(self.nav_inst.cat, cambiar)
        } else {
            (0..N_CATS).flat_map(|c| sonidos(c, cambiar)).filter(|s| plano(nombre(*s)).contains(&buscar) || plano(nombre_cat(categoria_de(*s))).contains(&buscar)).collect()
        };

        let alto_abajo = alto_fila + 14.0;
        let alto_cuerpo = (ui.available_height() - alto_abajo).max(120.0);
        let ancho_cats = if movil { 170.0 } else { 190.0 };
        ui.horizontal_top(|ui| {
            // categorías
            ui.allocate_ui_with_layout(Vec2::new(ancho_cats, alto_cuerpo), Layout::top_down(Align::Min), |ui| {
                ui.set_min_size(Vec2::new(ancho_cats, alto_cuerpo));
                egui::ScrollArea::vertical().id_salt("inst_cats").auto_shrink([false, false]).show(ui, |ui| {
                    let cats: Vec<usize> = if recientes.is_empty() { (0..N_CATS).collect() } else { std::iter::once(CAT_RECIENTES).chain(0..N_CATS).collect() };
                    for c in cats {
                        let sel = buscar.is_empty() && self.nav_inst.cat == c;
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ancho_cats - 12.0, alto_fila), Sense::click());
                        let t = ui.ctx().animate_bool_with_time(resp.id.with("sel"), sel, 0.12);
                        let fondo = if sel {
                            lerp_col(Color32::from_gray(25), Color32::from_gray(58), t)
                        } else if resp.hovered() {
                            Color32::from_gray(36)
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter().rect_filled(r, 6, fondo);
                        let col = if sel { Color32::WHITE } else { Color32::from_gray(185) };
                        ui.painter().text(Pos2::new(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, nombre_cat(c), FontId::proportional(13.0), col);
                        if c == 1 || c == CAT_RECIENTES {
                            // raya entre los del estudio y las familias de NN Banco
                            ui.add_space(2.0);
                            let y = ui.cursor().top();
                            ui.painter().hline(r.left() + 6.0..=r.right() - 6.0, y, Stroke::new(1.0, LINE));
                            ui.add_space(5.0);
                        }
                        if resp.clicked() {
                            self.nav_inst.cat = c;
                            self.nav_inst.buscar.clear();
                        }
                    }
                });
            });
            ui.add_space(8.0);
            // fichas
            let ancho_fichas = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(ancho_fichas, alto_cuerpo), Layout::top_down(Align::Min), |ui| {
                ui.set_min_size(Vec2::new(ancho_fichas, alto_cuerpo));
                egui::ScrollArea::vertical().id_salt("inst_fichas").auto_shrink([false, false]).show(ui, |ui| {
                    if lista.is_empty() {
                        ui.add_space(20.0);
                        ui.label(RichText::new("No hay instrumentos con ese nombre.").color(DIM));
                        return;
                    }
                    let sep = 8.0;
                    let cols = ((ancho_fichas - 14.0 + sep) / (if movil { 160.0 } else { 170.0 } + sep)).floor().max(1.0) as usize;
                    let w = ((ancho_fichas - 14.0 + sep) / cols as f32 - sep).floor();
                    let h = if movil { 62.0 } else { 54.0 };
                    for fila in lista.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sep;
                            for s in fila {
                                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
                                let sel = self.nav_inst.elegido == Some(*s);
                                let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
                                let p = ui.painter();
                                let base = lerp_col(Color32::from_gray(30), Color32::from_gray(38), hov);
                                p.rect_filled(r, 8, if sel { Color32::from_gray(225) } else { base });
                                let (c1, c2) = if sel { (Color32::from_gray(15), Color32::from_gray(70)) } else { (Color32::from_gray(225), DIM) };
                                let txt = r.left() + 12.0;
                                p.text(Pos2::new(txt, r.top() + h * 0.36), Align2::LEFT_CENTER, nombre(*s), FontId::proportional(13.5), c1);
                                p.text(Pos2::new(txt, r.top() + h * 0.7), Align2::LEFT_CENTER, detalle(*s), FontId::proportional(10.5), c2);
                                if !sin_previa(*s) && (sel || hov > 0.01) {
                                    // triangulito de «escuchar»
                                    let c = Pos2::new(r.right() - 16.0, r.center().y);
                                    let a = if sel { Color32::from_gray(40) } else { Color32::from_gray(200).gamma_multiply(hov) };
                                    p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-4.0, -6.0), c + Vec2::new(6.0, 0.0), c + Vec2::new(-4.0, 6.0)], a, Stroke::NONE));
                                }
                                let resp = resp.on_hover_text(if sin_previa(*s) { "Doble clic para agregarlo" } else { "Clic: escuchar · doble clic: usarlo" });
                                if resp.double_clicked() {
                                    usar = Some(*s);
                                } else if resp.clicked() {
                                    self.nav_inst.elegido = Some(*s);
                                    escuchar = Some(*s);
                                }
                            }
                        });
                        ui.add_space(sep - ui.spacing().item_spacing.y);
                    }
                });
            });
        });

        // barra de abajo (siempre igual de alta)
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.set_height(alto_fila);
            let elegido = self.nav_inst.elegido;
            let texto = match elegido {
                Some(s) => format!("{} · {}", nombre(s), nombre_cat(categoria_de(s))),
                None => "Toca un instrumento para escucharlo".into(),
            };
            ui.label(RichText::new(texto).color(if elegido.is_some() { Color32::WHITE } else { DIM }));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let accion = if cambiar { "Usar este" } else { "Agregar" };
                if ui.add_enabled(elegido.is_some(), egui::Button::new(RichText::new(accion).strong()).min_size(Vec2::new(110.0, alto_fila))).clicked() {
                    usar = elegido;
                }
                if let Some(s) = elegido.filter(|s| !sin_previa(*s)) {
                    if ui.add(egui::Button::new("Escuchar").min_size(Vec2::new(90.0, alto_fila))).clicked() {
                        escuchar = Some(s);
                    }
                }
            });
        });
        if let Some(s) = escuchar {
            self.escuchar_sonido(s);
        }
        if let Some(s) = usar {
            self.usar_sonido(s);
        }
        if !abierto {
            self.cmd(Cmd::PreviewFile(None));
        }
        abierto
    }
}

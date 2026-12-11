//! Pistas: «+ Añadir pista» con tipos (voz, guitarra, bajo, instrumento, ritmos, sampler),
//! grupos de pistas, congelar canales, armar pistas para la grabación multipista y tocar
//! la guitarra o el bajo en vivo a través del amplificador del canal.
use super::*;
use crate::efectos::{EfectoP, TipoEfecto};
use crate::media::{self, Buf};

/// Tipos de pista nueva.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum TipoPista {
    Vacia,
    Voz,
    Guitarra,
    Bajo,
    Instrumento,
    Ritmos,
    Sampler,
}

const TIPOS: [(TipoPista, &str, &str); 7] = [
    (TipoPista::Voz, "Voz / audio", "Graba con el micrófono (con NN Tune y efectos de voz)"),
    (TipoPista::Guitarra, "Guitarra", "Conecta la guitarra y tócala con amplificador y pedales"),
    (TipoPista::Bajo, "Bajo", "Conecta el bajo y tócalo con su amplificador"),
    (TipoPista::Instrumento, "Instrumento", "Pianos, guitarras, cuerdas, sintes, batería… elige y escucha"),
    (TipoPista::Ritmos, "Caja de ritmos", "Bombo, caja y charles en la rejilla de pasos"),
    (TipoPista::Sampler, "Sampler", "Convierte cualquier sonido en un instrumento"),
    (TipoPista::Vacia, "Pista vacía", "Un carril libre en la playlist"),
];

fn efecto(t: TipoEfecto, p: [f32; 4], mezcla: f32) -> EfectoP {
    EfectoP { tipo: t, on: true, p, mezcla }
}

impl StudioApp {
    /// Menú de «+ Añadir pista».
    pub(super) fn menu_nueva_pista(&mut self, ctx: &egui::Context) {
        let Some((pos, abierto)) = self.menu_pista_nueva else { return };
        self.menu_pista_nueva = Some((pos, abierto + 1));
        let alto = if self.plat.mobile { 46.0 } else { 38.0 };
        let mut elegido = None;
        let mut cerrar = false;
        let area = egui::Area::new(egui::Id::new("menu_pista_nueva")).order(egui::Order::Foreground).fixed_pos(pos).constrain(true).show(ctx, |ui| {
            Frame::menu(ui.style()).inner_margin(Margin::same(10)).show(ui, |ui| {
                ui.set_width(300.0);
                ui.label(RichText::new("Nueva pista").strong().size(15.0));
                ui.add_space(4.0);
                for (t, nombre, ayuda) in TIPOS {
                    let r = ui.add(egui::Button::new(RichText::new(format!("{nombre}\n")).strong()).frame(false).min_size(Vec2::new(ui.available_width(), alto)).right_text(""));
                    ui.painter().text(Pos2::new(r.rect.left() + 8.0, r.rect.bottom() - 10.0), Align2::LEFT_CENTER, ayuda, FontId::proportional(10.5), DIM);
                    if r.clicked() {
                        elegido = Some(t);
                    }
                }
            });
        });
        if let Some(t) = elegido {
            if t == TipoPista::Instrumento {
                self.abrir_instrumentos(ParaQue::Pista);
            } else {
                self.nueva_pista(t);
            }
            cerrar = true;
        }
        let fuera = ctx.input(|i| i.pointer.any_pressed()) && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| !area.response.rect.contains(p));
        if cerrar || (fuera && abierto > 1) || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.menu_pista_nueva = None;
        }
    }

    /// Agrega un carril a la playlist y, según el tipo, su canal listo para usar.
    pub(super) fn nueva_pista(&mut self, t: TipoPista) {
        self.snap();
        let pista = self.p.tracks.len() as u32;
        self.ensure_tracks(pista + 1);
        if t == TipoPista::Vacia {
            self.send();
            return;
        }
        if self.p.channels.len() >= crate::engine::MAX_CH {
            self.msg = "No caben más canales.".into();
            self.send();
            return;
        }
        let id = self.p.new_id();
        let inst = match t {
            TipoPista::Voz | TipoPista::Guitarra | TipoPista::Bajo => Inst::Audio,
            TipoPista::Instrumento => Inst::Synth,
            TipoPista::Ritmos => Inst::Kick,
            _ => Inst::Sampler,
        };
        let mut c = Channel::new(id, inst);
        let nombre = match t {
            TipoPista::Voz => "Voz",
            TipoPista::Guitarra => "Guitarra",
            TipoPista::Bajo => "Bajo",
            TipoPista::Instrumento => "Instrumento",
            TipoPista::Ritmos => "Bombo",
            _ => "Sampler",
        };
        c.name = nombre.into();
        c.vol = 0.8;
        match t {
            TipoPista::Guitarra => {
                c.directo = 1;
                c.efectos = vec![
                    efecto(TipoEfecto::Overdrive, [0.35, 0.55, 0.5, 0.5], 1.0),
                    efecto(TipoEfecto::Amplificador, [0.45, 0.5, 0.55, 0.55], 1.0),
                    efecto(TipoEfecto::Gabinete, [0.6, 0.5, 0.2, 0.5], 1.0),
                    efecto(TipoEfecto::Resorte, [0.4, 0.45, 0.5, 0.5], 0.2),
                ];
                c.efectos[0].on = false;
            }
            TipoPista::Bajo => {
                c.directo = 2;
                c.efectos = vec![efecto(TipoEfecto::AmpBajo, [0.2, 0.55, 0.5, 0.45], 1.0), efecto(TipoEfecto::Gabinete, [0.9, 0.5, 0.1, 0.5], 1.0), efecto(TipoEfecto::Nivelador, [0.5, 0.0, 0.0, 0.0], 1.0)];
            }
            _ => {}
        }
        self.p.channels.push(c);
        self.sel_ch = id;
        self.p.tracks[pista as usize] = nombre.into();
        if matches!(t, TipoPista::Ritmos) {
            // un kit básico: bombo, caja y charles en el patrón actual
            for i in [Inst::Snare, Inst::Hat] {
                if self.p.channels.len() < crate::engine::MAX_CH {
                    let k = self.p.new_id();
                    self.p.channels.push(Channel::new(k, i));
                }
            }
        }
        self.send();
        self.msg = match t {
            TipoPista::Guitarra | TipoPista::Bajo => format!(
                "Pista «{nombre}» lista con su amplificador. Conecta el instrumento, elige la entrada en Ajustes y prende «Tocar en vivo» en el menú de la pista (⋮). Grabar: R."
            ),
            TipoPista::Voz => "Pista de voz lista: graba con R o con el botón Grabar.".into(),
            TipoPista::Instrumento => "Instrumento listo: tócalo con el teclado o ábrelo en el piano roll.".into(),
            TipoPista::Ritmos => "Caja de ritmos lista en el Channel Rack: marca los pasos.".into(),
            _ => "Sampler listo: arrastra un sonido o ábrelo con su botón NN Sampler.".into(),
        };
        match t {
            TipoPista::Sampler => self.open_win(Win::Sampler(id)),
            TipoPista::Guitarra | TipoPista::Bajo => self.open_win(Win::Efectos(id)),
            _ => {}
        }
    }

    /// El canal que se está tocando en vivo (guitarra o bajo): el que se graba o el elegido.
    pub(super) fn instrumento_sync(&self) {
        let ch = self.rec_track.as_ref().map(|r| r.ch).unwrap_or(self.sel_ch);
        let inst = self.p.channel(ch).filter(|c| c.directo > 0).map(|c| c.id).unwrap_or(0);
        self.status.monitor.instrumento.store(inst, Ordering::Relaxed);
    }

    /// Canales que suenan en la pista `t`: los de sus clips de audio y los de sus patrones.
    fn canales_de_pista(&self, t: u32) -> (Vec<u32>, Vec<u32>) {
        let mut audio: Vec<u32> = self.p.audio_clips.iter().filter(|c| c.track == t).map(|c| c.ch).collect();
        audio.sort();
        audio.dedup();
        let mut inst = vec![];
        for c in self.p.playlist.iter().filter(|c| c.track == t) {
            if let Some(p) = self.p.pattern(c.pat) {
                for (&ch, v) in &p.notes {
                    if !v.is_empty() {
                        inst.push(ch);
                    }
                }
                for (&ch, v) in &p.steps {
                    if v.iter().any(|x| *x > 0.0) {
                        inst.push(ch);
                    }
                }
            }
        }
        inst.sort();
        inst.dedup();
        inst.retain(|ch| self.p.channel(*ch).is_some_and(|c| c.congelado == 0 && c.inst != Inst::Audio));
        (audio, inst)
    }

    /// Partes extra del menú de una pista: grupo, multipista, tocar en vivo y congelar.
    pub(super) fn menu_pista_extra(&mut self, ui: &mut Ui, t: u32, cerrar: &mut bool) {
        let alto = if self.plat.mobile { 38.0 } else { 26.0 };
        let boton = |ui: &mut Ui, txt: &str| ui.add(egui::Button::new(txt).min_size(Vec2::new(ui.available_width(), alto))).clicked();
        ui.separator();
        // ---- grupo
        let g = self.p.pista(t as usize).grupo;
        if let Some(gr) = self.p.grupo(g).cloned() {
            ui.label(RichText::new(format!("Grupo «{}» · {} pistas", gr.nombre, self.p.pistas_del_grupo(g).len())).strong());
            let mut v = gr.vol;
            ui.horizontal(|ui| {
                ui.add_sized([86.0, alto], egui::Label::new(RichText::new("Vol. grupo").color(DIM)));
                let (cambio, empezo) = deslizador_vol(ui, &mut v, 1.5, 150.0, alto);
                if empezo {
                    self.snap();
                }
                if cambio {
                    if let Some(x) = self.p.grupo_mut(g) {
                        x.vol = v;
                    }
                    self.send();
                }
            });
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 8.0) / 2.0;
                if ui.add(egui::Button::selectable(gr.mute, "Silenciar grupo").min_size(Vec2::new(w, alto))).clicked() {
                    self.snap();
                    if let Some(x) = self.p.grupo_mut(g) {
                        x.mute = !x.mute;
                    }
                    self.send();
                }
                if ui.add(egui::Button::selectable(gr.solo, "Solo del grupo").min_size(Vec2::new(w, alto))).clicked() {
                    self.snap();
                    if let Some(x) = self.p.grupo_mut(g) {
                        x.solo = !x.solo;
                    }
                    self.send();
                }
            });
            if boton(ui, if gr.plegado { "Desplegar el grupo" } else { "Plegar el grupo (sus pistas en una fila)" }) {
                self.plegar_grupo(g);
                *cerrar = true;
            }
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 8.0) / 2.0;
                if ui.add(egui::Button::new("Sacar del grupo").min_size(Vec2::new(w, alto))).clicked() {
                    self.snap();
                    self.p.pista_mut(t as usize).grupo = 0;
                    self.limpiar_grupos();
                    self.send();
                    *cerrar = true;
                }
                if ui.add(egui::Button::new("Deshacer el grupo").min_size(Vec2::new(w, alto))).clicked() {
                    self.snap();
                    for p in self.p.pistas.iter_mut().filter(|p| p.grupo == g) {
                        p.grupo = 0;
                    }
                    self.limpiar_grupos();
                    self.send();
                    *cerrar = true;
                }
            });
        } else {
            let elegidas = self.pistas_elegidas();
            let varias = elegidas.len() > 1 && elegidas.contains(&t);
            let txt = if varias { format!("Crear grupo con las {} pistas elegidas", elegidas.len()) } else { "Crear grupo desde la pista".to_string() };
            if boton(ui, &txt) {
                self.snap();
                let id = self.p.new_id();
                let n = self.p.grupos.len() + 1;
                let color = PALETTE[(n + 3) % PALETTE.len()];
                self.p.grupos.push(GrupoP { id, nombre: format!("Grupo {n}"), vol: 1.0, mute: false, solo: false, plegado: false, color });
                let pistas = if varias { elegidas } else { vec![t] };
                for x in pistas {
                    self.p.pista_mut(x as usize).grupo = id;
                }
                self.send();
                self.msg = "Grupo creado: su volumen, silencio y solo valen para todas sus pistas. Agrega más pistas desde su menú (⋮).".into();
                *cerrar = true;
            }
            let otros: Vec<(u32, String)> = self.p.grupos.iter().map(|g| (g.id, g.nombre.clone())).collect();
            for (id, nombre) in otros {
                if boton(ui, &format!("Agregar al grupo «{nombre}»")) {
                    self.snap();
                    self.p.pista_mut(t as usize).grupo = id;
                    self.send();
                    *cerrar = true;
                }
            }
        }
        let (audio, inst) = self.canales_de_pista(t);
        // ---- grabación: armar (multipista), entrada y tocar en vivo
        for ch in audio.iter().copied() {
            let Some(c) = self.p.channel(ch).cloned() else { continue };
            ui.separator();
            ui.label(RichText::new(format!("«{}» — grabación", c.name)).small().color(DIM));
            ui.horizontal(|ui| {
                if ui.add(egui::Button::selectable(c.armado, "Armar (multipista)").min_size(Vec2::new(0.0, alto))).on_hover_text("Las pistas armadas graban todas a la vez, cada una desde su entrada").clicked() {
                    self.snap();
                    if let Some(x) = self.p.channel_mut(ch) {
                        x.armado = !x.armado;
                    }
                    self.send();
                }
                let txt = if c.entrada == 0 { "Entrada: la de Ajustes".to_string() } else { format!("Entrada: canal {}", c.entrada) };
                ui.menu_button(txt, |ui| {
                    for e in 0..=8u8 {
                        let t2 = if e == 0 { "La de Ajustes".to_string() } else { format!("Canal {e} de la interfaz") };
                        if ui.selectable_label(c.entrada == e, t2).clicked() {
                            if let Some(x) = self.p.channel_mut(ch) {
                                x.entrada = e;
                            }
                            self.cambios = true;
                            ui.close();
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                let tipos = [(0u8, "Voz"), (1, "Guitarra"), (2, "Bajo")];
                for (d, n) in tipos {
                    if ui.add(egui::Button::selectable(c.directo == d, n).min_size(Vec2::new(0.0, alto))).on_hover_text("Guitarra y bajo: te escuchas por el amplificador del canal y la toma no se nivela").clicked() && c.directo != d {
                        self.snap();
                        if let Some(x) = self.p.channel_mut(ch) {
                            x.directo = d;
                        }
                        self.send();
                    }
                }
            });
            if c.directo > 0 {
                let en_vivo = self.settings.escucharme && self.sel_ch == ch;
                if ui.add(egui::Button::selectable(en_vivo, "Tocar en vivo (escucharte por el amplificador)").min_size(Vec2::new(ui.available_width(), alto))).clicked() {
                    self.sel_ch = ch;
                    self.settings.escucharme = !en_vivo;
                    self.escucha_sync();
                    self.instrumento_sync();
                    self.msg = if en_vivo { "Dejaste de escucharte.".into() } else { "Tocando en vivo: lo que entra pasa por los efectos del canal. Usa auriculares para que no se acople.".into() };
                }
                if boton(ui, "Amplificador y pedales…") {
                    self.open_win(Win::Efectos(ch));
                    *cerrar = true;
                }
            }
        }
        // ---- congelar
        let congelados: Vec<(u32, String)> = self.p.channels.iter().filter(|c| c.congelado != 0 && self.p.audio_clips.iter().any(|a| a.ch == c.congelado && a.track == t)).map(|c| (c.id, c.name.clone())).collect();
        if !inst.is_empty() || !congelados.is_empty() {
            ui.separator();
        }
        for ch in inst {
            let nombre = self.p.channel(ch).map(|c| c.name.clone()).unwrap_or_default();
            if ui.add(egui::Button::new(format!("Congelar «{nombre}»")).min_size(Vec2::new(ui.available_width(), alto))).on_hover_text("Calcula su sonido una vez (con sus efectos) y lo deja como audio: ahorra procesador").clicked() {
                self.congelar_canal(ch);
                *cerrar = true;
            }
        }
        for (ch, nombre) in congelados {
            if boton(ui, &format!("Descongelar «{nombre}»")) {
                self.descongelar_canal(ch);
                *cerrar = true;
            }
        }
    }

    /// Quita los grupos que quedaron sin pistas.
    fn limpiar_grupos(&mut self) {
        let usados: Vec<u32> = self.p.pistas.iter().map(|p| p.grupo).collect();
        self.p.grupos.retain(|g| usados.contains(&g.id));
    }

    /// Congela un canal: calcula su sonido en la canción entera y lo pone como un clip de audio.
    pub(super) fn congelar_canal(&mut self, ch: u32) {
        if self.p.song_bars() == 0 {
            self.msg = "La playlist está vacía: no hay nada que congelar.".into();
            return;
        }
        let Some(c) = self.p.channel(ch).cloned() else { return };
        let mut q = self.p.clone();
        for x in q.channels.iter_mut() {
            x.solo = x.id == ch;
            x.mute = false;
        }
        let mut bank = self.bank();
        crate::media::ensure(&self.p, &self.plat.data_dir, &mut bank.files);
        let dir = self.plat.data_dir.join("audio");
        let tx = self.file_tx.clone();
        let ctx = self.ctx.clone();
        let nombre = c.name.clone();
        let pasos = self.p.song_bars() * spb();
        self.msg = format!("Congelando «{nombre}»…");
        std::thread::spawn(move || {
            let sr = 44_100f32;
            let pr = std::sync::atomic::AtomicU32::new(0);
            let ca = AtomicBool::new(false);
            let audio = crate::engine::render_song_with(&q, &bank, sr, &pr, &ca, &mut |e: &mut crate::engine::Engine| e.bypass_master = true);
            let r = (|| -> Result<(String, Buf, u32), String> {
                if audio.iter().all(|x| x.abs() < 1e-5) {
                    return Err("el canal no suena en la canción".into());
                }
                let b = Buf { ch: 2, sr, data: audio };
                let _ = std::fs::create_dir_all(&dir);
                let name = super::herramientas_ui::nombre_libre(&dir, &format!("{nombre} (congelado)"));
                media::write_wav(&dir.join(&name), &b).map_err(|e| e.to_string())?;
                Ok((name, b, pasos))
            })();
            let _ = tx.send(FileMsg::Congelado(ch, r));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub(super) fn congelado_listo(&mut self, ch: u32, r: Result<(String, Buf, u32), String>) {
        let (name, b, pasos) = match r {
            Ok(x) => x,
            Err(e) => {
                self.msg = format!("No se pudo congelar: {e}");
                return;
            }
        };
        let Some(c) = self.p.channel(ch).cloned() else { return };
        if self.p.channels.len() >= crate::engine::MAX_CH {
            self.msg = "No caben más canales.".into();
            return;
        }
        let bb = Arc::new(b);
        self.wave_peaks.insert(name.clone(), (Arc::new(bb.peaks(4000)), bb.secs()));
        self.files.insert(name.clone(), bb.clone());
        self.cmd(Cmd::File { key: name.clone(), buf: Some(bb) });
        self.snap();
        let aid = self.p.new_id();
        let mut a = Channel::new(aid, Inst::Audio);
        a.name = format!("{} (congelado)", c.name).chars().take(22).collect();
        a.vol = 1.0;
        self.p.channels.push(a);
        // va en una pista libre de punta a punta
        let track = self.free_track(0, pasos);
        self.ensure_tracks(track + 1);
        let id = self.p.new_id();
        self.p.audio_clips.push(AudioClip { id, ch: aid, track, start: 0, len: pasos, off: 0.0, takes: vec![name], active: 0, gain: 1.0, pitch: 0.0, bpm: 0.0, fade_in: 0.0, fade_out: 0.0, reverse: false });
        if let Some(x) = self.p.channel_mut(ch) {
            x.mute = true;
            x.congelado = aid;
        }
        self.send();
        self.msg = format!("«{}» congelado en la pista {}: ya no gasta procesador. Para editarlo, descongélalo desde el menú de esa pista.", c.name, track + 1);
    }

    pub(super) fn descongelar_canal(&mut self, ch: u32) {
        let Some(aid) = self.p.channel(ch).map(|c| c.congelado).filter(|a| *a != 0) else { return };
        self.snap();
        self.p.audio_clips.retain(|c| c.ch != aid);
        self.p.channels.retain(|c| c.id != aid);
        if let Some(x) = self.p.channel_mut(ch) {
            x.mute = false;
            x.congelado = 0;
        }
        self.send();
        self.msg = "Canal descongelado: vuelve a sonar en vivo y puedes editarlo.".into();
    }

    // ============================ grupos plegados ============================


    /// Posición (desde arriba de las pistas) y alto de cada fila de la playlist. Las pistas de un
    /// grupo plegado quedan todas en la fila de la primera (alto 0 las demás): sus clips se ven juntos.
    /// Al plegar o desplegar un grupo las filas viajan de su lugar viejo al nuevo en 180 ms.
    pub(super) fn filas_pl(&self) -> Vec<(f32, f32)> {
        let destino = self.filas_destino();
        let Some((antes, t0)) = &self.filas_anim else { return destino };
        let k = t0.elapsed().as_secs_f32() / PLEGAR_S;
        if k >= 1.0 || antes.len() != destino.len() {
            return destino;
        }
        // como un acordeón: cada fila queda justo debajo de la anterior y su alto va cambiando;
        // la que se pliega se queda en su lugar y la de abajo sube tapándola (no pisa a la primera
        // del grupo, que se dibuja antes)
        let k = movimiento::salida(k);
        let mut y = 0.0;
        antes
            .iter()
            .zip(&destino)
            .map(|(a, b)| {
                let h = a.1 + (b.1 - a.1) * k;
                let f = (y, h);
                y += h;
                f
            })
            .collect()
    }

    /// ¿Las filas se están moviendo (plegar/desplegar un grupo)?
    pub(super) fn filas_animando(&self) -> bool {
        self.filas_anim.as_ref().is_some_and(|(_, t0)| t0.elapsed().as_secs_f32() < PLEGAR_S)
    }

    /// Filas sin animación: dónde quedan una vez plegados/desplegados los grupos.
    fn filas_destino(&self) -> Vec<(f32, f32)> {
        let n = self.p.tracks.len();
        let mut v = Vec::with_capacity(n);
        let mut y = 0.0;
        // y de la primera pista visible de cada grupo plegado
        let mut primera: Vec<(u32, f32)> = vec![];
        for t in 0..n {
            let g = self.p.pista(t).grupo;
            let plegado = self.p.grupo(g).is_some_and(|g| g.plegado);
            if plegado {
                if let Some((_, y0)) = primera.iter().find(|(id, _)| *id == g) {
                    v.push((*y0, 0.0));
                    continue;
                }
                primera.push((g, y));
            }
            v.push((y, TH));
            y += TH;
        }
        v
    }

    /// Alto total de las filas.
    pub(super) fn alto_pl(filas: &[(f32, f32)]) -> f32 {
        filas.iter().map(|f| f.1).sum()
    }

    /// Pista bajo una altura `dy` (desde arriba de las pistas).
    pub(super) fn pista_en(filas: &[(f32, f32)], dy: f32) -> u32 {
        let mut ult = 0;
        for (t, (y, h)) in filas.iter().enumerate() {
            if *h <= 0.0 {
                continue;
            }
            ult = t;
            if dy < y + h {
                return t as u32;
            }
        }
        ult as u32
    }

    /// Arriba de la fila de la pista `t` (desde arriba de las pistas).
    pub(super) fn fila_y(&self, t: u32) -> f32 {
        self.filas_pl().get(t as usize).map(|f| f.0).unwrap_or(t as f32 * TH)
    }

    /// Pliega o despliega un grupo.
    pub(super) fn plegar_grupo(&mut self, id: u32) {
        self.filas_anim = Some((self.filas_pl(), Instant::now()));
        let n = self.p.pistas_del_grupo(id).len();
        if let Some(g) = self.p.grupo_mut(id) {
            g.plegado = !g.plegado;
            self.msg = if g.plegado { format!("Grupo «{}» plegado: sus {n} pistas se ven en una fila", g.nombre) } else { format!("Grupo «{}» desplegado", g.nombre) };
        }
        self.cambios = true;
    }
}

/// Duración del plegado/desplegado de un grupo (segundos).
const PLEGAR_S: f32 = 0.18;

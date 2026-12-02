//! Tutorial interactivo: resalta la parte real de la interfaz, oscurece el resto, apunta con una
//! tarjeta y pide hacer la acción (poner golpes, reproducir, escribir notas…) para seguir.
use super::*;

/// Blanco perla: el color del tutorial (recuadro, círculo, destello y puntitos).
const PERLA: Color32 = Color32::from_rgb(242, 236, 226);

/// Cuadritos del bombo que marca el tutorial (pasos 1, 11 y 14 del compás).
const GUIA_KICK: [usize; 3] = [0, 10, 13];
/// Notas de la melodía que marca el tutorial: (paso, largo, nota) → Fa, Solb, Reb.
const GUIA_NOTAS: [(u32, u32, u8); 3] = [(0, 4, 65), (4, 4, 66), (8, 8, 61)];

/// Qué tiene que hacer el usuario en cada paso.
#[derive(Clone, Copy, PartialEq)]
enum Accion {
    /// solo leer: la bienvenida y el cierre (con su botón «Empezar»)
    Leer,
    /// poner golpes en la fila de batería
    Golpes,
    Reproducir,
    AbrirPiano,
    Notas,
    ColocarPatron,
    Cancion,
    AbrirNavegador,
    AbrirMixer,
    AbrirPads,
    AbrirExportar,
}

/// Cuánto se queda a la vista el «¡bien!» de un paso cumplido antes de pasar solo al siguiente.
const ESPERA_BIEN: f32 = 1.4;
/// Fundido de salida del contenido de la tarjeta antes de cambiar de paso.
const SALIDA: f32 = 0.28;
/// Fundido de entrada del contenido del paso nuevo.
const ENTRADA: f32 = 0.45;

struct Paso {
    /// parte de la interfaz que se resalta ("" = tarjeta centrada)
    zona: &'static str,
    titulo: &'static str,
    texto: &'static str,
    accion: Accion,
    /// qué decir cuando ya lo hizo
    bien: &'static str,
    /// en el teléfono (con los dedos se hace distinto); "" = igual que en la PC
    texto_cel: &'static str,
    bien_cel: &'static str,
}

impl Paso {
    fn texto(&self, movil: bool) -> &'static str {
        if movil && !self.texto_cel.is_empty() { self.texto_cel } else { self.texto }
    }
    fn bien(&self, movil: bool) -> &'static str {
        if movil && !self.bien_cel.is_empty() { self.bien_cel } else { self.bien }
    }
}

const PASOS: [Paso; 12] = [
    Paso {
        zona: "",
        titulo: "Bienvenido a NoName Studio",
        texto: "Hagamos tu primer beat. Son dos minutos.",
        accion: Accion::Leer,
        bien: "",
        texto_cel: "",
        bien_cel: "",
    },
    Paso {
        zona: "kick",
        titulo: "Pon golpes de bombo",
        texto: "Haz clic en 3 cuadritos.",
        accion: Accion::Golpes,
        bien: "¡Ya tienes ritmo!",
        texto_cel: "Toca 3 cuadritos.",
        bien_cel: "",
    },
    Paso {
        zona: "play",
        titulo: "Dale play",
        texto: "O pulsa Espacio.",
        accion: Accion::Reproducir,
        bien: "Suena en bucle mientras editas.",
        texto_cel: "Toca reproducir.",
        bien_cel: "",
    },
    Paso {
        zona: "melo",
        titulo: "Abre el Piano Roll",
        texto: "Haz clic en NN Wave.",
        accion: Accion::AbrirPiano,
        bien: "Aquí escribes melodías.",
        texto_cel: "Toca NN Wave.",
        bien_cel: "",
    },
    Paso {
        zona: "roll",
        titulo: "Escribe 3 notas",
        texto: "Clic pone una nota, clic derecho la borra.",
        accion: Accion::Notas,
        bien: "¡Ya tienes melodía!",
        texto_cel: "Toca la cuadrícula para poner notas.",
        bien_cel: "",
    },
    Paso {
        zona: "playlist",
        titulo: "Arma la canción",
        texto: "Doble clic en un carril pone tu patrón. Pon 2.",
        accion: Accion::ColocarPatron,
        bien: "Arrástralos para moverlos.",
        texto_cel: "Toca dos veces un carril para poner tu patrón. Pon 2.",
        bien_cel: "Mantén uno apretado para moverlo.",
    },
    Paso {
        zona: "song",
        titulo: "Escucha todo",
        texto: "Pulsa SONG y luego play.",
        accion: Accion::Cancion,
        bien: "Enter cambia entre PAT y SONG.",
        texto_cel: "",
        bien_cel: "Así suena tu canción completa.",
    },
    Paso {
        zona: "browser",
        titulo: "Tus sonidos",
        texto: "Abre el Navegador.",
        accion: Accion::AbrirNavegador,
        bien: "Arrastra tus audios a la Playlist.",
        texto_cel: "",
        bien_cel: "Toca dos veces un audio para usarlo.",
    },
    Paso {
        zona: "mixer",
        titulo: "El Mixer",
        texto: "Ábrelo.",
        accion: Accion::AbrirMixer,
        bien: "Volumen y efectos de cada canal.",
        texto_cel: "",
        bien_cel: "",
    },
    Paso {
        zona: "pads",
        titulo: "Los Pads",
        texto: "Ábrelos.",
        accion: Accion::AbrirPads,
        bien: "Aquí tocas batería y acordes en vivo.",
        texto_cel: "",
        bien_cel: "",
    },
    Paso {
        zona: "export",
        titulo: "Exporta",
        texto: "Abre Exportar.",
        accion: Accion::AbrirExportar,
        bien: "MP3, WAV, stems o MIDI. Se guarda en tu Escritorio.",
        texto_cel: "Toca Exportar.",
        bien_cel: "MP3, WAV, stems o MIDI. Se guarda en Música > NoName Studio.",
    },
    Paso {
        zona: "",
        titulo: "¡A producir!",
        texto: "Puedes repetir esto en Archivo > Ver tutorial.",
        accion: Accion::Leer,
        bien: "",
        texto_cel: "",
        bien_cel: "",
    },
];

impl StudioApp {
    /// Registra dónde está una parte de la interfaz este cuadro (para resaltarla).
    pub(super) fn tut_mark(&mut self, zona: &'static str, r: Rect) {
        if self.tut.is_some() && r.is_positive() {
            self.tut_rects.insert(zona, r);
        }
    }

    fn kick_id(&self) -> Option<u32> {
        self.p.channels.iter().find(|c| c.inst == Inst::Kick).or(self.p.channels.iter().find(|c| c.inst.is_drum())).map(|c| c.id)
    }
    pub(super) fn tut_melo_id(&self) -> Option<u32> {
        self.p.channels.iter().find(|c| c.inst == Inst::Synth).or(self.p.channels.iter().find(|c| c.inst.melodic())).map(|c| c.id)
    }
    pub(super) fn tut_kick_id(&self) -> Option<u32> {
        self.kick_id()
    }
    /// Cantidad que se mide en el paso (golpes, notas, clips) para saber si ya lo hizo.
    fn tut_cuenta(&self, a: Accion) -> usize {
        let pat = self.cur_pat();
        match a {
            Accion::Golpes => self.kick_id().and_then(|k| pat.steps.get(&k)).map(|v| v.iter().filter(|x| **x > 0.0).count()).unwrap_or(0),
            Accion::Notas => self.tut_melo_id().and_then(|m| pat.notes.get(&m)).map(|v| v.len()).unwrap_or(0),
            Accion::ColocarPatron => self.p.playlist.len(),
            _ => 0,
        }
    }
    fn tut_hecho(&self, i: usize) -> bool {
        let a = PASOS[i].accion;
        match a {
            Accion::Leer => true,
            Accion::Golpes => self.tut_cuenta(a) >= self.tut_base + 3,
            Accion::Reproducir => self.playing(),
            Accion::AbrirPiano => self.view == View::Roll,
            Accion::Notas => self.tut_cuenta(a) >= self.tut_base + 3,
            Accion::ColocarPatron => self.tut_cuenta(a) >= self.tut_base + 2,
            Accion::Cancion => self.song_mode && self.playing(),
            Accion::AbrirNavegador => self.left_tab == 1,
            Accion::AbrirMixer => self.view == View::Mixer,
            Accion::AbrirPads => self.view == View::Pads,
            Accion::AbrirExportar => self.tut_export,
        }
    }

    /// Prepara la pantalla para que la parte del paso esté a la vista.
    pub(super) fn tut_mostrar(&mut self, i: usize) {
        let i = i.min(PASOS.len() - 1);
        self.tut = Some(i);
        self.tut_base = self.tut_cuenta(PASOS[i].accion);
        self.tut_ok = false;
        self.tut_falso = false;
        self.tut_export = false;
        let compact = self.plat.mobile;
        // los pasos de reproducir empiezan con todo detenido: si no, se cumplirían solos al entrar
        if matches!(PASOS[i].accion, Accion::Reproducir | Accion::Cancion) && self.playing() && self.rec_track.is_none() {
            self.stop();
        }
        match PASOS[i].accion {
            Accion::Golpes | Accion::Reproducir => {
                self.view = View::Rack;
                if let Some(k) = self.kick_id() {
                    self.sel_ch = k;
                }
            }
            Accion::AbrirPiano => {
                self.view = View::Rack;
            }
            Accion::Notas => {
                if let Some(m) = self.tut_melo_id() {
                    self.sel_ch = m;
                }
                self.view = View::Roll;
                self.roll_center = true;
            }
            Accion::ColocarPatron | Accion::Cancion => {
                self.show_playlist = true;
                self.left_tab = 0;
                if compact {
                    self.view = View::Playlist;
                }
            }
            Accion::AbrirNavegador => {
                self.show_playlist = true;
                self.left_tab = 0;
                if compact {
                    self.view = View::Playlist;
                }
            }
            Accion::AbrirMixer => {
                if self.view == View::Mixer {
                    self.view = View::Rack;
                }
            }
            Accion::AbrirPads => {
                if self.view == View::Pads {
                    self.view = View::Rack;
                }
            }
            Accion::AbrirExportar => {
                // los Pads a pantalla completa pueden tapar la barra de arriba
                if self.view == View::Pads {
                    self.view = View::Rack;
                }
            }
            Accion::Leer => {}
        }
        // en la PC el Piano Roll y el Mixer tapan lo demás: si el paso señala otra cosa
        // (Playlist, SONG, Navegador, Exportar…) se vuelve a la vista principal para que se vea
        if !compact && matches!(self.view, View::Roll | View::Mixer) && !matches!(PASOS[i].accion, Accion::Notas | Accion::AbrirMixer) {
            self.view = View::Rack;
        }
    }

    fn tut_terminar(&mut self) {
        self.tut = None;
        self.tut_guia = false;
        self.left_tab = 0;
        if !self.settings.tutorial_done {
            self.settings.tutorial_done = true;
            self.save_settings();
        }
        self.msg = "¡A producir! Espacio reproduce · Enter cambia entre patrón y canción.".into();
    }

    /// Cuadritos que el tutorial marca en la fila `ch` (solo en el paso de los golpes, con su base).
    pub(super) fn tut_guia_golpes(&self, ch: u32) -> &'static [usize] {
        match self.tut {
            Some(i) if self.tut_guia && !self.tut_ok && PASOS[i].accion == Accion::Golpes && self.kick_id() == Some(ch) => &GUIA_KICK,
            _ => &[],
        }
    }

    /// Notas que el tutorial marca en el Piano Roll del canal `ch`.
    pub(super) fn tut_guia_notas(&self, ch: u32) -> &'static [(u32, u32, u8)] {
        match self.tut {
            Some(i) if self.tut_guia && !self.tut_ok && PASOS[i].accion == Accion::Notas && self.tut_melo_id() == Some(ch) => &GUIA_NOTAS,
            _ => &[],
        }
    }

    /// Dibuja una marca que late (perla) sobre un cuadrito o una nota que hay que tocar.
    pub(super) fn tut_marca(&self, ctx: &egui::Context, painter: &egui::Painter, r: Rect) {
        let t = ctx.input(|i| i.time) as f32;
        let latido = (0.5 + 0.5 * (t * 4.0).sin()).clamp(0.0, 1.0);
        painter.rect_filled(r, 3, PERLA.gamma_multiply(0.12 + 0.18 * latido));
        painter.rect_stroke(r.expand(1.0 + 1.5 * latido), 4, Stroke::new(1.5, PERLA.gamma_multiply(0.5 + 0.5 * latido)), StrokeKind::Outside);
        ctx.request_repaint();
    }

    /// Al empezar el tutorial con un proyecto vacío, arma la base oscura (si ya hay algo hecho no
    /// toca nada: así nunca se pierde trabajo).
    pub(super) fn tut_preparar_base(&mut self) {
        let vacio = self.p.playlist.is_empty()
            && self.p.audio_clips.is_empty()
            && self.p.patterns.iter().all(|pt| pt.steps.values().all(|v| v.iter().all(|x| *x <= 0.0)) && pt.notes.values().all(|v| v.is_empty()));
        self.tut_guia = vacio;
        if vacio {
            self.p = crate::templates::tutorial_oscuro();
            self.fix_selection();
            self.send();
            self.plugins_reload_all();
            self.proj_path = None;
            self.cambios = false;
            self.msg = "Base de trap oscuro lista: sigue las marcas.".into();
        }
    }

    /// Texto del paso: con la base del tutorial, los golpes y las notas apuntan a las marcas.
    fn tut_texto(&self, i: usize) -> &'static str {
        let movil = self.plat.mobile;
        match PASOS[i].accion {
            Accion::Golpes if self.tut_guia => if movil { "Toca los 3 cuadritos que laten." } else { "Haz clic en los 3 cuadritos que laten." },
            Accion::Notas if self.tut_guia => if movil { "Toca las 3 notas que laten." } else { "Haz clic en las 3 notas que laten." },
            _ => PASOS[i].texto(movil),
        }
    }

    /// Meta del paso (cuántos golpes, notas o bloques hacen falta) y cuántos lleva.
    fn tut_progreso(&self, i: usize) -> Option<(usize, usize)> {
        let a = PASOS[i].accion;
        let meta = match a {
            Accion::Golpes | Accion::Notas => 3,
            Accion::ColocarPatron => 2,
            _ => return None,
        };
        Some((self.tut_cuenta(a).saturating_sub(self.tut_base).min(meta), meta))
    }

    pub(super) fn tutorial(&mut self, ctx: &egui::Context) {
        let Some(i) = self.tut else {
            self.tut_rects.clear();
            return;
        };
        let i = i.min(PASOS.len() - 1);
        let paso = &PASOS[i];
        let ahora = ctx.input(|inp| inp.time);
        let t = ahora as f32;
        let id_ok = egui::Id::new("tut_ok_t");
        if !self.tut_ok && paso.accion != Accion::Leer {
            // solo cuenta si el usuario lo hizo durante este paso: primero hay que ver la tarea sin
            // hacer (así un paso nunca se salta solo al entrar)
            if !self.tut_hecho(i) {
                self.tut_falso = true;
            } else if self.tut_falso {
                self.tut_ok = true;
                // momento en que se cumplió el paso: destello y, al rato, pasa solo al siguiente
                ctx.data_mut(|d| d.insert_temp(id_ok, ahora));
            }
        }
        // cuánto pasó desde que se cumplió (None = todavía no)
        let desde_ok: Option<f32> = if self.tut_ok {
            Some(ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id_ok, || ahora)))
                .map(|t0| (ahora - t0).max(0.0) as f32)
        } else {
            None
        };
        // tras mostrar el «¡bien!», el contenido se desvanece y se cambia de paso
        let k_salida = desde_ok.map(|d| movimiento::suave((d - ESPERA_BIEN) / SALIDA)).unwrap_or(0.0);
        let pasar_solo = desde_ok.is_some_and(|d| d >= ESPERA_BIEN + SALIDA);
        ctx.request_repaint_after(Duration::from_millis(16));
        let screen = ctx.content_rect();

        // cuándo arrancó el tutorial (fundido de entrada) y cuándo empezó este paso (el texto entra
        // con fundido): si no se dibujó en el cuadro anterior, recién empieza
        let cuadro = ctx.cumulative_pass_nr();
        let inicio = ctx.data_mut(|d| {
            let e = d.get_temp_mut_or_insert_with(egui::Id::new("tut_inicio"), || (ahora, cuadro));
            if e.1 + 1 < cuadro {
                e.0 = ahora;
            }
            e.1 = cuadro;
            e.0
        });
        let entra = movimiento::suave(((ahora - inicio) as f32) / 0.5);
        let paso_t0 = ctx.data_mut(|d| {
            let e = d.get_temp_mut_or_insert_with(egui::Id::new("tut_paso_t"), || (i, ahora));
            if e.0 != i {
                *e = (i, ahora);
            }
            e.1
        });
        // el texto nuevo entra un poco después de que la tarjeta empieza a viajar
        let k_texto = movimiento::suave(((ahora - paso_t0) as f32 - 0.08) / ENTRADA) * (1.0 - k_salida);

        // ---- dónde va el recuadro: la zona del paso; si el paso no tiene zona, rodea la tarjeta;
        // si la zona todavía no se dibujó (cambio de vista), se queda donde estaba. Nunca desaparece.
        let id_tarjeta = egui::Id::new("tut_tarjeta");
        let ancho = (screen.width() - 32.0).min(430.0).max(200.0);
        let tam_tarjeta = ctx.memory(|m| m.area_rect(id_tarjeta)).map(|r| r.size()).unwrap_or(Vec2::new(ancho + 32.0, 230.0));
        let id_ultima = egui::Id::new("tut_ultima_zona");
        // «Escucha todo» va en dos tiempos: primero señala SONG y, ya en modo canción, viaja a play
        let zona = if paso.accion == Accion::Cancion && self.song_mode { "play" } else { paso.zona };
        let zona_real = if zona.is_empty() { None } else { self.tut_rects.get(zona).copied().map(|r| r.expand(6.0).intersect(screen)) };
        if let Some(z) = zona_real {
            ctx.data_mut(|d| d.insert_temp(id_ultima, z));
        }
        let zona_destino = if zona.is_empty() { None } else { zona_real.or_else(|| ctx.data(|d| d.get_temp::<Rect>(id_ultima))) };

        // tarjeta: debajo de la zona si cabe, si no encima, si no en una esquina; sin zona, al centro
        let tarjeta_destino = match zona_destino {
            None => Rect::from_center_size(screen.center(), tam_tarjeta),
            Some(r) => {
                let x = (r.center().x - tam_tarjeta.x / 2.0).clamp(screen.left() + 16.0, (screen.right() - tam_tarjeta.x - 16.0).max(screen.left() + 16.0));
                if r.bottom() + 22.0 + tam_tarjeta.y < screen.bottom() {
                    Rect::from_min_size(Pos2::new(x, r.bottom() + 22.0), tam_tarjeta)
                } else if r.top() - 22.0 - tam_tarjeta.y > screen.top() {
                    Rect::from_min_size(Pos2::new(x, r.top() - 22.0 - tam_tarjeta.y), tam_tarjeta)
                } else {
                    Rect::from_min_size(screen.right_bottom() - tam_tarjeta - Vec2::new(16.0, 40.0), tam_tarjeta)
                }
            }
        };
        let hueco_destino = zona_destino.unwrap_or(tarjeta_destino.expand(10.0));
        // el recuadro viaja con un resorte suave y la tarjeta lo sigue un poco más perezosa
        let hueco = movimiento::rect_suave(ctx, egui::Id::new("tut_hueco"), hueco_destino, 0.55, false);
        let tarjeta = movimiento::rect_suave(ctx, egui::Id::new("tut_tarjeta_mov"), tarjeta_destino, 0.65, false);

        // destello al cumplir un paso: el recuadro se engrosa y brilla (subida y bajada suaves, 0,6 s)
        let destello = desde_ok.map(|d| (movimiento::suave(d / 0.6) * std::f32::consts::PI).sin().max(0.0)).unwrap_or(0.0);
        // ---- recuadro que late alrededor de la zona (o de la tarjeta)
        let capa = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("tut_borde")));
        let col = PERLA;
        // latido lento: una respiración cada ~3 s, entre 0 y 1
        let latido = 0.5 + 0.5 * (t * 2.0).sin();
        let a = ((0.55 + 0.35 * latido) * entra).max(0.0);
        capa.rect_stroke(hueco, 8, Stroke::new(2.0 + 1.5 * destello, col.gamma_multiply((a + 0.4 * destello).clamp(0.0, 1.0))), StrokeKind::Outside);
        capa.rect_stroke(hueco.expand(3.0 + 3.0 * latido + 4.0 * destello), 10, Stroke::new(1.0, col.gamma_multiply((a * 0.35 * (1.0 - 0.5 * latido) + 0.3 * destello).clamp(0.0, 1.0))), StrokeKind::Outside);

        // ---- «toca aquí»: círculos que se expanden en el centro de la zona mientras falte hacerlo
        // con la base del tutorial los golpes y las notas tienen sus propias marcas: sin círculo
        let con_marcas = self.tut_guia && matches!(paso.accion, Accion::Golpes | Accion::Notas);
        let falta = paso.accion != Accion::Leer && !self.tut_ok && !con_marcas;
        if falta && zona_destino.is_some() {
            let c = hueco.center();
            // ondas lentas que se abren frenando y se apagan con suavidad
            for k in 0..2 {
                let fase = (t * 0.6 + k as f32 * 0.5).fract();
                let r = 8.0 + 30.0 * movimiento::salida(fase);
                let alfa = ((1.0 - fase) * (1.0 - fase) * 0.8 * entra).max(0.0);
                capa.circle_stroke(c, r, Stroke::new(1.5, PERLA.gamma_multiply(alfa)));
            }
            capa.circle_filled(c, 5.5 + 0.8 * latido, PERLA.gamma_multiply(0.95 * entra));
        }

        // ---- tarjeta
        let mut ir: Option<usize> = None;
        let mut fin = false;
        let n = PASOS.len();
        let hecho = self.tut_ok;
        let progreso = self.tut_progreso(i);
        // al cumplir, la tarjeta crece apenas (1,0 → 1,02 → 1,0) al ritmo del destello
        let brillo = destello;
        let resp_tarjeta = egui::Area::new(id_tarjeta).order(egui::Order::Tooltip).fixed_pos(tarjeta.min).show(ctx, |ui| {
            ui.multiply_opacity(entra);
            Frame::new()
                .fill(PANEL)
                .corner_radius(12)
                .inner_margin(Margin::same(16))
                .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(150) })
                .show(ui, |ui| {
                    ui.set_width(ancho);
                    // barra de progreso que se llena al avanzar
                    if i > 0 && i + 1 < n {
                        let total = (n - 2) as f32;
                        let lleno = ui.ctx().animate_value_with_time(egui::Id::new("tut_barra"), i as f32 / total, 0.4);
                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
                        ui.painter().rect_filled(r, 2, Color32::from_gray(45));
                        ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * lleno, r.height())), 2, PERLA);
                        ui.add_space(8.0);
                    }
                    // el contenido del paso entra subiendo 6 px con fundido (y sale con fundido)
                    ui.multiply_opacity(k_texto);
                    ui.add_space(if k_salida > 0.0 { 0.0 } else { 6.0 * (1.0 - k_texto) });
                    if paso.zona.is_empty() && i == 0 {
                        ui.vertical_centered(|ui| {
                            if let Some(tx) = &self.logo {
                                // el logo se mece despacio en la bienvenida
                                let giro = (t * 0.6).sin() * 0.08;
                                ui.add(egui::Image::new(tx).fit_to_exact_size(Vec2::splat(64.0)).rotate(giro, Vec2::splat(0.5)));
                            }
                            ui.label(RichText::new("NoName Studio").strong().size(15.0).color(Color32::WHITE));
                        });
                    }
                    ui.label(RichText::new(paso.titulo).strong().size(18.0).color(Color32::WHITE));
                    ui.add_space(4.0);
                    ui.label(RichText::new(self.tut_texto(i)).size(13.5).color(Color32::from_gray(221)));
                    if paso.accion != Accion::Leer {
                        ui.add_space(8.0);
                        // puntitos que se llenan con cada golpe, nota o bloque
                        if let Some((lleva, meta)) = progreso {
                            ui.horizontal(|ui| {
                                for k in 0..meta {
                                    let si = k < lleva;
                                    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                                    let s = movimiento::suave(ui.ctx().animate_bool_with_time(egui::Id::new(("tut_punto", i, k)), si, 0.3));
                                    // al llenarse da un saltito: crece un poco más y vuelve
                                    let pop = 1.0 + 0.25 * (s * std::f32::consts::PI).sin().max(0.0);
                                    ui.painter().circle_stroke(r.center(), 6.0, Stroke::new(1.5, if si { PERLA } else { Color32::from_gray(90) }));
                                    if s > 0.0 {
                                        ui.painter().circle_filled(r.center(), 6.0 * s * pop, PERLA.gamma_multiply(s));
                                    }
                                }
                            });
                            ui.add_space(4.0);
                        }
                        // el «¡bien!» siempre ocupa su lugar (vacío hasta cumplir) para que la tarjeta
                        // no cambie de alto de golpe; aparece con fundido
                        let k_bien = desde_ok.map(|d| movimiento::suave(d / 0.35)).unwrap_or(0.0);
                        let bien = paso.bien(self.plat.mobile);
                        ui.scope(|ui| {
                            ui.multiply_opacity(k_bien);
                            ui.label(RichText::new(if bien.is_empty() { " " } else { bien }).size(13.5).strong().color(PERLA));
                        });
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        // alto fijo: al esconder Atrás/Omitir la tarjeta no se achica de golpe
                        ui.set_min_height(34.0);
                        if i + 1 < n && ui.add(egui::Button::new(RichText::new("Saltar").color(DIM)).frame(false)).clicked() {
                            fin = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // solo la bienvenida y el cierre tienen botón: los demás pasos avanzan
                            // solos al cumplir la tarea
                            if paso.accion == Accion::Leer {
                                let ultimo = i + 1 == n;
                                let txt = if ultimo { "Empezar a producir" } else { "Empezar" };
                                if boton_metal(ui, txt, Vec2::new(if ultimo { 180.0 } else { 140.0 }, 34.0)).clicked() {
                                    if ultimo {
                                        fin = true;
                                    } else {
                                        ir = Some(i + 1);
                                    }
                                }
                            }
                            // mientras pasa solo al siguiente no se puede tocar Atrás/Omitir
                            // (evita saltar dos pasos de una)
                            if !hecho {
                                if i > 0 && ui.add(egui::Button::new("Atrás").min_size(Vec2::new(80.0, 32.0))).clicked() {
                                    ir = Some(i - 1);
                                }
                                if paso.accion != Accion::Leer && ui.add(egui::Button::new(RichText::new("Omitir").size(12.0).color(DIM)).frame(false)).clicked() {
                                    ir = Some(i + 1);
                                }
                            }
                        });
                    });
                });
        });
        if brillo > 0.0 {
            movimiento::escalar_capa(ctx, resp_tarjeta.response.layer_id, resp_tarjeta.response.rect.center(), 1.0 + 0.02 * brillo);
        }
        // Esc cierra el tutorial solo en la bienvenida y el cierre: en los demás pasos Esc ya hace
        // otras cosas (salir del Piano Roll, cerrar el menú Exportar…) y no debe cortarlo
        if paso.accion == Accion::Leer && ctx.input(|inp| inp.key_pressed(Key::Escape)) {
            fin = true;
        }
        if pasar_solo && ir.is_none() && !fin {
            if i + 1 < n {
                ir = Some(i + 1);
            } else {
                fin = true;
            }
        }
        if let Some(k) = ir {
            if i == 0 && k == 1 {
                self.tut_preparar_base();
            }
            self.tut_mostrar(k);
        }
        if fin {
            self.tut_terminar();
        }
        self.tut_rects.clear();
    }
}

//! Herramientas del estudio (menú «Herramientas»): afinador, prueba de latencia, mapeos MIDI,
//! grabar la automatización moviendo perillas, overdub o reemplazo de MIDI y AutoMix.
use super::*;
use crate::media::Buf;
use std::collections::HashMap;

/// Nombres de las notas (con sostenidos).
const NOTAS: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];

/// Estado del afinador.
pub(super) struct Afinador {
    pub r: audio::Recorder,
    pub anillo: Vec<f32>,
    /// frecuencia suavizada (0 = nada)
    pub hz: f32,
    pub instrumento: u8,
}

/// Estado de la prueba de latencia.
pub(super) struct Latencia {
    pub r: audio::Recorder,
    pub inicio: Instant,
    /// segundos desde que abrió el micrófono hasta que se mandó el sonido
    pub enviado: Option<f32>,
    pub resultado: Option<Result<f32, String>>,
}

/// Grabación de automatización en vivo: puntos (posición en pasos, valor 0..1) por destino.
#[derive(Default)]
pub(super) struct AutoVivo {
    pub ultimo: HashMap<AutoTarget, f32>,
    pub puntos: HashMap<AutoTarget, Vec<(f64, f32)>>,
}

/// Cuerdas al aire: (nombre, nota MIDI).
const GUITARRA: [(&str, i32); 6] = [("6ª Mi", 40), ("5ª La", 45), ("4ª Re", 50), ("3ª Sol", 55), ("2ª Si", 59), ("1ª Mi", 64)];
const BAJO: [(&str, i32); 4] = [("4ª Mi", 28), ("3ª La", 33), ("2ª Re", 38), ("1ª Sol", 43)];

impl StudioApp {
    /// Valor real actual de un destino (volumen, paneo, filtro…).
    pub(super) fn valor_destino(&self, t: AutoTarget) -> Option<f32> {
        let c = t.channel().and_then(|id| self.p.channel(id));
        Some(match t {
            AutoTarget::Vol(_) => c?.vol,
            AutoTarget::Pan(_) => c?.pan,
            AutoTarget::Cut(_) => c?.cut,
            AutoTarget::Rev(_) => c?.rev,
            AutoTarget::Dly(_) => c?.dly,
            AutoTarget::Space(_) => c?.space,
            AutoTarget::Master => self.p.master,
            AutoTarget::Param(..) => return None,
        })
    }
    pub(super) fn poner_destino(&mut self, t: AutoTarget, x: f32) {
        if t == AutoTarget::Master {
            self.p.master = x;
            return;
        }
        let Some(c) = t.channel().and_then(|id| self.p.channel_mut(id)) else { return };
        match t {
            AutoTarget::Vol(_) => c.vol = x,
            AutoTarget::Pan(_) => c.pan = x,
            AutoTarget::Cut(_) => c.cut = x,
            AutoTarget::Rev(_) => c.rev = x,
            AutoTarget::Dly(_) => c.dly = x,
            AutoTarget::Space(_) => c.space = x,
            _ => {}
        }
    }
    fn nombre_destino(&self, t: AutoTarget) -> String {
        match t.channel().and_then(|id| self.p.channel(id)) {
            Some(c) => format!("{} · {}", c.name, t.label()),
            None => t.label().to_string(),
        }
    }

    /// Menú «Herramientas» (barra de arriba en PC; dentro de «Archivo» en el teléfono).
    pub(super) fn menu_herramientas(&mut self, ui: &mut Ui) {
        ui.set_min_width(260.0);
        if ui.button("Afinador…").on_hover_text("Afina la guitarra, el bajo o cualquier instrumento").clicked() {
            ui.close();
            self.open_win(Win::Afinador);
        }
        if ui.button("Prueba de latencia…").on_hover_text("Mide el retraso de tu micrófono para que lo grabado quede a tiempo").clicked() {
            ui.close();
            self.open_win(Win::Latencia);
        }
        #[cfg(not(target_os = "android"))]
        if ui.button("Mapeos MIDI…").on_hover_text("Mueve volúmenes, paneos y filtros con las perillas de tu controlador").clicked() {
            ui.close();
            self.open_win(Win::MidiMap);
        }
        if ui.button("Teclas inteligentes…").on_hover_text("Toca notas de la escala y acordes con el teclado de la PC o con botones (Smart Chords)").clicked() {
            ui.close();
            self.open_win(Win::Teclas);
        }
        #[cfg(not(target_os = "android"))]
        if ui.button("Separar y recrear una canción…").on_hover_text("Separa la voz, la batería, el bajo y lo demás con IA, y recrea la canción en el proyecto").clicked() {
            ui.close();
            self.abrir_separador(None);
        }
        if ui.button("Paleta…").on_hover_text("Loops de tus carpetas que combinan con el tono y el tempo del proyecto").clicked() {
            ui.close();
            self.open_win(Win::Paleta);
        }
        if ui.button("AutoMix…").on_hover_text("Equilibra los volúmenes, paneos y cortes de graves de la mezcla").clicked() {
            ui.close();
            self.open_win(Win::AutoMix);
        }
        ui.separator();
        let mut guardar = false;
        guardar |= ui.checkbox(&mut self.settings.auto_grabar, "Grabar automatización al mover perillas").on_hover_text("Mientras suena la canción, lo que muevas (volumen, paneo, filtro, reverb…) queda grabado como automatización").changed();
        guardar |= ui.checkbox(&mut self.settings.midi_overdub, "Overdub de MIDI (sumar notas)").on_hover_text("Apagado: al grabar con el teclado se reemplazan las notas del canal en el patrón").changed();
        guardar |= ui.checkbox(&mut self.settings.midi_quant, "Cuantizar grabaciones MIDI").changed();
        if guardar {
            self.save_settings();
        }
    }

    // ============================ afinador ============================

    pub(super) fn afinador_window(&mut self, ui: &mut Ui) {
        ui.set_min_width(360.0);
        if self.afinador.is_none() {
            let canal = self.p.channel(self.sel_ch).map(|c| c.entrada).filter(|e| *e > 0).map(|e| e as usize).unwrap_or(self.settings.canal_entrada as usize);
            match audio::record_con(self.status.clone(), &self.settings.entrada, true, canal, false) {
                Ok(r) => {
                    let inst = self.p.channel(self.sel_ch).map(|c| c.directo).unwrap_or(1).max(1);
                    self.afinador = Some(Afinador { r, anillo: Vec::with_capacity(8192), hz: 0.0, instrumento: inst });
                }
                Err(e) => {
                    ui.label(RichText::new(format!("No se pudo abrir la entrada: {e}")).color(RED));
                    return;
                }
            }
        }
        let Some(a) = self.afinador.as_mut() else { return };
        // lo nuevo que entró
        if let Ok(mut b) = a.r.buf.lock() {
            a.anillo.extend(b.drain(..));
        }
        let largo = 4096;
        if a.anillo.len() > largo {
            let sobra = a.anillo.len() - largo;
            a.anillo.drain(..sobra);
        }
        let sr = a.r.sr as f32;
        let rms = (a.anillo.iter().map(|v| v * v).sum::<f32>() / a.anillo.len().max(1) as f32).sqrt();
        if a.anillo.len() >= 2048 && rms > 0.004 {
            if let Some(h) = crate::fx::yin(&a.anillo[a.anillo.len() - 2048..], sr).filter(|h| *h > 25.0 && *h < 1500.0) {
                a.hz = if a.hz > 0.0 && (h / a.hz - 1.0).abs() < 0.03 { a.hz * 0.7 + h * 0.3 } else { h };
            }
        } else if rms < 0.002 {
            a.hz = 0.0;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(30));
        ui.horizontal(|ui| {
            for (k, n) in [(1u8, "Guitarra"), (2, "Bajo"), (0, "Cromático")] {
                if ui.selectable_label(a.instrumento == k, n).clicked() {
                    a.instrumento = k;
                }
            }
        });
        let hz = a.hz;
        let inst = a.instrumento;
        let alto = 150.0;
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(340.0), alto), Sense::hover());
        let p = ui.painter_at(r);
        p.rect_filled(r, 12, Color32::from_gray(22));
        if hz <= 0.0 {
            p.text(r.center(), Align2::CENTER_CENTER, "Toca una cuerda…", FontId::proportional(18.0), DIM);
        } else {
            let midi = 69.0 + 12.0 * (hz / 440.0).log2();
            // nota objetivo: la cuerda más cercana (guitarra o bajo) o la nota más cercana
            let (nombre, objetivo) = match inst {
                1 | 2 => {
                    let cuerdas: &[(&str, i32)] = if inst == 1 { &GUITARRA } else { &BAJO };
                    let c = cuerdas.iter().min_by(|x, y| (x.1 as f32 - midi).abs().total_cmp(&(y.1 as f32 - midi).abs())).copied().unwrap_or(("", 40));
                    (format!("{} · {}", c.0, NOTAS[c.1.rem_euclid(12) as usize]), c.1 as f32)
                }
                _ => {
                    let n = midi.round();
                    (format!("{}{}", NOTAS[(n as i32).rem_euclid(12) as usize], (n as i32) / 12 - 1), n)
                }
            };
            let cents = ((midi - objetivo) * 100.0).clamp(-50.0, 50.0);
            let afinado = cents.abs() < 4.0;
            let col = if afinado { Color32::from_rgb(94, 206, 112) } else if cents.abs() < 15.0 { Color32::from_rgb(248, 198, 62) } else { Color32::from_rgb(255, 100, 96) };
            p.text(Pos2::new(r.center().x, r.top() + 34.0), Align2::CENTER_CENTER, &nombre, FontId::proportional(26.0), Color32::WHITE);
            // escala de -50 a +50 cents
            let y = r.top() + 90.0;
            let (x0, x1) = (r.left() + 24.0, r.right() - 24.0);
            p.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(2.0, Color32::from_gray(60)));
            for k in -5..=5 {
                let x = x0 + (k as f32 + 5.0) / 10.0 * (x1 - x0);
                let h = if k == 0 { 14.0 } else { 7.0 };
                p.line_segment([Pos2::new(x, y - h), Pos2::new(x, y + h)], Stroke::new(if k == 0 { 2.0 } else { 1.0 }, Color32::from_gray(if k == 0 { 200 } else { 90 })));
            }
            let x = x0 + (cents + 50.0) / 100.0 * (x1 - x0);
            p.circle_filled(Pos2::new(x, y), 9.0, col);
            let txt = if afinado { "¡Afinada!".to_string() } else if cents < 0.0 { format!("{:.0} cents · sube (aprieta)", cents) } else { format!("+{:.0} cents · baja (afloja)", cents) };
            p.text(Pos2::new(r.center().x, r.bottom() - 22.0), Align2::CENTER_CENTER, format!("{txt}   ·   {hz:.1} Hz"), FontId::proportional(13.0), col);
        }
        ui.label(RichText::new("Usa la entrada de Ajustes (o la de la pista elegida). Cierra la ventana para soltar el micrófono.").small().color(DIM));
    }

    // ============================ latencia ============================

    pub(super) fn latencia_window(&mut self, ui: &mut Ui) {
        ui.set_min_width(380.0);
        ui.label("Mide cuánto tarda el sonido en salir por los parlantes y volver por el micrófono. Con eso, lo que grabas queda justo a tiempo.");
        ui.label(RichText::new("Sube el volumen de los parlantes (sin auriculares) y deja el micrófono cerca. Se escucharán 4 clics.").small().color(DIM));
        ui.add_space(6.0);
        ui.label(format!("Compensación actual: {:.0} ms", self.settings.latency_ms));
        let midiendo = self.latencia.as_ref().is_some_and(|l| l.resultado.is_none());
        if midiendo {
            self.latencia_paso();
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Midiendo…");
            });
            ui.ctx().request_repaint_after(Duration::from_millis(50));
            return;
        }
        let res = self.latencia.as_ref().and_then(|l| l.resultado.clone());
        match res {
            Some(Ok(ms)) => {
                ui.label(RichText::new(format!("Resultado: {ms:.0} ms")).strong().color(ACCENT2));
                if ui.button(format!("Usar {ms:.0} ms")).clicked() {
                    self.settings.latency_ms = ms;
                    self.save_settings();
                    self.msg = format!("Compensación de latencia: {ms:.0} ms.");
                }
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(RED));
            }
            None => {}
        }
        if ui.add(egui::Button::new(RichText::new("Medir").strong()).min_size(Vec2::new(120.0, if self.plat.mobile { 40.0 } else { 30.0 }))).clicked() {
            self.latencia_empezar();
        }
    }

    fn latencia_empezar(&mut self) {
        match audio::record_con(self.status.clone(), &self.settings.entrada, true, self.settings.canal_entrada as usize, false) {
            Ok(r) => self.latencia = Some(Latencia { r, inicio: Instant::now(), enviado: None, resultado: None }),
            Err(e) => self.msg = format!("No se pudo abrir el micrófono: {e}"),
        }
    }

    /// Avanza la medición: a los 0,3 s manda los clics; a los 2,8 s analiza.
    fn latencia_paso(&mut self) {
        let Some(l) = self.latencia.as_mut() else { return };
        let t = l.inicio.elapsed().as_secs_f32();
        if l.enviado.is_none() && t > 0.3 {
            let sr = 48_000f32;
            let mut data = vec![0f32; (sr * 2.0) as usize];
            for k in 0..4 {
                let i0 = (k as f32 * 0.5 * sr) as usize;
                for i in 0..(sr * 0.004) as usize {
                    // clic corto y fuerte (ruido con caída rápida)
                    let v = (((i as u32).wrapping_mul(2654435761) >> 9) as f32 / 4194304.0 - 1.0) * (1.0 - i as f32 / (sr * 0.004));
                    data[i0 + i] = v * 0.9;
                }
            }
            l.enviado = Some(t);
            let b = Arc::new(Buf { ch: 1, sr, data });
            self.cmd(Cmd::PreviewFile(Some(b)));
            return;
        }
        if t < 2.8 {
            return;
        }
        let Some(enviado) = l.enviado else { return };
        let sr = l.r.sr as f32;
        let data = l.r.buf.lock().map(|b| b.clone()).unwrap_or_default();
        // los clics llegan cada 0,5 s: se busca el retraso que más energía junta en esos 4 lugares
        let env: Vec<f32> = data.iter().map(|v| v.abs()).collect();
        let base = (enviado * sr) as usize;
        let mut mejor = (0f32, 0usize);
        let max_lag = (0.6 * sr) as usize;
        let ventana = (0.003 * sr) as usize;
        let ruido = env.iter().take(base.max(1)).copied().fold(0f32, f32::max);
        for lag in 0..max_lag {
            let mut s = 0f32;
            for k in 0..4 {
                let i = base + lag + (k as f32 * 0.5 * sr) as usize;
                if i + ventana < env.len() {
                    s += env[i..i + ventana].iter().copied().fold(0f32, f32::max);
                }
            }
            if s > mejor.0 {
                mejor = (s, lag);
            }
        }
        let pico = mejor.0 / 4.0;
        l.resultado = Some(if pico < (ruido * 3.0).max(0.02) {
            Err("No se escucharon los clics. Sube el volumen de los parlantes y acerca el micrófono.".into())
        } else {
            Ok(mejor.1 as f32 / sr * 1000.0)
        });
    }

    // ============================ mapeos MIDI ============================

    /// Destinos que se pueden mapear: los del canal elegido y el volumen master.
    fn destinos_mapeables(&self) -> Vec<AutoTarget> {
        let mut v = vec![AutoTarget::Master];
        for c in &self.p.channels {
            v.extend([AutoTarget::Vol(c.id), AutoTarget::Pan(c.id), AutoTarget::Cut(c.id), AutoTarget::Rev(c.id)]);
        }
        v
    }

    pub(super) fn midimap_window(&mut self, ui: &mut Ui) {
        ui.set_min_width(420.0);
        ui.label("Pulsa «Aprender» y mueve una perilla o un deslizador de tu controlador MIDI.");
        if self.midi_conn_nombre().is_none() {
            ui.label(RichText::new("No hay teclado o controlador MIDI conectado (Ajustes › MIDI).").small().color(RED));
        }
        if let Some(t) = self.midi_aprender {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("Mueve una perilla para «{}»…", self.nombre_destino(t)));
                if ui.button("Cancelar").clicked() {
                    self.midi_aprender = None;
                }
            });
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        ui.separator();
        ui.label(RichText::new("ASIGNADOS").small().color(DIM));
        let mapa = self.settings.midi_map.clone();
        let mut quitar = None;
        if mapa.is_empty() {
            ui.label(RichText::new("Todavía ninguno.").color(DIM));
        }
        for (i, (cc, t)) in mapa.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("CC {cc}")).monospace());
                ui.label(self.nombre_destino(*t));
                if ui.small_button("Quitar").clicked() {
                    quitar = Some(i);
                }
            });
        }
        if let Some(i) = quitar {
            self.settings.midi_map.remove(i);
            self.save_settings();
        }
        ui.separator();
        ui.label(RichText::new("APRENDER").small().color(DIM));
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for t in self.destinos_mapeables() {
                ui.horizontal(|ui| {
                    if ui.small_button("Aprender").clicked() {
                        self.midi_aprender = Some(t);
                    }
                    ui.label(self.nombre_destino(t));
                });
            }
        });
    }

    fn midi_conn_nombre(&self) -> Option<String> {
        #[cfg(not(target_os = "android"))]
        {
            self.midi_conn.as_ref().map(|c| c.name.clone())
        }
        #[cfg(target_os = "android")]
        {
            None
        }
    }

    /// Llega una perilla del controlador: aprende o mueve lo asignado. Devuelve true si la usó.
    pub(super) fn midi_cc(&mut self, cc: u8, v: f32) -> bool {
        if let Some(t) = self.midi_aprender.take() {
            self.settings.midi_map.retain(|(c, x)| *c != cc && *x != t);
            self.settings.midi_map.push((cc, t));
            self.save_settings();
            self.msg = format!("CC {cc} mueve «{}».", self.nombre_destino(t));
            return true;
        }
        let destinos: Vec<AutoTarget> = self.settings.midi_map.iter().filter(|(c, _)| *c == cc).map(|(_, t)| *t).collect();
        if destinos.is_empty() {
            return false;
        }
        for t in destinos {
            self.poner_destino(t, t.value(v));
        }
        self.cmd(Cmd::Project(Box::new(self.p.clone())));
        self.cambios = true;
        true
    }

    // ============================ automatización en vivo ============================

    /// Cada cuadro: si suena la canción y está prendido, lo que cambió se anota; al parar, se guarda.
    pub(super) fn auto_vivo_paso(&mut self) {
        let activo = self.settings.auto_grabar && self.playing() && self.song_mode;
        if !activo {
            if !self.auto_vivo.puntos.is_empty() {
                self.auto_vivo_guardar();
            }
            self.auto_vivo.ultimo.clear();
            return;
        }
        let pos = self.status.pos();
        let mut destinos = vec![AutoTarget::Master];
        for c in &self.p.channels {
            destinos.extend([AutoTarget::Vol(c.id), AutoTarget::Pan(c.id), AutoTarget::Cut(c.id), AutoTarget::Rev(c.id), AutoTarget::Dly(c.id), AutoTarget::Space(c.id)]);
        }
        for t in destinos {
            let Some(x) = self.valor_destino(t) else { continue };
            let n = t.norm(x);
            match self.auto_vivo.ultimo.get(&t).copied() {
                Some(a) if (a - n).abs() > 1e-4 => {
                    let lista = self.auto_vivo.puntos.entry(t).or_default();
                    if lista.is_empty() {
                        // el valor de antes, justo antes del primer cambio
                        lista.push((pos - 0.05, a));
                    }
                    lista.push((pos, n));
                }
                _ => {}
            }
            self.auto_vivo.ultimo.insert(t, n);
        }
    }

    fn auto_vivo_guardar(&mut self) {
        let puntos = std::mem::take(&mut self.auto_vivo.puntos);
        let mut hechos = 0;
        self.snap();
        for (t, mut v) in puntos {
            if v.len() < 2 {
                continue;
            }
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            let ini = v[0].0.max(0.0).floor() as u32;
            let fin = (v[v.len() - 1].0.ceil() as u32).max(ini + 1);
            let len = fin - ini;
            let pts: Vec<[f32; 2]> = v.iter().map(|(p, n)| [(((*p - ini as f64) / len as f64) as f32).clamp(0.0, 1.0), *n]).collect();
            let track = self.free_track(ini, len);
            self.ensure_tracks(track + 1);
            if self.p.tracks[track as usize].starts_with("Pista ") {
                self.p.tracks[track as usize] = format!("Auto: {}", self.nombre_destino(t)).chars().take(30).collect();
            }
            let id = self.p.new_id();
            self.p.autos.push(AutoClip { id, track, start: ini, len, target: t, pts });
            hechos += 1;
        }
        if hechos > 0 {
            self.send();
            self.msg = format!("Automatización grabada: {hechos} curva(s) nuevas en la playlist.");
        } else {
            self.hist.pop();
        }
    }

    // ============================ AutoMix ============================

    pub(super) fn automix_window(&mut self, ui: &mut Ui) {
        ui.set_min_width(400.0);
        ui.label("Escucha cada canal por separado y deja una mezcla pareja: volúmenes según el papel de cada sonido (bombo, bajo y voz al frente), paneo de la percusión y los acompañamientos, y corte de graves donde sobran.");
        ui.label(RichText::new("No usa inteligencia artificial: son reglas de mezcla. Se puede deshacer con Ctrl+Z.").small().color(DIM));
        ui.add_space(6.0);
        if self.automix_trabajando {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Escuchando los canales…");
            });
            return;
        }
        if ui.add(egui::Button::new(RichText::new("Mezclar").strong()).min_size(Vec2::new(140.0, if self.plat.mobile { 40.0 } else { 30.0 }))).clicked() {
            self.automix_empezar();
        }
    }

    pub(super) fn automix_empezar(&mut self) {
        if self.p.song_bars() == 0 {
            self.msg = "AutoMix necesita algo en la playlist.".into();
            return;
        }
        let q = self.p.clone();
        let mut bank = self.bank();
        crate::media::ensure(&self.p, &self.plat.data_dir, &mut bank.files);
        let tx = self.file_tx.clone();
        let ctx = self.ctx.clone();
        self.automix_trabajando = true;
        self.msg = "AutoMix: escuchando cada canal…".into();
        std::thread::spawn(move || {
            let sr = 22_050f32;
            let pr = std::sync::atomic::AtomicU32::new(0);
            let ca = AtomicBool::new(false);
            let mut medidas = vec![];
            for c in q.channels.iter().filter(|c| !c.mute && c.congelado == 0) {
                let mut s = q.clone();
                for x in s.channels.iter_mut() {
                    x.solo = x.id == c.id;
                    x.mute = false;
                    // se mide sin el volumen del canal (así el resultado no depende de cómo estaba)
                    if x.id == c.id {
                        x.vol = 1.0;
                    }
                }
                let a = crate::engine::render_song_with(&s, &bank, sr, &pr, &ca, &mut |e: &mut crate::engine::Engine| e.bypass_master = true);
                if a.iter().all(|x| x.abs() < 1e-5) {
                    continue;
                }
                let (lufs, _) = crate::loudness::measure(&a, sr);
                let bal = super::studio_ui::balance_3(&a, sr);
                medidas.push((c.id, lufs, bal));
            }
            let _ = tx.send(FileMsg::AutoMix(medidas));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    /// Aplica las reglas de AutoMix con lo medido: (canal, sonoridad sin volumen, balance graves/medios/agudos).
    pub(super) fn automix_listo(&mut self, medidas: Vec<(u32, f32, [f32; 3])>) {
        self.automix_trabajando = false;
        if medidas.is_empty() {
            self.msg = "AutoMix: ningún canal suena en la canción.".into();
            return;
        }
        self.snap();
        let mut paneo_lado = 1.0f32;
        let mut cambiados = 0;
        for (id, lufs, bal) in medidas {
            let Some(c) = self.p.channel(id).cloned() else { continue };
            let nombre = c.name.to_lowercase();
            let es_voz = c.inst == Inst::Vocal || nombre.contains("voz") || nombre.contains("vocal") || nombre.contains("coro");
            let graves = bal[0] > -4.0;
            // sonoridad objetivo según el papel del sonido
            let (objetivo, pan, corte) = match c.inst {
                Inst::Kick => (-16.0, 0.0, 0.0),
                Inst::Bass => (-17.0, 0.0, 0.0),
                Inst::Snare | Inst::Clap => (-18.0, 0.0, 120.0),
                Inst::Hat | Inst::OHat | Inst::Shaker | Inst::Ride => (-25.0, 0.25, 250.0),
                Inst::Crash => (-26.0, -0.3, 250.0),
                Inst::Tom | Inst::Conga | Inst::Cowbell | Inst::Clave | Inst::Snap | Inst::Rim => (-23.0, 0.35, 120.0),
                _ if es_voz => (-15.0, 0.0, 90.0),
                Inst::Pad | Inst::Rhodes | Inst::Bell => (-23.0, 0.35, 140.0),
                _ if graves && (nombre.contains("bajo") || nombre.contains("bass") || nombre.contains("808")) => (-17.0, 0.0, 0.0),
                _ => (-21.0, 0.3, 110.0),
            };
            let g = 10f32.powf((objetivo - lufs) / 20.0).clamp(0.05, 1.5);
            let Some(cm) = self.p.channel_mut(id) else { continue };
            cm.vol = g;
            if pan != 0.0 {
                // los acompañamientos se reparten a los lados (uno a cada lado)
                cm.pan = pan * paneo_lado;
                paneo_lado = -paneo_lado;
            } else {
                cm.pan = 0.0;
            }
            if corte > 0.0 && !graves {
                cm.eq[0].on = true;
                cm.eq[0].freq = corte;
            }
            if es_voz && !cm.comp.on {
                cm.comp = CompP { on: true, threshold: -20.0, ratio: 3.0, attack_ms: 8.0, release_ms: 120.0, makeup: 3.0, sc: 0 };
            }
            cambiados += 1;
        }
        self.send();
        self.msg = format!("AutoMix: {cambiados} canales ajustados. Ctrl+Z para volver a como estaba.");
    }
}

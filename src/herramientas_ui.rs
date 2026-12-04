//! Herramientas del menú de un clip de audio (como las de BandLab): limpiar la voz, quitar ruido,
//! cambiar la voz, separar en pistas (Splitter), audio a MIDI, marcar el tempo, estirar rápido,
//! exportar el pasaje, guardarlo en «Mis sonidos» y buscar sonidos parecidos.
//! Todo lo pesado corre en otro hilo; el resultado llega por `FileMsg::Herramienta`.
use super::*;
use crate::analisis::{self, NotaAudio, Separar};
use crate::media::{self, Buf};

/// Lo que devuelve una herramienta.
pub(super) enum Salida {
    /// una toma nueva del mismo clip (archivo y audio)
    Toma(String, Buf),
    /// pistas nuevas debajo del clip: (nombre de la pista, archivo, audio)
    Pistas(Vec<(String, String, Buf)>),
    /// notas sacadas del audio (segundos del archivo)
    Midi(Vec<NotaAudio>),
    /// tempo detectado
    Tempo(f32),
    /// sonidos parecidos: (archivo, distancia)
    Parecidos(Vec<(PathBuf, f32)>),
}

/// Nombre de archivo que todavía no existe en `dir` («base.wav», «base 2.wav»…).
pub(super) fn nombre_libre(dir: &Path, base: &str) -> String {
    let base: String = base.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
    let mut name = format!("{base}.wav");
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("{base} {n}.wav");
        n += 1;
    }
    name
}

/// Escribe un audio nuevo en la carpeta de audio del proyecto y devuelve su nombre.
fn guardar(dir: &Path, base: &str, b: &Buf) -> Result<String, String> {
    let _ = std::fs::create_dir_all(dir);
    let name = nombre_libre(dir, base);
    media::write_wav(&dir.join(&name), b).map_err(|e| e.to_string())?;
    Ok(name)
}

fn tallo(file: &str) -> String {
    Path::new(file).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into())
}

/// Lee el audio de varias carpetas (recorre hasta 3 niveles) para buscar sonidos parecidos.
pub(super) fn candidatos(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut pila: Vec<(PathBuf, u32)> = dirs.iter().map(|d| (d.clone(), 0)).collect();
    while let Some((d, nivel)) = pila.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if nivel < 3 {
                    pila.push((p, nivel + 1));
                }
            } else if media::is_audio(&p) && e.metadata().map(|m| m.len() < 8_000_000).unwrap_or(false) {
                out.push(p);
                if out.len() >= 600 {
                    return out;
                }
            }
        }
    }
    out
}

impl StudioApp {
    /// Corre una herramienta sobre el audio del clip en otro hilo.
    fn herramienta(&mut self, id: u32, titulo: &str, aviso: &str, f: impl FnOnce(Buf, &Path, &str) -> Result<Salida, String> + Send + 'static) {
        let Some(c) = self.p.audio_clip(id).cloned() else { return };
        let file = c.file().to_string();
        let Some(path) = media::resolve(&self.plat.data_dir, &file) else {
            self.msg = "No se encuentra el audio del clip.".into();
            return;
        };
        let dir = self.plat.data_dir.join("audio");
        let tx = self.file_tx.clone();
        let ctx = self.ctx.clone();
        let titulo = titulo.to_string();
        self.msg = aviso.to_string();
        std::thread::spawn(move || {
            let r = media::decode(&path).and_then(|b| f(b, &dir, &file));
            let _ = tx.send(FileMsg::Herramienta(id, titulo, r));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    /// Limpiador de voz: quita el ruido de fondo, los graves que retumban y empareja un poco.
    pub(super) fn limpiar_voz_clip(&mut self, id: u32) {
        self.herramienta(id, "Limpiador de voz", "Limpiando la voz…", |b, dir, file| {
            let sr = b.sr;
            let mono = b.mono();
            let mut x = crate::ruido::quitar_ruido(&mono, sr as u32, 0.85, true);
            let mut hp = crate::dsp::Biquad::new(crate::dsp::FType::High, 85.0, 0.707, 0.0, sr);
            for v in x.iter_mut() {
                *v = hp.run(*v);
            }
            let x = crate::fx::nivelar(&x, sr);
            let out = Buf { ch: 1, sr, data: x };
            let name = guardar(dir, &format!("{} (voz limpia)", tallo(file)), &out)?;
            Ok(Salida::Toma(name, out))
        });
    }

    /// Eliminación de ruido (solo el ruido de fondo; el resto queda igual).
    pub(super) fn quitar_ruido_clip(&mut self, id: u32) {
        self.herramienta(id, "Eliminación de ruido", "Quitando el ruido de fondo…", |b, dir, file| {
            let ch = b.ch.max(1);
            let mut data = vec![0f32; b.data.len()];
            for c in 0..ch {
                let canal: Vec<f32> = b.data.iter().skip(c).step_by(ch).copied().collect();
                let limpio = crate::ruido::quitar_ruido(&canal, b.sr as u32, 0.7, true);
                for (i, v) in limpio.into_iter().enumerate() {
                    if i * ch + c < data.len() {
                        data[i * ch + c] = v;
                    }
                }
            }
            let out = Buf { ch, sr: b.sr, data };
            let name = guardar(dir, &format!("{} (sin ruido)", tallo(file)), &out)?;
            Ok(Salida::Toma(name, out))
        });
    }

    /// Cambiador de voz.
    pub(super) fn cambiar_voz_clip(&mut self, id: u32, cual: usize) {
        let nombre = analisis::VOCES[cual.min(analisis::VOCES.len() - 1)].0;
        self.herramienta(id, "Voice Changer", &format!("Cambiando la voz ({nombre})…"), move |b, dir, file| {
            let out = analisis::cambiar_voz(&b, cual);
            let name = guardar(dir, &format!("{} (voz {})", tallo(file), nombre.to_lowercase()), &out)?;
            Ok(Salida::Toma(name, out))
        });
    }

    /// Splitter: separa el clip en pistas nuevas.
    pub(super) fn separar_clip(&mut self, id: u32, modo: Separar) {
        let n = modo.nombres().len();
        self.herramienta(id, "Splitter", &format!("Separando en {n} pistas… (puede tardar un poco con canciones largas)"), move |b, dir, file| {
            let pistas = analisis::separar(&b, modo, &mut |_| {});
            let mut out = vec![];
            for (i, p) in pistas.into_iter().enumerate() {
                let nombre = modo.nombres()[i].to_string();
                let name = guardar(dir, &format!("{} ({})", tallo(file), nombre.to_lowercase()), &p)?;
                out.push((nombre, name, p));
            }
            Ok(Salida::Pistas(out))
        });
    }

    pub(super) fn audio_a_midi_clip(&mut self, id: u32) {
        self.herramienta(id, "Audio a MIDI", "Buscando las notas del audio…", |b, _, _| Ok(Salida::Midi(analisis::audio_a_midi(&b))));
    }

    pub(super) fn marcar_tempo_clip(&mut self, id: u32) {
        self.herramienta(id, "Marcar tempo", "Buscando el tempo del audio…", |b, _, _| analisis::detectar_tempo(&b).map(Salida::Tempo).ok_or_else(|| "no se encontró un ritmo claro en este audio".to_string()));
    }

    /// Busca en tus carpetas sonidos parecidos al clip.
    pub(super) fn similares_clip(&mut self, id: u32) {
        let mut dirs: Vec<PathBuf> = self.settings.fav_dirs.iter().chain(self.settings.kit_dirs.iter()).map(PathBuf::from).collect();
        dirs.push(media::samples_dir(&self.plat.data_dir));
        dirs.push(self.plat.data_dir.join("Mis sonidos"));
        if let Some(d) = &self.browser.dir {
            dirs.push(d.clone());
        }
        dirs.sort();
        dirs.dedup();
        self.similares = Some((id, vec![], true));
        self.open_win(Win::Similares(id));
        self.herramienta(id, "Sonidos similares", "Buscando sonidos parecidos en tus carpetas…", move |b, _, file| {
            let base = analisis::rasgos(&b);
            let mut res = vec![];
            for p in candidatos(&dirs) {
                if p.file_name().map(|n| n.to_string_lossy() == file).unwrap_or(false) {
                    continue;
                }
                if let Ok(o) = media::decode(&p) {
                    res.push((p, analisis::distancia(&base, &analisis::rasgos(&o))));
                }
            }
            res.sort_by(|a, b| a.1.total_cmp(&b.1));
            res.truncate(30);
            Ok(Salida::Parecidos(res))
        });
    }

    /// Estiramiento rápido: `semis` semitonos o la velocidad multiplicada por `vel`.
    pub(super) fn estirar_clip(&mut self, id: u32, semis: f32, vel: f32) {
        let pbpm = self.p.bpm;
        let ss = self.p.step_secs() as f32;
        let secs = self.p.audio_clip(id).and_then(|c| self.wave_peaks.get(c.file()).map(|w| w.1)).unwrap_or(0.0);
        self.edit_clip(id, |x| {
            x.pitch = (x.pitch + semis).clamp(-24.0, 24.0);
            if vel != 1.0 {
                let actual = if x.bpm > 0.0 { x.bpm } else { pbpm };
                // más rápido = dura menos: el tempo «original» del clip baja
                x.bpm = (actual / vel).clamp(pbpm * 0.25, pbpm * 4.0);
                let largo = (secs - x.off).max(0.05) * x.ratio(pbpm);
                x.len = ((largo / ss).round() as u32).max(1);
            }
        });
        self.msg = if vel != 1.0 { format!("Velocidad del clip: {:+.0} %.", (vel - 1.0) * 100.0) } else { format!("Tono del clip: {:+.0} semitonos.", self.p.audio_clip(id).map(|c| c.pitch).unwrap_or(0.0)) };
    }

    /// El tramo del clip que suena en la playlist (con su volumen y, si tiene, al revés y estirado).
    fn pasaje(&self, id: u32) -> Result<(String, Buf), String> {
        let c = self.p.audio_clip(id).cloned().ok_or("no está el clip")?;
        let path = media::resolve(&self.plat.data_dir, c.file()).ok_or("No se encuentra el audio del clip.")?;
        let b = media::decode(&path)?;
        let ratio = c.ratio(self.p.bpm);
        let b = if ratio != 1.0 || c.pitch != 0.0 { media::transform(&b, ratio, c.pitch) } else { b };
        let ch = b.ch.max(1);
        let sr = b.sr;
        let ini = ((c.off * ratio * sr) as usize).min(b.frames());
        let fin = (ini + (c.len as f64 * self.p.step_secs() * sr as f64) as usize).min(b.frames());
        let mut data: Vec<f32> = b.data[ini * ch..fin * ch].iter().map(|v| v * c.gain).collect();
        if c.reverse {
            let fr: Vec<Vec<f32>> = data.chunks(ch).map(|f| f.to_vec()).rev().collect();
            data = fr.concat();
        }
        // fundidos
        let frames = data.len() / ch;
        let (fi, fo) = ((c.fade_in * sr) as usize, (c.fade_out * sr) as usize);
        for i in 0..frames {
            let mut g = 1.0;
            if fi > 0 && i < fi {
                g *= i as f32 / fi as f32;
            }
            if fo > 0 && i + fo > frames {
                g *= (frames - i) as f32 / fo as f32;
            }
            if g < 1.0 {
                for k in 0..ch {
                    data[i * ch + k] *= g;
                }
            }
        }
        Ok((tallo(c.file()), Buf { ch, sr, data }))
    }

    pub(super) fn exportar_pasaje(&mut self, id: u32) {
        match self.pasaje(id) {
            Ok((nombre, b)) => {
                let dir = self.plat.audio_dir.clone().unwrap_or_else(|| self.plat.export_dir.clone());
                let _ = std::fs::create_dir_all(&dir);
                let name = nombre_libre(&dir, &format!("{nombre} (pasaje)"));
                match media::write_wav(&dir.join(&name), &b) {
                    Ok(()) => {
                        #[cfg(target_os = "android")]
                        audio::avisar_archivo_nuevo(&dir.join(&name));
                        self.msg = format!("Pasaje exportado: {}", dir.join(&name).display());
                    }
                    Err(e) => self.msg = format!("No se pudo exportar: {e}"),
                }
            }
            Err(e) => self.msg = e,
        }
    }

    /// Guarda el pasaje en «Mis sonidos» (aparece en el navegador, en tus carpetas).
    pub(super) fn a_mis_sonidos(&mut self, id: u32) {
        match self.pasaje(id) {
            Ok((nombre, b)) => {
                let dir = self.plat.data_dir.join("Mis sonidos");
                let _ = std::fs::create_dir_all(&dir);
                let name = nombre_libre(&dir, &nombre);
                match media::write_wav(&dir.join(&name), &b) {
                    Ok(()) => {
                        let d = dir.to_string_lossy().to_string();
                        if !self.settings.fav_dirs.contains(&d) {
                            self.settings.fav_dirs.push(d);
                            self.save_settings();
                        }
                        self.msg = format!("Guardado en «Mis sonidos»: {name}. Está en el navegador, en tus carpetas.");
                    }
                    Err(e) => self.msg = format!("No se pudo guardar: {e}"),
                }
            }
            Err(e) => self.msg = e,
        }
    }

    /// Llegó el resultado de una herramienta.
    pub(super) fn herramienta_lista(&mut self, id: u32, titulo: String, r: Result<Salida, String>) {
        let r = match r {
            Ok(s) => s,
            Err(e) => {
                if titulo == "Sonidos similares" {
                    self.similares = Some((id, vec![], false));
                }
                self.msg = format!("{titulo}: {e}");
                return;
            }
        };
        let Some(c) = self.p.audio_clip(id).cloned() else { return };
        match r {
            Salida::Toma(name, b) => {
                self.registrar(&name, b);
                self.edit_clip(id, |x| {
                    x.takes.push(name);
                    x.active = x.takes.len() - 1;
                });
                self.msg = format!("{titulo}: listo, quedó como una toma nueva. La original sigue en «Tomas» del clip.");
            }
            Salida::Pistas(pistas) => {
                self.snap();
                let n = pistas.len();
                let mut primera = None;
                for (nombre, name, b) in pistas {
                    self.registrar(&name, b);
                    let track = self.free_track(c.start, c.len);
                    self.ensure_tracks(track + 1);
                    primera.get_or_insert(track);
                    let ch = self.p.new_id();
                    let mut canal = Channel::new(ch, Inst::Audio);
                    canal.name = nombre.chars().take(22).collect();
                    canal.vol = self.p.channel(c.ch).map(|x| x.vol).unwrap_or(0.8);
                    if self.p.channels.len() < crate::engine::MAX_CH {
                        self.p.channels.push(canal);
                    }
                    let canal_id = if self.p.channel(ch).is_some() { ch } else { c.ch };
                    let nid = self.p.new_id();
                    self.p.audio_clips.push(AudioClip { id: nid, ch: canal_id, track, takes: vec![name], active: 0, ..c.clone() });
                    // solo se renombran las pistas que no tienen nombre propio («Pista 5»)
                    if (track as usize) < self.p.tracks.len() && self.p.tracks[track as usize].starts_with("Pista ") {
                        self.p.tracks[track as usize] = nombre;
                    }
                }
                // la original se silencia si su pista no tiene nada más
                let solo_ella = !self.p.audio_clips.iter().any(|x| x.track == c.track && x.id != id) && !self.p.playlist.iter().any(|x| x.track == c.track);
                if solo_ella {
                    self.p.pista_mut(c.track as usize).mute = true;
                }
                self.send();
                self.msg = format!(
                    "Splitter: {n} pistas nuevas desde la pista {}.{}",
                    primera.unwrap_or(0) + 1,
                    if solo_ella { " La original quedó silenciada." } else { " Silencia la original si no la quieres escuchar." }
                );
            }
            Salida::Midi(notas) => {
                if notas.is_empty() {
                    self.msg = "Audio a MIDI: no se encontraron notas (funciona con melodías de una nota a la vez).".into();
                    return;
                }
                if self.p.channels.len() >= crate::engine::MAX_CH {
                    self.msg = "No caben más canales.".into();
                    return;
                }
                self.snap();
                let ss = self.p.step_secs() as f32;
                let ratio = c.ratio(self.p.bpm);
                let largo = c.len;
                let mut lista = vec![];
                for n in &notas {
                    // segundos del archivo → pasos dentro del clip
                    let t0 = (n.t0 - c.off) * ratio / ss;
                    let t1 = (n.t1 - c.off) * ratio / ss;
                    if t1 <= 0.0 || t0 >= largo as f32 {
                        continue;
                    }
                    let s = t0.max(0.0);
                    lista.push(Note { s: s.floor() as u32, l: ((t1 - s).round() as u32).max(1), m: n.midi, v: n.vel, o: s.fract() });
                }
                let bars = largo.div_ceil(spb()).max(1);
                let ch = self.p.new_id();
                let mut canal = Channel::new(ch, Inst::Synth);
                canal.name = format!("MIDI de {}", tallo(c.file())).chars().take(22).collect();
                self.p.channels.push(canal);
                let pid = self.p.new_id();
                let color = PALETTE[self.p.patterns.len() % PALETTE.len()];
                let mut pat = Pattern { id: pid, name: format!("Notas de {}", tallo(c.file())).chars().take(40).collect(), bars, color, steps: Default::default(), notes: Default::default(), audio: Default::default() };
                let total = lista.len();
                pat.notes.insert(ch, lista);
                self.p.patterns.push(pat);
                let track = self.free_track(c.start, bars * spb());
                self.ensure_tracks(track + 1);
                let mut clip = Clip { track, bar: 0, pat: pid, off: 0 };
                clip.poner_inicio(c.start);
                self.p.playlist.push(clip);
                self.sel_ch = ch;
                self.send();
                self.msg = format!("Audio a MIDI: {total} notas en el patrón nuevo (pista {}), tocadas con NN Wave. Cambia el instrumento cuando quieras.", track + 1);
            }
            Salida::Tempo(bpm) => {
                let secs = self.wave_peaks.get(c.file()).map(|w| w.1).unwrap_or(0.0);
                let pbpm = self.p.bpm;
                let ss = self.p.step_secs() as f32;
                self.edit_clip(id, |x| {
                    x.bpm = bpm;
                    let largo = (secs - x.off).max(0.05) * x.ratio(pbpm);
                    x.len = ((largo / ss).round() as u32).max(1);
                });
                self.msg = format!("Tempo del clip: {bpm:.1} bpm. Ahora sigue el tempo del proyecto ({pbpm:.0} bpm). En el menú del clip puedes usar su tempo en todo el proyecto.");
            }
            Salida::Parecidos(lista) => {
                self.msg = if lista.is_empty() { "No hay sonidos en tus carpetas para comparar. Agrega carpetas en el navegador.".into() } else { format!("{} sonidos parecidos encontrados.", lista.len()) };
                self.similares = Some((id, lista, false));
            }
        }
    }

    /// Deja un audio recién creado listo para sonar.
    pub(super) fn registrar(&mut self, name: &str, b: Buf) {
        self.registrar_arc(name, Arc::new(b));
    }

    /// Igual que `registrar`, con el audio ya compartido (sin copiarlo).
    pub(super) fn registrar_arc(&mut self, name: &str, b: Arc<Buf>) {
        self.wave_peaks.insert(name.to_string(), (Arc::new(b.peaks(4000)), b.secs()));
        self.files.insert(name.to_string(), b.clone());
        self.cmd(Cmd::File { key: name.to_string(), buf: Some(b) });
    }

    /// Ventana de sonidos parecidos.
    pub(super) fn similares_window(&mut self, ui: &mut Ui, id: u32) {
        ui.set_min_width(380.0);
        let Some((cid, lista, buscando)) = self.similares.clone() else {
            ui.label("Elige «Sonidos similares» en el menú de un clip.");
            return;
        };
        if cid != id {
            return;
        }
        if buscando {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Comparando con los sonidos de tus carpetas…");
            });
            return;
        }
        if lista.is_empty() {
            ui.label(RichText::new("No se encontraron sonidos. Agrega carpetas con samples en el navegador (favoritas o kits).").color(DIM));
            return;
        }
        ui.label(RichText::new("Del más parecido al menos parecido. «Escuchar» para oírlo, «Agregar» lo pone en una pista nueva.").small().color(DIM));
        let alto = if self.plat.mobile { 36.0 } else { 26.0 };
        let mut escuchar = None;
        let mut agregar = None;
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for (p, d) in &lista {
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new("Escuchar").min_size(Vec2::new(0.0, alto))).on_hover_text("Escuchar").clicked() {
                        escuchar = Some(p.clone());
                    }
                    if ui.add(egui::Button::new("Agregar").min_size(Vec2::new(0.0, alto))).clicked() {
                        agregar = Some(p.clone());
                    }
                    let parecido = (100.0 - d * 40.0).clamp(1.0, 99.0);
                    ui.label(RichText::new(format!("{parecido:.0} %")).monospace().small().color(DIM));
                    ui.add(egui::Label::new(p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).truncate());
                });
            }
        });
        if let Some(p) = escuchar {
            self.preview_path(&p);
        }
        if let Some(p) = agregar {
            let (start, len) = self.p.audio_clip(id).map(|c| (c.start, c.len)).unwrap_or((0, 16));
            let track = self.free_track(start, len);
            self.ensure_tracks(track + 1);
            self.import_to_playlist(&p, track, start);
        }
    }

    /// Submenús de herramientas del clip (se llama dentro del menú del clip).
    pub(super) fn menu_herramientas_clip(&mut self, ui: &mut Ui, id: u32, close: &mut bool) {
        let alto = if self.plat.mobile { 36.0 } else { 26.0 };
        let boton = |ui: &mut Ui, t: &str, ayuda: &str| ui.add(egui::Button::new(t).min_size(Vec2::new(0.0, alto))).on_hover_text(ayuda).clicked();
        egui::CollapsingHeader::new(RichText::new("AudioStretch (tono y velocidad)").strong()).id_salt("plm_stretch").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if boton(ui, "+1 semitono", "Más agudo sin cambiar la velocidad") {
                    self.estirar_clip(id, 1.0, 1.0);
                    *close = true;
                }
                if boton(ui, "−1 semitono", "Más grave sin cambiar la velocidad") {
                    self.estirar_clip(id, -1.0, 1.0);
                    *close = true;
                }
                if boton(ui, "+10 % velocidad", "Más rápido sin cambiar el tono") {
                    self.estirar_clip(id, 0.0, 1.1);
                    *close = true;
                }
                if boton(ui, "−10 % velocidad", "Más lento sin cambiar el tono") {
                    self.estirar_clip(id, 0.0, 1.0 / 1.1);
                    *close = true;
                }
            });
        });
        egui::CollapsingHeader::new(RichText::new("Limpiar y cambiar la voz").strong()).id_salt("plm_voz").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if boton(ui, "Limpiador de voz", "Quita el ruido, los graves que retumban y empareja la voz") {
                    self.limpiar_voz_clip(id);
                    *close = true;
                }
                if boton(ui, "Eliminación de ruido", "Solo quita el ruido de fondo (aire, ventilador, zumbido)") {
                    self.quitar_ruido_clip(id);
                    *close = true;
                }
            });
            ui.label(RichText::new("Voice Changer").small().color(DIM));
            ui.horizontal_wrapped(|ui| {
                for (i, (n, ayuda)) in analisis::VOCES.iter().enumerate() {
                    if boton(ui, n, ayuda) {
                        self.cambiar_voz_clip(id, i);
                        *close = true;
                    }
                }
            });
        });
        // separar canciones: solo en la PC
        #[cfg(not(target_os = "android"))]
        egui::CollapsingHeader::new(RichText::new("Splitter (separar en pistas)").strong()).id_salt("plm_split").show(ui, |ui| {
            if ui.add(egui::Button::new(RichText::new("Separar con IA y recrear la canción…").strong()).min_size(Vec2::new(ui.available_width(), alto))).on_hover_text("La mejor calidad: voz con Mel-Band RoFormer y los instrumentos con Demucs; además toma el tempo y la tonalidad y la recrea con los instrumentos del estudio").clicked() {
                self.abrir_separador(Some(id));
                *close = true;
            }
            ui.label(RichText::new("Rápido, sin inteligencia artificial (aproximado):").small().color(DIM));
            for (t, modo) in [("2 pistas — voz e instrumental", Separar::Dos), ("4 pistas — voz, batería, bajo y otros", Separar::Cuatro), ("Batería — bombo, caja, platillos y resto", Separar::Bateria)] {
                if ui.add(egui::Button::new(t).min_size(Vec2::new(ui.available_width(), alto))).clicked() {
                    self.separar_clip(id, modo);
                    *close = true;
                }
            }
        });
        egui::CollapsingHeader::new(RichText::new("Analizar").strong()).id_salt("plm_analizar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if boton(ui, "Marcar tempo", "Detecta los bpm del audio y lo ajusta al tempo del proyecto") {
                    self.marcar_tempo_clip(id);
                    *close = true;
                }
                if boton(ui, "Audio a MIDI", "Pasa una melodía (voz, silbido, bajo) a notas en un patrón") {
                    self.audio_a_midi_clip(id);
                    *close = true;
                }
                if boton(ui, "Sonidos similares", "Busca en tus carpetas sonidos parecidos a este") {
                    self.similares_clip(id);
                    *close = true;
                }
            });
            if let Some(b) = self.p.audio_clip(id).map(|c| c.bpm).filter(|b| *b > 0.0 && (*b - self.p.bpm).abs() > 0.05) {
                if ui.add(egui::Button::new(format!("Usar {b:.1} bpm en todo el proyecto")).min_size(Vec2::new(ui.available_width(), alto))).clicked() {
                    self.snap();
                    self.p.bpm = b;
                    self.send();
                    self.msg = format!("Tempo del proyecto: {b:.1} bpm.");
                    *close = true;
                }
            }
        });
        egui::CollapsingHeader::new(RichText::new("Guardar el pasaje").strong()).id_salt("plm_guardar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if boton(ui, "Exportar como WAV", "Guarda lo que suena de este clip como un archivo WAV") {
                    self.exportar_pasaje(id);
                    *close = true;
                }
                if boton(ui, "Añadir a Mis sonidos", "Lo guarda en tu carpeta «Mis sonidos» para usarlo en otros proyectos") {
                    self.a_mis_sonidos(id);
                    *close = true;
                }
            });
        });
    }
}

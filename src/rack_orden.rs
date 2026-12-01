//! Channel Rack: duplicar canales y ordenarlos a gusto.
//! - Cada fila tiene un asa (seis puntitos) a la izquierda. Al agarrarla, la fila se levanta (sombra)
//!   y sigue al puntero; los demás canales se corren con una animación corta para abrirle el hueco
//!   donde va a caer, y al soltar baja suave a su lugar. El orden también es el del Mixer y los Pads.
//! - Clic derecho (o mantener apretado en el teléfono) sobre el nombre: duplicar con sus pasos y
//!   notas, duplicar vacío, subir o bajar.
use super::*;

/// Lo que tarda el hueco en abrirse o cerrarse, y la fila en levantarse y en bajar a su lugar.
const HUECO_S: f32 = 0.16;
const LEVANTAR_S: f64 = 0.14;
const ATERRIZAR_S: f64 = 0.18;

fn salida(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Arrastre de un canal en el Channel Rack.
#[derive(Clone, Default)]
pub(super) struct ArrastreRack {
    /// canal que se arrastra
    pub id: Option<u32>,
    /// dónde se agarró la fila (desde su esquina), su x y su ancho
    agarre: Vec2,
    x: f32,
    ancho: f32,
    /// alto de la fila con su separación (el tamaño del hueco)
    alto: f32,
    /// cada arrastre usa animaciones nuevas (así el hueco arranca abierto donde estaba la fila)
    sesion: u64,
    levantada: f64,
    /// al soltar: (canal, y desde donde baja, cuándo)
    aterrizaje: Option<(u32, f32, f64)>,
    /// filas del cuadro anterior
    filas_ant: Vec<(u32, Rect)>,
    /// solo para las pruebas: el puntero queda fijo a esta distancia del principio de la lista
    pub prueba: Option<f32>,
}

impl StudioApp {
    /// Asa para arrastrar la fila (va al principio de la fila).
    pub(super) fn rack_asa(&mut self, ui: &mut Ui, id: u32) {
        let (r, resp) = ui.allocate_exact_size(Vec2::new(16.0, 28.0), Sense::click_and_drag());
        let activo = self.rack_arrastre.id == Some(id);
        let col = if activo || resp.hovered() { Color32::from_gray(230) } else { Color32::from_gray(95) };
        for fila in 0..3 {
            for colu in 0..2 {
                ui.painter().circle_filled(Pos2::new(r.center().x - 3.0 + colu as f32 * 6.0, r.center().y - 6.0 + fila as f32 * 6.0), 1.6, col);
            }
        }
        if resp.hovered() || activo {
            ui.ctx().set_cursor_icon(if activo { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        if resp.drag_started() && self.rack_arrastre.aterrizaje.is_none() {
            let fila = self.rack_arrastre.filas_ant.iter().find(|f| f.0 == id).map(|f| f.1);
            if let (Some(fila), Some(p)) = (fila, resp.interact_pointer_pos()) {
                let sp = ui.spacing().item_spacing.y;
                let ahora = ui.input(|i| i.time);
                let a = &mut self.rack_arrastre;
                a.id = Some(id);
                a.agarre = p - fila.min;
                a.x = fila.left();
                a.ancho = fila.width();
                a.alto = fila.height() + sp;
                a.sesion += 1;
                a.levantada = ahora;
                self.open_set.remove(&id);
            }
        }
        resp.on_hover_text("Arrastra para mover el canal arriba o abajo");
    }

    /// Dibuja las filas del Channel Rack. Mientras arrastras un canal, los demás dejan el hueco
    /// donde va a caer (animado) y el canal flota encima siguiendo al puntero.
    pub(super) fn rack_lista(&mut self, ui: &mut Ui, ids: Vec<u32>, cur: Option<usize>) {
        let ahora = ui.input(|i| i.time);
        self.rack_arrastre.filas_ant = std::mem::take(&mut self.rack_filas);
        if let Some((_, _, t0)) = self.rack_arrastre.aterrizaje {
            if ahora - t0 >= ATERRIZAR_S {
                self.rack_arrastre.aterrizaje = None;
            }
        }
        let flotante = self.rack_arrastre.id.or(self.rack_arrastre.aterrizaje.map(|a| a.0));
        let Some(did) = flotante.filter(|d| ids.contains(d)) else {
            self.rack_arrastre.id = None;
            for id in ids {
                self.rack_row(ui, id, cur);
            }
            return;
        };
        let ctx = ui.ctx().clone();
        ctx.request_repaint();
        let alturas: std::collections::HashMap<u32, f32> = self.rack_arrastre.filas_ant.iter().map(|(i, r)| (*i, r.height())).collect();
        let sp = ui.spacing().item_spacing.y;
        let h = self.rack_arrastre.alto.max(10.0);
        let resto: Vec<u32> = ids.iter().copied().filter(|x| *x != did).collect();
        let (mut abajo, mut puntero) = ui.input(|i| (i.pointer.any_down(), i.pointer.interact_pos()));
        if let Some(dy) = self.rack_arrastre.prueba {
            abajo = true;
            puntero = Some(Pos2::new(0.0, ui.cursor().top() + dy));
        }
        let arrastrando = self.rack_arrastre.id.is_some();
        // dónde está la fila flotante y en qué lugar caería
        let y0 = ui.cursor().top();
        let y_flota = puntero.map(|p| p.y - self.rack_arrastre.agarre.y).unwrap_or(y0);
        let hueco = if arrastrando {
            let centro = y_flota + h / 2.0;
            let mut y = y0;
            let mut k = 0;
            for id in &resto {
                let hh = alturas.get(id).copied().unwrap_or(h - sp) + sp;
                if centro > y + hh / 2.0 {
                    k += 1;
                    y += hh;
                } else {
                    break;
                }
            }
            k
        } else {
            ids.iter().position(|x| *x == did).unwrap_or(0)
        };
        // las demás filas, con el hueco animado
        let ses = self.rack_arrastre.sesion;
        let mut y_hueco = y0;
        for (k, id) in resto.iter().enumerate() {
            let s = ctx.animate_value_with_time(egui::Id::new(("rack_hueco", ses, *id)), if k == hueco { h } else { 0.0 }, HUECO_S);
            if k == hueco {
                y_hueco = ui.cursor().top();
            }
            ui.add_space(s);
            self.rack_row(ui, *id, cur);
        }
        let s = ctx.animate_value_with_time(egui::Id::new(("rack_hueco_fin", ses)), if hueco == resto.len() { h } else { 0.0 }, HUECO_S);
        if hueco == resto.len() {
            y_hueco = ui.cursor().top();
        }
        ui.add_space(s);
        // la fila flotante: levantada mientras la arrastras, baja a su lugar al soltar
        let (y, lev) = if arrastrando {
            (y_flota, salida(((ahora - self.rack_arrastre.levantada) / LEVANTAR_S) as f32))
        } else {
            let (_, desde, t0) = self.rack_arrastre.aterrizaje.unwrap_or((did, y_hueco, ahora));
            let t = salida(((ahora - t0) / ATERRIZAR_S) as f32);
            (desde + (y_hueco - desde) * t, 1.0 - t)
        };
        let ancho = self.rack_arrastre.ancho;
        egui::Area::new(egui::Id::new("rack_flotante"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(self.rack_arrastre.x - 4.0, y - 3.0 * lev - 2.0))
            .interactable(true)
            .show(&ctx, |ui| {
                Frame::new()
                    .fill(lerp_col(BG, Color32::from_gray(38), lev))
                    .corner_radius(8)
                    .inner_margin(Margin::symmetric(4, 2))
                    .stroke(Stroke::new(1.0, Color32::from_white_alpha((60.0 * lev) as u8)))
                    .shadow(egui::Shadow { offset: [0, (4.0 * lev) as i8], blur: (12.0 * lev) as u8, spread: 0, color: Color32::from_black_alpha((110.0 * lev) as u8) })
                    .show(ui, |ui| {
                        ui.set_width(ancho);
                        self.rack_row(ui, did, cur);
                    });
            });
        // la fila flotante no cuenta como fila de la lista
        self.rack_filas.retain(|f| f.0 != did);
        // soltar: el canal queda en el hueco
        if arrastrando && !abajo {
            self.rack_arrastre.id = None;
            self.rack_arrastre.aterrizaje = Some((did, y, ahora));
            let mut nuevo = resto.clone();
            nuevo.insert(hueco.min(nuevo.len()), did);
            if nuevo != ids {
                self.snap();
                let mut canales = std::mem::take(&mut self.p.channels);
                let mut orden = vec![];
                for id in &nuevo {
                    if let Some(i) = canales.iter().position(|c| c.id == *id) {
                        orden.push(canales.remove(i));
                    }
                }
                orden.extend(canales);
                self.p.channels = orden;
                let nombre = self.p.channel(did).map(|c| c.name.clone()).unwrap_or_default();
                self.send();
                self.plugins_reload_all();
                self.msg = format!("«{nombre}» movido al lugar {}", hueco + 1);
            }
        }
    }

    /// Pruebas: deja el canal levantado a `dy` puntos del principio de la lista.
    pub(super) fn rack_prueba(&mut self, id: u32, dy: f32) {
        let a = &mut self.rack_arrastre;
        a.id = Some(id);
        a.agarre = Vec2::new(10.0, 14.0);
        a.x = 18.0;
        a.ancho = 1100.0;
        a.alto = 36.0;
        a.sesion += 1;
        a.prueba = Some(dy);
    }

    /// Mueve el canal un lugar arriba (-1) o abajo (+1).
    pub(super) fn rack_mover(&mut self, id: u32, d: i32) {
        let Some(i) = self.p.channels.iter().position(|c| c.id == id) else { return };
        let j = i as i32 + d;
        if j < 0 || j as usize >= self.p.channels.len() {
            return;
        }
        self.snap();
        self.p.channels.swap(i, j as usize);
        self.send();
        self.plugins_reload_all();
    }

    /// Duplica el canal justo debajo (con sus pasos y notas en todos los patrones, o vacío).
    pub(super) fn rack_duplicar(&mut self, id: u32, con_notas: bool) {
        if self.p.channels.len() >= crate::engine::MAX_CH {
            self.msg = "No caben más canales.".into();
            return;
        }
        let Some(i) = self.p.channels.iter().position(|c| c.id == id) else { return };
        self.snap();
        let nuevo = self.p.new_id();
        let mut c = self.p.channels[i].clone();
        c.id = nuevo;
        // nombre libre: «Kick 2», «Kick 3»…
        let base = c.name.trim_end_matches(|ch: char| ch.is_ascii_digit()).trim_end().to_string();
        let mut k = 2;
        while self.p.channels.iter().any(|x| x.name == format!("{base} {k}")) {
            k += 1;
        }
        c.name = format!("{base} {k}");
        let nombre = c.name.clone();
        self.p.channels.insert(i + 1, c);
        if con_notas {
            for p in self.p.patterns.iter_mut() {
                if let Some(s) = p.steps.get(&id).cloned() {
                    p.steps.insert(nuevo, s);
                }
                if let Some(n) = p.notes.get(&id).cloned() {
                    p.notes.insert(nuevo, n);
                }
                if let Some(a) = p.audio.get(&id).cloned() {
                    p.audio.insert(nuevo, a);
                }
            }
        }
        self.sel_ch = nuevo;
        self.send();
        self.plugins_reload_all();
        self.msg = format!("Canal duplicado: «{nombre}»{}", if con_notas { " con sus pasos y notas" } else { " (vacío)" });
    }

    /// Menú del canal (clic derecho o mantener en el nombre).
    pub(super) fn rack_menu(&mut self, ui: &mut Ui, id: u32) {
        let alto = if self.plat.mobile { 36.0 } else { 24.0 };
        let b = |ui: &mut Ui, t: &str| ui.add(egui::Button::new(t).min_size(Vec2::new(210.0, alto))).clicked();
        if b(ui, "Duplicar (con pasos y notas)") {
            ui.close();
            self.rack_duplicar(id, true);
        }
        if b(ui, "Duplicar vacío") {
            ui.close();
            self.rack_duplicar(id, false);
        }
        ui.separator();
        let i = self.p.channels.iter().position(|c| c.id == id).unwrap_or(0);
        if i > 0 && b(ui, "Subir") {
            ui.close();
            self.rack_mover(id, -1);
        }
        if i + 1 < self.p.channels.len() && b(ui, "Bajar") {
            ui.close();
            self.rack_mover(id, 1);
        }
    }

    /// Botón «Reiniciar» de la barra del Channel Rack, con su menú.
    pub(super) fn rack_boton_reiniciar(&mut self, ui: &mut Ui) {
        let r = ui.button(RichText::new("Reiniciar…").color(RED)).on_hover_text("Borrar todo lo del Channel Rack (se puede deshacer con Ctrl+Z)");
        egui::Popup::menu(&r).show(|ui| {
            ui.set_min_width(300.0);
            let alto = if self.plat.mobile { 40.0 } else { 30.0 };
            ui.label(RichText::new("¿Qué quieres borrar?").strong());
            ui.add_space(4.0);
            if ui
                .add(egui::Button::new(format!("Vaciar los pasos y las notas de «{}»", self.cur_pat().name)).min_size(Vec2::new(300.0, alto)))
                .on_hover_text("Los canales quedan; solo se borra lo escrito en este patrón")
                .clicked()
            {
                ui.close();
                self.rack_reiniciar(false);
            }
            if ui
                .add(egui::Button::new(RichText::new("Dejar el Channel Rack como nuevo").color(RED)).min_size(Vec2::new(300.0, alto)))
                .on_hover_text("Quita todos los canales (con sus pasos, notas y clips de audio) y pone los de un proyecto nuevo")
                .clicked()
            {
                ui.close();
                self.rack_reiniciar(true);
            }
            ui.label(RichText::new("Se puede deshacer con Ctrl+Z.").small().color(DIM));
        });
    }

    /// Reinicia el Channel Rack: `todo` = canales nuevos; si no, vacía el patrón elegido.
    pub(super) fn rack_reiniciar(&mut self, todo: bool) {
        self.snap();
        if !todo {
            let pid = self.sel_pat;
            if let Some(p) = self.p.pattern_mut(pid) {
                for a in p.steps.values_mut() {
                    a.iter_mut().for_each(|v| *v = 0.0);
                }
                for n in p.notes.values_mut() {
                    n.clear();
                }
            }
            self.roll_sel.clear();
            self.msg = "Patrón vacío: se borraron todos los pasos y notas (Ctrl+Z para volver).".into();
            self.send();
            return;
        }
        let viejos: Vec<u32> = self.p.channels.iter().map(|c| c.id).collect();
        // los canales de un proyecto nuevo, con ids que no choquen con los de este proyecto
        let base = crate::templates::build(0);
        let mut nuevos = vec![];
        for mut c in base.channels {
            c.id = self.p.new_id();
            nuevos.push(c);
        }
        for p in self.p.patterns.iter_mut() {
            for id in &viejos {
                p.steps.remove(id);
                p.notes.remove(id);
                p.audio.remove(id);
            }
            let n = p.len_steps() as usize;
            for c in &nuevos {
                if c.inst.is_drum() {
                    p.steps.insert(c.id, vec![0.0; n]);
                }
            }
        }
        self.p.audio_clips.retain(|a| !viejos.contains(&a.ch));
        self.p.autos.retain(|a| a.target.channel().is_none_or(|ch| !viejos.contains(&ch)));
        self.p.channels = nuevos;
        self.open_set.clear();
        self.roll_sel.clear();
        self.fix_selection();
        self.send();
        self.plugins_reload_all();
        self.msg = "Channel Rack reiniciado con los canales de un proyecto nuevo (Ctrl+Z para volver).".into();
    }
}

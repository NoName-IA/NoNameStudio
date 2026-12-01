//! Ventana «Actualizar NoName Studio»: al abrir la app se busca en GitHub si hay una versión nueva
//! (sin molestar si no hay o si no hay Internet) y también con «Buscar actualización…» en Archivo.
//! PC: baja el .exe nuevo y reinicia ya actualizada. Teléfono: baja el APK y abre el instalador.
//! Dos modos (Ajustes > General > Actualizaciones):
//! - Automática: al encontrar una versión nueva la baja sola; en la PC la deja instalada para la
//!   próxima vez que abras la app (en el teléfono Android pide el toque en «Instalar»).
//! - Manual: no baja nada sola; aparece una campana arriba con una bolita cuando hay una nueva.
use super::*;
use crate::actualizar::{self, Nueva};
use std::sync::Mutex;

#[derive(Clone, Default)]
pub(super) enum EstadoAct {
    #[default]
    Nada,
    Buscando,
    AlDia,
    Hay(Nueva),
    Bajando(Nueva, f32),
    /// bajada: en la PC la ruta del .exe nuevo, en el teléfono la Uri del APK
    Lista(Nueva, String),
    /// PC, actualización automática: ya cambiada, se usa al volver a abrir
    Instalada(Nueva),
    Error(String),
}

#[derive(Default)]
pub(super) struct Actualiz {
    pub estado: Arc<Mutex<EstadoAct>>,
    /// ya se buscó al abrir la app
    auto: bool,
    /// ya se atendió lo encontrado (pedido por el usuario o la bajada automática ya empezó)
    manual: bool,
    /// versión que la actualización automática ya instaló
    auto_lista: Option<String>,
    /// recién actualizada: versión y cuándo empezó el aviso (-1 = todavía no se mostró)
    pub recien: Option<(String, f64)>,
}

/// Curva que arranca rápido y frena al llegar.
fn salida(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Anillo de progreso animado: el arco crece con el avance y un brillo le da la vuelta; en el centro,
/// una flecha que baja (descargando). `hecho` = terminado: el anillo se cierra y aparece un visto.
fn anillo(p: &egui::Painter, c: Pos2, r: f32, avance: f32, tiempo: f64, hecho: bool) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let grueso = (r * 0.16).max(2.0);
    p.circle_stroke(c, r, Stroke::new(grueso, Color32::from_gray(48)));
    let arco = |a0: f32, a1: f32, col: Color32, g: f32| {
        let n = (((a1 - a0).abs() / TAU) * 48.0).ceil().max(2.0) as usize;
        let pts: Vec<Pos2> = (0..=n)
            .map(|k| {
                let a = a0 + (a1 - a0) * k as f32 / n as f32;
                c + Vec2::new(a.cos(), a.sin()) * r
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(g, col)));
    };
    let ini = -FRAC_PI_2;
    let av = if hecho { 1.0 } else { avance.clamp(0.0, 1.0) };
    if av > 0.002 {
        arco(ini, ini + TAU * av, Color32::from_gray(235), grueso);
    }
    if !hecho {
        // brillo que da vueltas (se ve que está trabajando aunque el avance vaya lento)
        let giro = (tiempo as f32 * 4.2) % TAU;
        arco(ini + giro, ini + giro + 0.9, Color32::from_white_alpha(110), grueso * 0.7);
        // flecha que baja
        let fase = ((tiempo * 1.6) % 1.0) as f32;
        let dy = (fase - 0.5) * r * 0.5;
        let alfa = (1.0 - (fase - 0.5).abs() * 2.0).clamp(0.0, 1.0);
        let col = Color32::from_white_alpha((70.0 + 185.0 * alfa) as u8);
        let s = r * 0.32;
        let pc = c + Vec2::new(0.0, dy);
        let st = Stroke::new((r * 0.11).max(1.5), col);
        p.line_segment([pc + Vec2::new(0.0, -s), pc + Vec2::new(0.0, s)], st);
        p.line_segment([pc + Vec2::new(-s * 0.7, s * 0.3), pc + Vec2::new(0.0, s)], st);
        p.line_segment([pc + Vec2::new(s * 0.7, s * 0.3), pc + Vec2::new(0.0, s)], st);
    } else {
        // visto
        let s = r * 0.42;
        let st = Stroke::new((r * 0.13).max(2.0), Color32::from_gray(235));
        p.line_segment([c + Vec2::new(-s, 0.0), c + Vec2::new(-s * 0.25, s * 0.7)], st);
        p.line_segment([c + Vec2::new(-s * 0.25, s * 0.7), c + Vec2::new(s, -s * 0.6)], st);
    }
}

fn leer(a: &Arc<Mutex<EstadoAct>>) -> EstadoAct {
    a.lock().map(|e| e.clone()).unwrap_or_default()
}

fn poner(a: &Arc<Mutex<EstadoAct>>, e: EstadoAct, ctx: &Option<egui::Context>) {
    if let Ok(mut x) = a.lock() {
        *x = e;
    }
    if let Some(c) = ctx {
        c.request_repaint();
    }
}

impl StudioApp {
    /// Busca en otro hilo. `manual` = lo pidió el usuario (se abre la ventana pase lo que pase).
    pub(super) fn buscar_actualizacion(&mut self, manual: bool) {
        if matches!(leer(&self.actualiz.estado), EstadoAct::Buscando | EstadoAct::Bajando(..)) {
            return;
        }
        self.actualiz.manual = manual;
        if manual {
            self.open_win(Win::Actualizar);
        }
        let estado = self.actualiz.estado.clone();
        let ctx = self.ctx.clone();
        poner(&estado, EstadoAct::Buscando, &ctx);
        std::thread::spawn(move || {
            let e = match actualizar::buscar() {
                Ok(Some(n)) => EstadoAct::Hay(n),
                Ok(None) => EstadoAct::AlDia,
                Err(e) => EstadoAct::Error(e),
            };
            poner(&estado, e, &ctx);
        });
    }

    /// Cada cuadro: la búsqueda al abrir la app y qué hacer si salió una versión nueva.
    pub(super) fn actualizacion_paso(&mut self) {
        if !self.actualiz.auto {
            self.actualiz.auto = true;
            #[cfg(not(target_os = "android"))]
            actualizar::limpiar();
            // primera vez con esta versión: sus novedades
            self.novedades_al_abrir();
            // NN_SIN_ACTUALIZAR=1: no buscar (pruebas)
            if std::env::var("NN_SIN_ACTUALIZAR").is_err() {
                self.buscar_actualizacion(false);
            }
        }
        match leer(&self.actualiz.estado) {
            // automática: se baja sola (en modo manual solo se prende la bolita de la campana)
            EstadoAct::Hay(n) if !self.actualiz.manual && !self.settings.act_manual => {
                self.actualiz.manual = true;
                self.bajar_actualizacion(n);
            }
            EstadoAct::Lista(n, destino) if !self.settings.act_manual && !self.wins.contains(&Win::Actualizar) && self.actualiz.auto_lista != Some(n.version.clone()) => {
                self.actualiz.auto_lista = Some(n.version.clone());
                #[cfg(not(target_os = "android"))]
                match actualizar::instalar_para_despues(Path::new(&destino)) {
                    Ok(()) => {
                        self.msg = format!("NoName Studio {} quedó instalada: se usa la próxima vez que abras la app.", n.version);
                        poner(&self.actualiz.estado, EstadoAct::Instalada(n), &self.ctx);
                    }
                    Err(e) => poner(&self.actualiz.estado, EstadoAct::Error(e), &self.ctx),
                }
                // en el teléfono hace falta el toque de «Instalar»
                #[cfg(target_os = "android")]
                {
                    let _ = destino;
                    self.open_win(Win::Actualizar);
                }
            }
            _ => {}
        }
    }

    /// Pruebas: finge una descarga en curso.
    pub(super) fn fingir_bajada(&mut self, avance: f32) {
        self.actualiz.auto = true;
        self.actualiz.manual = true;
        let n = Nueva { version: "9.9.9".into(), notas: String::new(), url: String::new(), tam: 53_000_000 };
        poner(&self.actualiz.estado, EstadoAct::Bajando(n, avance), &self.ctx);
    }

    /// Pruebas: finge que hay una versión nueva.
    pub(super) fn fingir_actualizacion(&mut self) {
        self.actualiz.auto = true;
        self.actualiz.manual = true;
        let n = Nueva { version: "9.9.9".into(), notas: "Prueba".into(), url: String::new(), tam: 14_000_000 };
        poner(&self.actualiz.estado, EstadoAct::Hay(n), &self.ctx);
    }

    /// Avisos flotantes: la pastilla animada mientras se baja (abajo a la derecha) y el aviso
    /// «Se actualizó a …» la primera vez que se abre la versión nueva.
    pub(super) fn avisos_actualizacion(&mut self, ctx: &egui::Context) {
        let ahora = ctx.input(|i| i.time);
        let pantalla = ctx.content_rect();
        let movil = self.plat.mobile;
        let abajo = if movil { 56.0 } else { 40.0 };
        // ---- pastilla de la descarga (también en modo automático, donde no hay ventana)
        let estado = leer(&self.actualiz.estado);
        let (ver, avance, hecho) = match &estado {
            EstadoAct::Bajando(n, f) => (Some(n.version.clone()), *f, false),
            EstadoAct::Lista(n, _) | EstadoAct::Instalada(n) => (Some(n.version.clone()), 1.0, true),
            _ => (None, 0.0, false),
        };
        let id_p = egui::Id::new("act_pastilla");
        let mostrar = ver.is_some() && !self.wins.contains(&Win::Actualizar);
        let t = ctx.animate_bool_with_time(id_p, mostrar, 0.25);
        if t > 0.0 {
            if let Some(v) = ver.clone().or_else(|| ctx.data(|d| d.get_temp::<String>(id_p.with("v")))) {
                ctx.data_mut(|d| d.insert_temp(id_p.with("v"), v.clone()));
                let k = salida(t);
                let tam = Vec2::new(if movil { 300.0 } else { 270.0 }, if movil { 58.0 } else { 50.0 });
                let pos = Pos2::new(pantalla.right() - tam.x - 16.0, pantalla.bottom() - abajo - tam.y + (1.0 - k) * 24.0);
                let resp = egui::Area::new(id_p).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
                    ui.multiply_opacity(k);
                    let (r, resp) = ui.allocate_exact_size(tam, Sense::click());
                    let p = ui.painter();
                    p.rect_filled(r.translate(Vec2::new(0.0, 4.0)), 99, Color32::from_black_alpha(90));
                    p.rect_filled(r, 99, Color32::from_gray(26));
                    p.rect_stroke(r, 99, Stroke::new(1.0, Color32::from_gray(58)), StrokeKind::Inside);
                    let rr = tam.y * 0.3;
                    anillo(p, Pos2::new(r.left() + tam.y * 0.55, r.center().y), rr, avance, ahora, hecho);
                    let x = r.left() + tam.y * 1.05;
                    let (t1, t2) = if hecho {
                        (format!("Versión {v} lista"), "Toca para ver".to_string())
                    } else {
                        (format!("Actualizando a la {v}"), format!("{:.0} %", avance * 100.0))
                    };
                    p.text(Pos2::new(x, r.center().y - 8.0), Align2::LEFT_CENTER, t1, FontId::proportional(13.5), Color32::WHITE);
                    p.text(Pos2::new(x, r.center().y + 9.0), Align2::LEFT_CENTER, t2, FontId::proportional(11.0), DIM);
                    resp
                });
                if resp.inner.clicked() {
                    self.open_win(Win::Actualizar);
                }
                ctx.request_repaint();
            }
        }
        // ---- «Se actualizó a la versión …»
        if let Some((v, t0)) = self.actualiz.recien.clone() {
            let t0 = if t0 < 0.0 {
                self.actualiz.recien = Some((v.clone(), ahora));
                ahora
            } else {
                t0
            };
            let e = (ahora - t0) as f32;
            const DURA: f32 = 5.0;
            if e > DURA {
                self.actualiz.recien = None;
            } else {
                // entra subiendo (0,35 s), se queda y se desvanece al final (0,5 s)
                let entra = salida(e / 0.35);
                let sale = ((DURA - e) / 0.5).clamp(0.0, 1.0);
                let a = entra * sale;
                let tam = Vec2::new(if movil { 400.0 } else { 360.0 }, if movil { 54.0 } else { 46.0 });
                let pos = Pos2::new(pantalla.center().x - tam.x / 2.0, pantalla.bottom() - abajo - tam.y + (1.0 - entra) * 30.0);
                egui::Area::new(egui::Id::new("act_recien")).order(egui::Order::Tooltip).fixed_pos(pos).interactable(false).show(ctx, |ui| {
                    ui.multiply_opacity(a);
                    let (r, _) = ui.allocate_exact_size(tam, Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r.translate(Vec2::new(0.0, 4.0)), 99, Color32::from_black_alpha(90));
                    p.rect_filled(r, 99, Color32::from_gray(232));
                    // visto que se dibuja de a poco
                    let c = Pos2::new(r.left() + tam.y * 0.55, r.center().y);
                    p.circle_filled(c, tam.y * 0.3, Color32::from_gray(20));
                    let tr = salida((e - 0.2) / 0.4);
                    if tr > 0.0 {
                        let s = tam.y * 0.13;
                        let a0 = c + Vec2::new(-s, 0.0);
                        let a1 = c + Vec2::new(-s * 0.25, s * 0.7);
                        let a2 = c + Vec2::new(s, -s * 0.6);
                        let st = Stroke::new(2.4, Color32::from_gray(235));
                        let k1 = (tr * 2.0).min(1.0);
                        p.line_segment([a0, a0 + (a1 - a0) * k1], st);
                        if tr > 0.5 {
                            let k2 = (tr - 0.5) * 2.0;
                            p.line_segment([a1, a1 + (a2 - a1) * k2], st);
                        }
                    }
                    p.text(Pos2::new(r.left() + tam.y * 1.05, r.center().y), Align2::LEFT_CENTER, format!("NoName Studio se actualizó a la versión {v}"), FontId::proportional(13.5), Color32::from_gray(18));
                });
                ctx.request_repaint();
            }
        }
    }

    /// ¿Hay una versión nueva esperando? (para la bolita de la campana)
    fn hay_nueva(&self) -> bool {
        matches!(leer(&self.actualiz.estado), EstadoAct::Hay(_) | EstadoAct::Bajando(..) | EstadoAct::Lista(..) | EstadoAct::Instalada(_))
    }

    /// Campana de la barra de arriba (solo con actualizaciones manuales).
    pub(super) fn campana(&mut self, ui: &mut Ui) {
        let hay = self.hay_nueva();
        let ayuda = if hay { "Hay una versión nueva de NoName Studio" } else { "Actualizaciones: ya tienes la última versión" };
        let r = icon_button(ui, Ic::Campana, Vec2::new(34.0, 28.0), false, None).on_hover_text(ayuda);
        let t = ui.ctx().animate_bool_with_time(r.id.with("bolita"), hay, 0.25);
        if t > 0.0 {
            // bolita arriba a la derecha (aparece creciendo)
            let c = Pos2::new(r.rect.right() - 6.0, r.rect.top() + 5.0);
            let p = ui.painter();
            p.circle_filled(c, 5.5 * t, Color32::from_gray(20));
            p.circle_filled(c, 4.0 * t, Color32::from_rgb(235, 64, 64));
        }
        if r.clicked() {
            if hay {
                self.open_win(Win::Actualizar);
            } else {
                self.buscar_actualizacion(true);
            }
        }
    }

    /// Ajustes > General > Actualizaciones.
    pub(super) fn ajustes_actualizaciones(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Actualizaciones").strong().size(15.0).color(ACCENT2));
        ui.add_space(4.0);
        let alto = if self.plat.mobile { 38.0 } else { 28.0 };
        ui.horizontal(|ui| {
            for (manual, nombre) in [(false, "Automática"), (true, "Manual")] {
                if ui.add(egui::Button::selectable(self.settings.act_manual == manual, nombre).min_size(Vec2::new(110.0, alto))).clicked() {
                    self.settings.act_manual = manual;
                }
            }
        });
        let nota = if self.settings.act_manual {
            "No se baja nada solo: cuando haya una versión nueva, la campana de arriba muestra una bolita. Tócala para ver qué trae e instalarla."
        } else if cfg!(target_os = "android") {
            "Las versiones nuevas se bajan solas; Android te pide un toque en «Instalar»."
        } else {
            "Las versiones nuevas se bajan e instalan solas, y se usan la próxima vez que abras la app."
        };
        ui.label(RichText::new(nota).small().color(DIM));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("Buscar actualización ahora").min_size(Vec2::new(0.0, alto))).clicked() {
                self.buscar_actualizacion(true);
            }
            ui.label(RichText::new(format!("Versión {}", actualizar::version_actual())).small().color(DIM));
        });
    }

    fn bajar_actualizacion(&mut self, n: Nueva) {
        let estado = self.actualiz.estado.clone();
        let ctx = self.ctx.clone();
        poner(&estado, EstadoAct::Bajando(n.clone(), 0.0), &ctx);
        std::thread::spawn(move || {
            let avance = |f: f32| poner(&estado, EstadoAct::Bajando(n.clone(), f), &ctx);
            let r = actualizar::bajar(&n, &avance);
            let e = match r {
                #[cfg(not(target_os = "android"))]
                Ok(ruta) => EstadoAct::Lista(n.clone(), ruta.to_string_lossy().to_string()),
                #[cfg(target_os = "android")]
                Ok(uri) => EstadoAct::Lista(n.clone(), uri),
                Err(e) => EstadoAct::Error(e),
            };
            poner(&estado, e, &ctx);
        });
    }

    /// Contenido de la ventana.
    pub(super) fn actualizar_window(&mut self, ui: &mut Ui) {
        let alto = if self.plat.mobile { 40.0 } else { 30.0 };
        ui.set_width(if self.plat.mobile { 460.0 } else { 420.0 });
        ui.label(RichText::new(format!("Tienes la versión {}", actualizar::version_actual())).color(DIM));
        ui.add_space(6.0);
        match leer(&self.actualiz.estado) {
            EstadoAct::Nada | EstadoAct::Buscando => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Buscando una versión nueva…");
                });
            }
            EstadoAct::AlDia => {
                ui.label(RichText::new("Ya tienes la última versión.").strong());
                ui.add_space(6.0);
                if ui.add(egui::Button::new("Buscar otra vez").min_size(Vec2::new(0.0, alto))).clicked() {
                    self.buscar_actualizacion(true);
                }
            }
            EstadoAct::Error(e) => {
                ui.label(RichText::new(format!("No se pudo actualizar: {e}.")).color(ACCENT2));
                ui.add_space(6.0);
                if ui.add(egui::Button::new("Intentar otra vez").min_size(Vec2::new(0.0, alto))).clicked() {
                    self.buscar_actualizacion(true);
                }
            }
            EstadoAct::Hay(n) => {
                ui.label(RichText::new(format!("Hay una versión nueva: {}", n.version)).strong().size(15.0));
                if n.tam > 0 {
                    ui.label(RichText::new(format!("Descarga de {:.0} MB.", n.tam as f64 / 1_048_576.0)).small().color(DIM));
                }
                if !n.notas.is_empty() {
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                        ui.label(&n.notas);
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Actualizar ahora").strong()).min_size(Vec2::new(150.0, alto))).clicked() {
                        self.bajar_actualizacion(n.clone());
                    }
                    if ui.add(egui::Button::new("Ahora no").min_size(Vec2::new(0.0, alto))).on_hover_text("Cerrar: puedes instalarla después desde Archivo > «Buscar actualización…»").clicked() {
                        self.settings.act_omitida = n.version.clone();
                        self.save_settings();
                        self.wins.retain(|w| *w != Win::Actualizar);
                    }
                });
            }
            EstadoAct::Instalada(n) => {
                ui.label(RichText::new(format!("La versión {} ya está instalada.", n.version)).strong());
                ui.label(RichText::new("Se usa la próxima vez que abras la app, o reinicia ahora.").small().color(DIM));
                ui.add_space(6.0);
                #[cfg(not(target_os = "android"))]
                {
                    let texto = if self.cambios { "Guardar y reiniciar" } else { "Reiniciar ahora" };
                    if ui.add(egui::Button::new(RichText::new(texto).strong()).min_size(Vec2::new(170.0, alto))).clicked() && (!self.cambios || self.guardar(false)) {
                        self.save_settings();
                        if let Err(e) = actualizar::reiniciar() {
                            poner(&self.actualiz.estado, EstadoAct::Error(e), &self.ctx);
                        }
                    }
                }
            }
            EstadoAct::Bajando(n, f) => {
                let tiempo = ui.input(|i| i.time);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
                    anillo(ui.painter(), r.center(), 30.0, f, tiempo, false);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.add_space(12.0);
                        ui.label(RichText::new(format!("Bajando la versión {}…", n.version)).strong());
                        let mb = |b: f64| b / 1_048_576.0;
                        let txt = if n.tam > 0 {
                            format!("{:.0} % · {:.1} de {:.1} MB", f * 100.0, mb(n.tam as f64 * f as f64), mb(n.tam as f64))
                        } else {
                            format!("{:.0} %", f * 100.0)
                        };
                        ui.label(RichText::new(txt).small().color(DIM));
                    });
                });
                ui.ctx().request_repaint();
            }
            EstadoAct::Lista(n, destino) => {
                #[cfg(not(target_os = "android"))]
                {
                    ui.label(RichText::new(format!("La versión {} está lista.", n.version)).strong());
                    let texto = if self.cambios { "Guardar y reiniciar" } else { "Reiniciar ahora" };
                    ui.label(RichText::new("La app se cierra y se vuelve a abrir ya actualizada.").small().color(DIM));
                    ui.add_space(6.0);
                    if ui.add(egui::Button::new(RichText::new(texto).strong()).min_size(Vec2::new(170.0, alto))).clicked() {
                        // primero se guarda el proyecto (si lo cancelas, no se reinicia)
                        if !self.cambios || self.guardar(false) {
                            self.save_settings();
                            if let Err(e) = actualizar::instalar_y_reiniciar(Path::new(&destino)) {
                                poner(&self.actualiz.estado, EstadoAct::Error(e), &self.ctx);
                            }
                        }
                    }
                }
                #[cfg(target_os = "android")]
                {
                    ui.label(RichText::new(format!("La versión {} está bajada.", n.version)).strong());
                    ui.label(RichText::new("Toca «Instalar» y luego «Instalar» en la ventana de Android. Si Android pide permitir «Instalar apps desconocidas», actívalo para NoName Studio, vuelve y toca «Instalar» otra vez.").small().color(DIM));
                    ui.add_space(6.0);
                    if ui.add(egui::Button::new(RichText::new("Instalar").strong()).min_size(Vec2::new(170.0, alto))).clicked() {
                        // guarda el proyecto antes: Android cierra la app al instalar
                        if self.cambios {
                            self.guardar(false);
                        }
                        self.save_settings();
                        actualizar::instalar(&destino);
                    }
                }
            }
        }
    }
}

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

    /// Pruebas: finge que hay una versión nueva.
    pub(super) fn fingir_actualizacion(&mut self) {
        self.actualiz.auto = true;
        self.actualiz.manual = true;
        let n = Nueva { version: "9.9.9".into(), notas: "Prueba".into(), url: String::new(), tam: 14_000_000 };
        poner(&self.actualiz.estado, EstadoAct::Hay(n), &self.ctx);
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
                ui.label(format!("Bajando la versión {}…", n.version));
                ui.add(egui::ProgressBar::new(f).show_percentage());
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

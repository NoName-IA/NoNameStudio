//! Pestaña «Letra» del panel «Letras y notas». Con «Karaoke» encendido la letra se ilumina como en
//! Spotify: la línea que se canta queda blanca, las que ya pasaron en gris claro y las que vienen
//! oscuras, y el panel la va siguiendo solo. Tocar una línea salta ahí. Apagado, la letra es texto
//! normal para escribirla o corregirla (los cambios mantienen los tiempos de las palabras).
use super::*;

/// Cuánto antes de la primera palabra la línea ya se enciende (segundos), como en Spotify.
const ANTES: f32 = 0.25;
/// Tamaño de la letra en el karaoke.
const TAM: f32 = 21.0;
/// Familia de la fuente en negrita (la de Spotify es gruesa).
const NEGRITA: &str = "negrita";
/// Animación de la letra que llega: cuánto tarda cada línea en entrar y cuánto después entra la siguiente.
const ENTRA: f64 = 0.55;
const ESCALON: f64 = 0.06;
/// Desde la línea 18 todas entran juntas (que una letra larga no tarde en aparecer).
const ESCALONES: usize = 18;

impl StudioApp {
    /// Llegó una letra nueva (del separador): queda en la pestaña Letra con el karaoke, y se anima
    /// cuando el panel Letras está abierto (si está cerrado, al abrirlo; el botón «Letras» brilla).
    pub(super) fn letra_llego(&mut self) {
        self.letras_tab = 1;
        self.letras_karaoke = true;
        self.karaoke_ultima = None;
        self.letra_nueva = true;
        self.letra_anim = None;
    }

    /// Brillo que late alrededor del botón «Letras» mientras la letra nueva no se ve.
    pub(super) fn letra_nueva_brillo(&self, ui: &Ui, r: Rect) {
        let t = ui.input(|i| i.time);
        let latido = (0.5 - 0.5 * (t * std::f64::consts::TAU / 1.6).cos()) as f32;
        let p = ui.painter();
        p.rect_stroke(r.expand(1.5 + 2.5 * latido), CornerRadius::same(7), Stroke::new(1.5, Color32::from_white_alpha((60.0 + 150.0 * (1.0 - latido)) as u8)), egui::StrokeKind::Outside);
        // puntito de «nuevo»
        p.circle_filled(r.right_top() + Vec2::new(-3.0, 3.0), 3.5, Color32::WHITE);
        ui.ctx().request_repaint();
    }

    /// Cuánto entró la línea `i` de la letra que llega (0 = todavía no se ve, 1 = ya está).
    fn letra_entrada(&self, ahora: f64, i: usize) -> f32 {
        let Some(t0) = self.letra_anim else { return 1.0 };
        let k = ((ahora - t0 - ESCALON * i.min(ESCALONES) as f64) / ENTRA).clamp(0.0, 1.0) as f32;
        // sale rápido y se asienta suave
        1.0 - (1.0 - k).powi(3)
    }

    /// Segundo de la canción que suena ahora (None si no suena la canción).
    fn karaoke_ahora(&self) -> Option<f32> {
        // prueba visual: NN_KARAOKE_T finge que la canción suena en ese segundo
        static FINGIDO: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
        if let Some(t) = FINGIDO.get_or_init(|| std::env::var("NN_KARAOKE_T").ok().and_then(|t| t.parse().ok())) {
            return Some(*t);
        }
        (self.playing() && self.song_mode).then(|| (self.pos_suave() * self.p.step_secs()) as f32)
    }

    /// Línea que se canta en el segundo `t` (sigue encendida hasta que empieza la siguiente).
    fn karaoke_linea(&self, t: f32) -> Option<usize> {
        let k = &self.p.karaoke;
        let i = k.iter().rposition(|l| l.first().is_some_and(|p| p.a - ANTES <= t))?;
        // después de la última palabra de la última línea, nada queda encendido
        let fin = k[i].last().map(|p| p.b).unwrap_or(0.0);
        (i + 1 < k.len() || t <= fin + 1.5).then_some(i)
    }

    /// Carga una fuente en negrita del sistema la primera vez (estará lista en el siguiente cuadro).
    fn karaoke_fuente(&mut self, ctx: &egui::Context) -> FontId {
        match self.negrita {
            2 => return FontId::new(TAM, egui::FontFamily::Name(NEGRITA.into())),
            1 => self.negrita = 2,
            0 => {
                let rutas: &[&str] = if cfg!(target_os = "android") {
                    &["/system/fonts/Roboto-Bold.ttf", "/system/fonts/Roboto-Black.ttf"]
                } else {
                    &["C:\\Windows\\Fonts\\segoeuib.ttf", "C:\\Windows\\Fonts\\arialbd.ttf"]
                };
                self.negrita = 3;
                if let Some(datos) = rutas.iter().find_map(|r| std::fs::read(r).ok()) {
                    ctx.add_font(egui::epaint::text::FontInsert::new(
                        NEGRITA,
                        egui::FontData::from_owned(datos),
                        vec![egui::epaint::text::InsertFontFamily { family: egui::FontFamily::Name(NEGRITA.into()), priority: egui::epaint::text::FontPriority::Highest }],
                    ));
                    self.negrita = 1;
                }
            }
            _ => {}
        }
        FontId::proportional(TAM)
    }

    /// Pestaña «Letra»: el botón «Karaoke» y debajo la letra iluminada o el texto para escribir.
    pub(super) fn letra_view(&mut self, ui: &mut Ui) {
        // la letra nueva se anima la primera vez que se ve (con el panel abierto)
        if self.letra_nueva {
            self.letra_nueva = false;
            self.letra_anim = (!self.p.karaoke.is_empty() && !ui.ctx().global_style().animation_time.eq(&0.0)).then(|| ui.input(|i| i.time));
        }
        let hay = !self.p.karaoke.is_empty();
        if !hay {
            self.letras_karaoke = false;
        }
        ui.horizontal(|ui| {
            // interruptor que siempre se ve como tal (el botón apagado parecía texto suelto)
            let mut on = self.letras_karaoke;
            let ayuda = if on { "Apagar: la letra deja de seguir la canción y la puedes corregir" } else { "Encender: la letra se ilumina y sigue la canción mientras suena" };
            ui.add_enabled_ui(hay, |ui| {
                let r1 = ui.add(egui::Label::new(RichText::new("Karaoke").strong().size(14.0)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                let r2 = masterizado_view::interruptor(ui, &mut on).on_hover_cursor(egui::CursorIcon::PointingHand);
                if r1.clicked() {
                    on = !on;
                }
                if hay {
                    r1.on_hover_text(ayuda);
                    r2.on_hover_text(ayuda);
                } else {
                    r2.on_disabled_hover_text("Saca la letra de tu canción en el separador para usar el karaoke");
                }
            });
            if on != self.letras_karaoke {
                self.letras_karaoke = on;
                self.karaoke_ultima = None;
            }
            if hay && !self.letras_karaoke {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Quitar karaoke").on_hover_text("Deja solo el texto, sin los tiempos de cada palabra").clicked() {
                        self.snap();
                        self.p.karaoke.clear();
                        self.cambios = true;
                    }
                });
            }
        });
        ui.add_space(8.0);
        if self.letras_karaoke {
            self.karaoke_view(ui);
            return;
        }
        let antes = self.p.letra.clone();
        egui::ScrollArea::vertical().id_salt("letra_texto").show(ui, |ui| {
            let r = ui.add_sized(
                [ui.available_width(), ui.available_height().max(200.0)],
                egui::TextEdit::multiline(&mut self.p.letra).hint_text("Escribe aquí la letra de tu canción…").font(FontId::proportional(14.5)).frame(Frame::NONE),
            );
            if r.gained_focus() {
                self.snap();
            }
        });
        if self.p.letra != antes {
            self.cambios = true;
            if !self.p.karaoke.is_empty() {
                self.p.karaoke = reacomodar(&self.p.karaoke, &self.p.letra);
            }
        }
    }

    /// La letra sincronizada, iluminada línea por línea como en Spotify.
    fn karaoke_view(&mut self, ui: &mut Ui) {
        let fuente = self.karaoke_fuente(ui.ctx());
        let ahora = self.karaoke_ahora();
        let activa = ahora.and_then(|t| self.karaoke_linea(t));
        if ahora.is_none() {
            ui.label(RichText::new("Dale play a la canción (modo SONG) y la letra se ilumina mientras suena. Toca una línea para saltar ahí.").small().color(DIM));
            ui.add_space(6.0);
        }
        // si mueves la letra a mano, deja de seguirla unos segundos (como en Spotify)
        let id_mano = egui::Id::new("karaoke_mano");
        let ahora_ui = ui.input(|i| i.time);
        let mano: f64 = ui.ctx().data(|d| d.get_temp(id_mano)).unwrap_or(f64::NEG_INFINITY);
        let cambio = activa != self.karaoke_ultima;
        self.karaoke_ultima = activa;
        let seguir = activa.is_some() && ahora_ui - mano > 3.0;
        let mut saltar: Option<f32> = None;
        let ancho = ui.available_width();
        let ctx = ui.ctx().clone();
        // la animación de la letra que llega: empieza arriba y termina sola
        let anim_t = ui.input(|i| i.time);
        let empieza = self.letra_anim.is_some_and(|t0| t0 == anim_t);
        if let Some(t0) = self.letra_anim {
            let ultima = self.p.karaoke.len().saturating_sub(1).min(ESCALONES);
            if anim_t - t0 > ESCALON * ultima as f64 + ENTRA {
                self.letra_anim = None;
            } else {
                ui.ctx().request_repaint();
            }
        }
        let mut area = egui::ScrollArea::vertical().id_salt("karaoke").auto_shrink([false, false]);
        if empieza {
            area = area.vertical_scroll_offset(0.0);
        }
        let entradas: Vec<f32> = (0..self.p.karaoke.len()).map(|i| self.letra_entrada(anim_t, i)).collect();
        let salida = area.show(ui, |ui| {
            ui.set_width(ancho);
            // un poco de aire arriba y abajo para que la primera y la última línea también queden al centro
            ui.add_space(ui.clip_rect().height() * 0.3);
            for (i, linea) in self.p.karaoke.iter().enumerate() {
                // de oscura (la que viene) a blanca (la que se canta) y gris claro (ya cantada), con fundido
                let encendida = ctx.animate_bool_with_time(egui::Id::new(("karaoke_linea", i)), activa == Some(i), 0.18);
                let pasada = activa.is_some_and(|a| i < a);
                let fondo = if pasada { Color32::from_gray(128) } else { Color32::from_gray(70) };
                let color = fondo.lerp_to_gamma(Color32::WHITE, encendida);
                let texto = linea.iter().map(|p| p.t.as_str()).collect::<Vec<_>>().join(" ");
                // al llegar, cada línea sube un poco y aparece con un destello blanco que se apaga a su color
                let e = entradas[i];
                let color = color.lerp_to_gamma(Color32::WHITE, (1.0 - e) * 0.9).gamma_multiply(e);
                let (pos, galley, r) = egui::Label::new(RichText::new(texto).font(fuente.clone()).color(color)).wrap().sense(Sense::click()).layout_in_ui(ui);
                if ui.is_rect_visible(r.rect) {
                    ui.painter().galley(pos + Vec2::new(0.0, (1.0 - e) * 18.0), galley, color);
                }
                let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                if r.hovered() && activa != Some(i) {
                    ui.painter().rect_filled(r.rect.expand(3.0), CornerRadius::same(6), Color32::from_white_alpha(8));
                }
                if r.clicked() {
                    saltar = linea.first().map(|p| p.a);
                }
                // la línea que se canta queda al centro (solo se mueve si se fue del medio)
                if activa == Some(i) && seguir {
                    let clip = ui.clip_rect();
                    let medio = clip.center().y;
                    if cambio || (r.rect.center().y - medio).abs() > clip.height() * 0.15 {
                        r.scroll_to_me(Some(Align::Center));
                    }
                }
                ui.add_space(12.0);
            }
            ui.add_space(ui.clip_rect().height() * 0.4);
        });
        let movida = ui.input(|i| i.smooth_scroll_delta.y != 0.0 || i.pointer.is_decidedly_dragging());
        if movida && salida.inner_rect.contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or_default()) {
            ui.ctx().data_mut(|d| d.insert_temp(id_mano, ahora_ui));
        }
        if let Some(t) = saltar {
            // desde un poco antes, para entrar con la línea
            let paso = ((t - 0.4).max(0.0) as f64 / self.p.step_secs().max(1e-6)) as u32;
            self.song_mode = true;
            self.play_from = paso;
            self.play(paso);
            self.karaoke_ultima = None;
        }
        if ahora.is_some() {
            ui.ctx().request_repaint();
        }
    }
}

/// Pasa la letra corregida a mano al karaoke sin perder los tiempos: cada palabra nueva toma el tiempo
/// de la palabra que tenía en ese lugar (si cambió la cantidad de palabras, se reparte en proporción).
/// Los saltos de línea del texto son las líneas del karaoke.
fn reacomodar(viejo: &[Vec<Palabra>], texto: &str) -> Vec<Vec<Palabra>> {
    let tiempos: Vec<(f32, f32)> = viejo.iter().flatten().map(|p| (p.a, p.b)).collect();
    let lineas: Vec<Vec<&str>> = texto.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|l| !l.is_empty()).collect();
    let total: usize = lineas.iter().map(|l| l.len()).sum();
    if tiempos.is_empty() || total == 0 {
        return vec![];
    }
    let n = tiempos.len();
    // momento (en segundos) de la posición `x` (0..=n) de las palabras viejas
    let en = |x: f32| -> f32 {
        let i = (x.floor() as usize).min(n - 1);
        let f = (x - i as f32).clamp(0.0, 1.0);
        let (a, b) = tiempos[i];
        a + (b - a) * f
    };
    let mut k = 0usize;
    lineas
        .into_iter()
        .map(|l| {
            l.into_iter()
                .map(|t| {
                    let (a, b) = if total == n {
                        tiempos[k]
                    } else {
                        let x0 = k as f32 * n as f32 / total as f32;
                        let x1 = (k + 1) as f32 * n as f32 / total as f32;
                        (en(x0), en(x1 - 1e-3).max(en(x0) + 0.05))
                    };
                    k += 1;
                    Palabra { a, b, t: t.to_string() }
                })
                .collect()
        })
        .collect()
}

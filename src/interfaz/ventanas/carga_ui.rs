//! Animación de carga al exportar (canción, stems, una pista, el proyecto completo o MIDI), ahí mismo
//! en el botón Exportar: se llena con el avance, un anillito gira y dice el porcentaje; al terminar,
//! el anillo se cierra con un visto y «¡Listo!» (o una cruz si falló). No bloquea la app.
use super::*;

/// Lo que muestra la tarjeta.
pub(super) struct Carga {
    pub titulo: String,
    /// terminado: cuándo, si salió bien y el detalle (nombre del archivo o el error)
    pub fin: Option<(Instant, bool, String)>,
}

/// Cuánto se ve «¡Listo!» antes de irse, y cuánto tarda en irse.
const QUEDA: f32 = 2.6;
const SALE: f32 = 0.35;

impl StudioApp {
    /// Marca la exportación como terminada (la tarjeta muestra el visto o la cruz).
    pub(super) fn carga_terminada(&mut self, titulo: &str, ok: bool, detalle: String) {
        match &mut self.carga {
            Some(c) => c.fin = Some((Instant::now(), ok, detalle)),
            None => self.carga = Some(Carga { titulo: titulo.to_string(), fin: Some((Instant::now(), ok, detalle)) }),
        }
    }

    /// Avance (0..1), título y paso de lo que se está exportando ahora, si hay algo.
    fn carga_activa(&self) -> Option<(f32, String, String, bool)> {
        if let Some(j) = &self.job {
            let pr = j.progress.load(Ordering::Relaxed);
            let titulo = match j.fmt {
                Format::Mp3 => "Exportando la canción en MP3",
                Format::Wav => "Exportando en WAV",
                Format::Stems => "Descargando stems",
            };
            let paso = if j.fmt == Format::Stems {
                "Una pista a la vez…".to_string()
            } else if pr >= 1000 {
                if j.fmt == Format::Mp3 { "Convirtiendo a MP3…".into() } else { "Guardando el archivo…".into() }
            } else {
                "Transformando el audio…".into()
            };
            return Some(((pr as f32 / 1000.0).min(1.0), titulo.into(), paso, true));
        }
        if let Some((_, hechos, total)) = &self.compartiendo {
            let h = hechos.load(Ordering::Relaxed);
            let av = if *total == 0 { 0.5 } else { h as f32 / *total as f32 };
            return Some((av.min(1.0), "Exportando el proyecto completo".into(), format!("{h} de {total} audios"), false));
        }
        None
    }

    /// Lleva el estado de la carga (lo que se exporta ahora y el «¡Listo!» que queda un rato).
    pub(super) fn tarjeta_carga(&mut self, ctx: &egui::Context) {
        if let Some((_, titulo, _, _)) = self.carga_activa() {
            match &mut self.carga {
                Some(c) if c.fin.is_none() => c.titulo = titulo,
                _ => self.carga = Some(Carga { titulo, fin: None }),
            }
            ctx.request_repaint();
            return;
        }
        match &self.carga {
            Some(Carga { fin: Some((cuando, _, _)), .. }) if cuando.elapsed().as_secs_f32() <= QUEDA + SALE => ctx.request_repaint(),
            // terminó hace rato, o se cortó sin avisar (cancelada): se va
            Some(_) => self.carga = None,
            None => {}
        }
    }

    /// La animación va ahí mismo, en el botón Exportar: se llena con el avance, un anillito gira y
    /// dice el porcentaje; al terminar muestra el visto y «¡Listo!» un rato. Devuelve si lo dibujó
    /// (si no, va el botón normal).
    pub(super) fn boton_carga(&mut self, ui: &mut Ui, tam: Vec2) -> Option<Response> {
        let c = self.carga.as_ref()?;
        let activa = self.carga_activa();
        let fin = c.fin.clone();
        let titulo = c.titulo.clone();
        let t = ui.input(|i| i.time);
        let av = match (&activa, &fin) {
            (Some((a, ..)), _) => *a,
            _ => 1.0,
        };
        let mostrado = ui.ctx().animate_value_with_time(egui::Id::new("carga_avance"), av, 0.35);
        let (r, resp) = ui.allocate_exact_size(tam, Sense::click());
        let p = ui.painter();
        let radio = (r.height() / 2.0) as u8;
        let rojo = Color32::from_rgb(235, 90, 90);
        let falla = matches!(fin, Some((_, false, _)));
        p.rect_filled(r, radio, Color32::from_gray(26));
        // relleno con el avance (o entero al terminar)
        let lleno = if fin.is_some() { 1.0 } else { mostrado };
        if lleno > 0.0 {
            let col = if falla { rojo.gamma_multiply(0.35) } else { ACCENT.gamma_multiply(0.35) };
            let rr = Rect::from_min_size(r.min, Vec2::new(r.width() * lleno, r.height()));
            p.with_clip_rect(rr).rect_filled(r, radio, col);
        }
        p.rect_stroke(r, radio, Stroke::new(1.0, if falla { rojo } else { ACCENT }), StrokeKind::Inside);
        // anillito a la izquierda
        let ca = Pos2::new(r.left() + r.height() / 2.0 + 2.0, r.center().y);
        let rad = r.height() * 0.28;
        if falla {
            let s = rad * 0.7;
            p.line_segment([ca + Vec2::new(-s, -s), ca + Vec2::new(s, s)], Stroke::new(2.0, rojo));
            p.line_segment([ca + Vec2::new(s, -s), ca + Vec2::new(-s, s)], Stroke::new(2.0, rojo));
        } else {
            // al terminar, el visto entra con un pequeño rebote
            let rebote = fin.as_ref().map(|(c, _, _)| 1.0 + 0.25 * ((c.elapsed().as_secs_f32() / 0.35).clamp(0.0, 1.0) * std::f32::consts::PI).sin()).unwrap_or(1.0);
            actualizar_ui::anillo(p, ca, rad * rebote, mostrado, t, fin.is_some());
        }
        let txt = match &fin {
            Some((_, true, _)) => "¡Listo!".to_string(),
            Some((_, false, _)) => "No se pudo".to_string(),
            None => format!("{:.0} %", mostrado * 100.0),
        };
        let x = ca.x + rad + 6.0;
        p.text(Pos2::new((x + r.right() - 6.0) / 2.0, r.center().y), Align2::CENTER_CENTER, txt, FontId::proportional(14.0), Color32::WHITE);
        // al pasar el mouse: qué se está haciendo; clic: cancelar (mientras exporta)
        let ayuda = match (&activa, &fin) {
            (Some((_, _, paso, true)), _) => format!("{titulo} · {paso}
Clic para cancelar"),
            (Some((_, _, paso, false)), _) => format!("{titulo} · {paso}"),
            (_, Some((_, _, d))) => format!("{titulo}
{d}"),
            _ => titulo,
        };
        let resp = resp.on_hover_text(ayuda);
        if resp.clicked() {
            match (&activa, &self.job) {
                (Some((.., true)), Some(j)) => j.cancel.store(true, Ordering::Relaxed),
                _ if fin.is_some() => self.carga = None,
                _ => {}
            }
        }
        Some(resp)
    }
}

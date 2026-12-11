//! Animaciones compartidas: curva de salida, rectángulo que viaja suave, escala de una capa
//! (ventanas y tarjetas que «aparecen») y caída con gravedad que rebota contra el tope.
use super::*;
use egui::emath::TSTransform;

/// Curva que arranca rápido y frena al llegar.
pub(super) fn salida(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

/// Escala lo ya dibujado en una capa alrededor de `centro` (solo el dibujo: los clics no cambian).
pub(super) fn escalar_capa(ctx: &egui::Context, capa: egui::LayerId, centro: Pos2, s: f32) {
    if (s - 1.0).abs() < 0.0005 {
        return;
    }
    let c = centro.to_vec2();
    let tr = TSTransform::from_translation(c) * TSTransform::from_scaling(s) * TSTransform::from_translation(-c);
    ctx.transform_layer_shapes(capa, tr);
}

/// Posición y velocidad de los 4 bordes de un rectángulo que viaja con resorte.
#[derive(Clone, Copy)]
struct Viaje {
    x: [f32; 4],
    v: [f32; 4],
}

/// Rectángulo que viaja con un resorte amortiguado hacia `objetivo` (`tiempo` ≈ cuánto tarda en
/// llegar casi entero; más alto = más perezoso). Conserva la velocidad: si el destino cambia a mitad
/// de camino (o se mueve un poco cada cuadro) sigue fluido, sin frenar en seco ni dar saltos.
/// La primera vez (o con `saltar`) aparece directo en su lugar.
pub(super) fn rect_suave(ctx: &egui::Context, id: egui::Id, objetivo: Rect, tiempo: f32, saltar: bool) -> Rect {
    let meta = [objetivo.min.x, objetivo.min.y, objetivo.max.x, objetivo.max.y];
    let mut s: Viaje = match ctx.data(|d| d.get_temp::<Viaje>(id)) {
        Some(s) if !saltar => s,
        _ => Viaje { x: meta, v: [0.0; 4] },
    };
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    // «smooth damp» (resorte críticamente amortiguado): arranca suave y llega frenando, sin rebotar
    let omega = 2.0 / (tiempo * 0.35).max(0.01);
    let xo = omega * dt;
    let e = 1.0 / (1.0 + xo + 0.48 * xo * xo + 0.235 * xo * xo * xo);
    let mut quieto = true;
    for k in 0..4 {
        let cambio = s.x[k] - meta[k];
        let tmp = (s.v[k] + omega * cambio) * dt;
        s.v[k] = (s.v[k] - omega * tmp) * e;
        s.x[k] = meta[k] + (cambio + tmp) * e;
        if (s.x[k] - meta[k]).abs() < 0.2 && s.v[k].abs() < 2.0 {
            s.x[k] = meta[k];
            s.v[k] = 0.0;
        } else {
            quieto = false;
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, s));
    if !quieto {
        ctx.request_repaint();
    }
    Rect::from_min_max(Pos2::new(s.x[0], s.x[1]), Pos2::new(s.x[2], s.x[3]))
}

/// Curva que arranca y llega despacio (para fundidos tranquilos).
pub(super) fn suave(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Estado de una caída con gravedad: un valor que «cae» hacia su objetivo acelerando,
/// golpea, rebota un poco hacia atrás y vuelve a asentarse.
#[derive(Clone, Copy)]
struct Caida {
    x: f32,
    v: f32,
    hacia: f32,
}

/// Aceleración (px/s²): 224 px se recorren en ~0,22 s.
const GRAVEDAD: f32 = 9300.0;
/// Cuánto de la velocidad se conserva al golpear (0 = se queda pegado, 1 = rebota igual).
const REBOTE: f32 = 0.3;
/// Por debajo de esta velocidad al golpear ya no rebota: se asienta.
const V_MIN: f32 = 160.0;

/// Avanza la caída de `id` hacia `objetivo` y da la posición de este cuadro.
pub(super) fn caer(ctx: &egui::Context, id: egui::Id, objetivo: f32) -> f32 {
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let mut c: Caida = ctx.data(|d| d.get_temp(id)).unwrap_or(Caida { x: objetivo, v: 0.0, hacia: objetivo });
    if c.hacia != objetivo {
        c.hacia = objetivo;
    }
    let quieto = (c.x - c.hacia).abs() < 0.01 && c.v.abs() < 0.01;
    if !quieto {
        // la gravedad empuja siempre hacia el objetivo, como una pelota hacia el suelo
        let dir = (c.hacia - c.x).signum();
        let antes = c.x - c.hacia;
        c.v += dir * GRAVEDAD * dt;
        c.x += c.v * dt;
        let despues = c.x - c.hacia;
        if antes != 0.0 && antes.signum() != despues.signum() || despues == 0.0 {
            // golpeó el tope: queda en el borde y sale rebotado (más débil cada vez)
            c.x = c.hacia;
            let golpe = c.v.abs();
            if golpe * REBOTE < V_MIN {
                c.v = 0.0;
            } else {
                c.v = -c.v * REBOTE;
                // un empujón mínimo para que no se quede pegado al borde en el cuadro siguiente
                c.x += c.v * dt * 0.5;
            }
        }
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, c));
    c.x
}

impl StudioApp {
    /// Prueba de las animaciones (solo con la variable NN_PRUEBA_ANIM): cada 1,2 s abre/pliega el
    /// panel del Piano Roll (`panel`), pliega/despliega el primer grupo (`grupo`), avanza un paso
    /// del tutorial (`tutorial`), cumple el paso (`hecho`) muestra y cierra el aviso de exportado
    /// (`exportado`) o abre y cierra «Acerca de» (`ventana`). Sirve para sacar capturas a mitad de camino.
    pub(super) fn prueba_animaciones(&mut self, ctx: &egui::Context) {
        static MODO: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        let Some(modo) = MODO.get_or_init(|| std::env::var("NN_PRUEBA_ANIM").ok()).as_deref() else { return };
        let ahora = ctx.input(|i| i.time);
        let id = egui::Id::new("prueba_anim_t");
        let t0: f64 = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || ahora));
        ctx.request_repaint();
        if ahora - t0 < 1.2 {
            return;
        }
        ctx.data_mut(|d| d.insert_temp(id, ahora));
        match modo {
            "panel" => self.roll_lateral = !self.roll_lateral,
            "grupo" => {
                if let Some(g) = self.p.grupos.first().map(|g| g.id) {
                    self.plegar_grupo(g);
                }
            }
            "tutorial" => {
                let i = self.tut.unwrap_or(0);
                self.tut_mostrar(if i >= 11 { 0 } else { i + 1 });
            }
            "hecho" => {
                // cumple el paso actual (destello) y deja que el tutorial pase solo al siguiente
                if self.tut.unwrap_or(0) == 0 {
                    self.tut_mostrar(1);
                } else if !self.tut_ok {
                    self.tut_ok = true;
                    ctx.data_mut(|d| d.insert_temp(egui::Id::new("tut_ok_t"), ahora));
                }
            }
            "ventana" => {
                if self.wins.contains(&Win::AcercaDe) {
                    self.wins.retain(|w| *w != Win::AcercaDe);
                } else {
                    self.wins.push(Win::AcercaDe);
                }
            }
            "exportado" => {
                // alterna: entra → sale
                if self.exportado.is_some() && self.exportado_cierre.is_none() {
                    self.exportado_cierre = Some(Instant::now());
                } else {
                    self.exportado = Some((PathBuf::from("Mi canción.mp3"), Instant::now()));
                    self.exportado_cierre = None;
                }
            }
            _ => {}
        }
    }
}

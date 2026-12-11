//! Cómo se ve MixEngine. Arriba una barra fina (marca, reloj, grabar, AutoMix, master); debajo las
//! ondas de los dos platos, una sobre otra; en el medio plato A · mezclador · plato B, cada plato con
//! los grupos de pads en el borde de afuera, a su lado el bucle, los efectos, los interruptores y los
//! pads, y hacia el mezclador el giradiscos grande con CUE / PLAY / SYNC debajo y la velocidad; abajo,
//! ocupando casi la mitad, el navegador: carpetas a la izquierda, canciones en columnas (se arrastran
//! a un plato para cargarlas) y la cola de AutoMix a la derecha.
//! Grises de NoName Studio; el plato A va en rojo eléctrico y el B en cian eléctrico.
use super::*;

pub(super) const ROJO: Color32 = Color32::from_rgb(0xFF, 0x00, 0x3C);
pub(super) const CIAN: Color32 = Color32::from_rgb(0x00, 0xE5, 0xFF);

/// Color de cada plato.
pub(super) fn color_plato(p: usize) -> Color32 {
    if p == 0 { ROJO } else { CIAN }
}

/// Letra que se lee encima de un color (oscura sobre el cian, blanca sobre el rojo).
fn letra_sobre(c: Color32) -> Color32 {
    let luz = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if luz > 150.0 { Color32::from_gray(12) } else { Color32::WHITE }
}

const FONDO: Color32 = Color32::from_gray(11);
const CAJA: Color32 = Color32::from_gray(17);
const BORDE: Color32 = Color32::from_gray(33);

pub(super) fn mmss(s: f64) -> String {
    let s = s.max(0.0);
    format!("{}:{:02}.{}", s as u32 / 60, s as u32 % 60, (s.fract() * 10.0) as u32)
}

/// Botón plano: gris oscuro; encendido = del color dado (o pastilla blanca si no hay color).
pub(super) fn boton_c(ui: &mut Ui, texto: &str, on: bool, tam: Vec2, color: Option<Color32>) -> Response {
    let (r, resp) = ui.allocate_exact_size(tam, Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, 0.12);
    let p = ui.painter();
    let base = if resp.hovered() { Color32::from_gray(40) } else { Color32::from_gray(27) };
    let lleno = color.unwrap_or(Color32::from_gray(236));
    p.rect_filled(r, 5, lerp_col(base, lleno, t));
    if resp.is_pointer_button_down_on() {
        p.rect_filled(r, 5, Color32::from_black_alpha(60));
    }
    let tl = if tam.y < 24.0 { 10.5 } else { 12.0 };
    p.text(r.center(), Align2::CENTER_CENTER, texto, FontId::proportional(tl), lerp_col(Color32::from_gray(200), letra_sobre(lleno), t));
    resp
}

pub(super) fn boton(ui: &mut Ui, texto: &str, on: bool, tam: Vec2) -> Response {
    boton_c(ui, texto, on, tam, None)
}

/// Al poner la mano en un control de la mezcla el cursor es la mano (no la cruz de mover).
fn mano(ui: &Ui, resp: &Response) {
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// Deslizador vertical (volumen y velocidad).
fn fader_v(ui: &mut Ui, v: &mut f32, min: f32, max: f32, def: f32, tam: Vec2, invertido: bool, color: Color32) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(tam, Sense::click_and_drag());
    mano(ui, &resp);
    let rango = max - min;
    let y_de = |v: f32| -> f32 {
        let f = ((v - min) / rango).clamp(0.0, 1.0);
        let f = if invertido { f } else { 1.0 - f };
        r.top() + 9.0 + f * (r.height() - 18.0)
    };
    if resp.dragged() {
        let d = resp.drag_delta().y;
        let fino = if ui.input(|i| i.modifiers.shift) { 0.15 } else { 1.0 };
        let dv = d / (r.height() - 18.0) * rango * fino * if invertido { 1.0 } else { -1.0 };
        let nv = (*v + dv).clamp(min, max);
        if nv != *v {
            *v = nv;
            resp.mark_changed();
        }
    }
    if resp.double_clicked() {
        *v = def;
        resp.mark_changed();
    }
    let p = ui.painter();
    let x = r.center().x;
    let riel = Rect::from_center_size(Pos2::new(x, r.center().y), Vec2::new(4.0, r.height() - 14.0));
    p.rect_filled(riel, 2, Color32::from_gray(8));
    // tramo encendido: del centro (velocidad) o de abajo (volumen) hasta la tapa
    let y = y_de(*v);
    let y0 = if invertido { y_de(def) } else { r.bottom() - 9.0 };
    let (a, b) = if y < y0 { (y, y0) } else { (y0, y) };
    p.rect_filled(Rect::from_x_y_ranges(riel.x_range(), a..=b), 2, color.gamma_multiply(0.85));
    for i in 0..=10 {
        let yy = r.top() + 9.0 + i as f32 / 10.0 * (r.height() - 18.0);
        let w = if i % 5 == 0 { 7.0 } else { 4.0 };
        p.line_segment([Pos2::new(r.left(), yy), Pos2::new(r.left() + w, yy)], Stroke::new(1.0, Color32::from_gray(50)));
    }
    let tapa = Rect::from_center_size(Pos2::new(x, y), Vec2::new(tam.x.min(30.0), 14.0));
    p.rect_filled(tapa, 3, Color32::from_gray(if resp.dragged() || resp.hovered() { 235 } else { 190 }));
    p.line_segment([Pos2::new(tapa.left() + 3.0, y), Pos2::new(tapa.right() - 3.0, y)], Stroke::new(1.5, Color32::from_gray(25)));
    resp
}

/// Perilla compacta con el aro del color del plato. Clic derecho = `alterno` (corte del ecualizador).
fn perilla(ui: &mut Ui, val: &mut f32, min: f32, max: f32, def: f32, color: Color32, apagada: bool, fmt: impl Fn(f32) -> String) -> Response {
    perilla_t(ui, 42.0, None, val, min, max, def, color, apagada, fmt)
}

/// Perilla de `tam` de lado; con `nombre`, abajo dice el nombre y el valor solo al tocarla.
fn perilla_t(ui: &mut Ui, tam: f32, nombre: Option<&str>, val: &mut f32, min: f32, max: f32, def: f32, color: Color32, apagada: bool, fmt: impl Fn(f32) -> String) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::splat(tam), Sense::click_and_drag());
    mano(ui, &resp);
    if resp.dragged() {
        let d = resp.drag_delta();
        let fino = if ui.input(|i| i.modifiers.shift) { 0.2 } else { 1.0 };
        let nv = (*val + (d.x - d.y) * (max - min) / 140.0 * fino).clamp(min, max);
        if nv != *val {
            *val = nv;
            resp.mark_changed();
        }
    }
    if resp.double_clicked() {
        *val = def;
        resp.mark_changed();
    }
    let p = ui.painter();
    let c = rect.center() - Vec2::new(0.0, tam * 0.12);
    let r = tam * 0.31;
    p.circle_filled(c, r, Color32::from_gray(if resp.hovered() { 30 } else { 22 }));
    let a0 = std::f32::consts::PI * 0.75;
    let span = std::f32::consts::PI * 1.5;
    let frac = ((*val - min) / (max - min)).clamp(0.0, 1.0);
    let arco = |from: f32, to: f32, col: Color32| {
        let pts: Vec<Pos2> = (0..=20).map(|i| c + Vec2::angled(from + (to - from) * i as f32 / 20.0) * (r - 1.5)).collect();
        p.add(egui::Shape::line(pts, Stroke::new(2.5, col)));
    };
    arco(a0, a0 + span, Color32::from_gray(42));
    let cero = if min < 0.0 && max > 0.0 { -min / (max - min) } else { (def - min) / (max - min) };
    let (fa, fb) = if frac >= cero { (cero, frac) } else { (frac, cero) };
    if fb - fa > 0.002 && !apagada {
        arco(a0 + span * fa, a0 + span * fb, color);
    }
    let a = a0 + span * frac;
    p.line_segment([c, c + Vec2::angled(a) * (r - 3.5)], Stroke::new(2.0, if apagada { Color32::from_gray(90) } else { Color32::WHITE }));
    let txt = match nombre {
        _ if apagada => "CORTE".to_string(),
        Some(n) if !resp.hovered() && !resp.dragged() => n.to_string(),
        _ => fmt(*val),
    };
    p.text(Pos2::new(rect.center().x, rect.bottom()), Align2::CENTER_BOTTOM, txt, FontId::proportional(9.0), if apagada { color } else { Color32::from_gray(150) });
    resp
}

/// Caja con título chico (las secciones del plato: BUCLE, EFECTOS…).
fn seccion<R>(ui: &mut Ui, titulo: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().fill(CAJA).stroke(Stroke::new(1.0, BORDE)).corner_radius(6).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add_sized(Vec2::new(52.0, 20.0), egui::Label::new(RichText::new(titulo).size(9.5).color(Color32::from_gray(120))));
            add(ui)
        })
        .inner
    })
    .inner
}

/// Grupos de pads: (modo, nombre, ayuda). El orden es el de la columna. Sin colores propios:
/// grises de NoName Studio y el color del plato en lo que está encendido.
const GRUPOS: [(u8, &str, &str); 8] = [
    (0, "CUES", "8 puntos de la canción para saltar a ellos (también con las teclas 1 a 8) · clic derecho: borrar"),
    (1, "BUCLES", "Bucles de 1/8 a 16 tiempos"),
    (4, "ROLLS", "Tartamudeo: mientras mantienes el pad repite un trozo cortito (1/32 a 4 tiempos); al soltar la canción sigue como si nada"),
    (10, "SLICER", "Los 8 tiempos donde va la canción: mantén uno para repetirlo; al soltar sigue donde habría ido"),
    (5, "CUADRÍCULA", "4 pautas que reordenan los trozos de cada compás al ritmo de la canción"),
    (6, "SCRATCH", "16 scratches automáticos al ritmo de la canción; después sigue donde habría ido"),
    (7, "SAMPLER", "8 sonidos para tirar encima de la mezcla; arrastra una canción a un pad para cambiarlo"),
    (3, "PARTES", "Voz, batería, bajo y lo demás por separado"),
];
const BEATS_BUCLE: [f32; 8] = [0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];
const BEATS_REPETIR: [f32; 8] = [0.03125, 0.0625, 0.125, 0.25, 0.5, 1.0, 2.0, 4.0];
/// largos del salto de la fila del bucle
const SALTOS: [f64; 6] = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

fn txt_beats(b: f32) -> String {
    if b < 1.0 { format!("1/{}", (1.0 / b).round() as u32) } else { format!("{b}") }
}

/// Un pad de goma: un pozo oscuro con la cara del pad adentro. Apagado es gris (con una línea
/// tenue del color del plato abajo, como la luz de fondo de un controlador); encendido se llena del
/// color del plato y brilla alrededor; al apretarlo se hunde un poco y se aclara.
fn pad(ui: &mut Ui, tam: Vec2, indice: usize, txt: &str, sub: &str, color: Color32, on: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(tam, Sense::click());
    mano(ui, &resp);
    let apretado = resp.is_pointer_button_down_on();
    let t = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, 0.10);
    let pa = ui.painter();
    // brillo de afuera cuando está encendido
    if t > 0.01 {
        for (e, a) in [(5.0, 0.07), (3.0, 0.12), (1.5, 0.22)] {
            pa.rect_filled(r.expand(e), 9, color.gamma_multiply(a * t));
        }
    }
    // pozo y cara
    pa.rect_filled(r, 8, Color32::from_gray(9));
    let cara = r.shrink(if apretado { 3.0 } else { 2.0 });
    let gris = Color32::from_gray(if resp.hovered() { 34 } else { 27 });
    let lleno = if apretado { lerp_col(color, Color32::WHITE, 0.3) } else { color };
    let f = lerp_col(gris, lleno, t);
    pa.rect_filled(cara, 6, f);
    // luz de arriba y sombra de abajo: la cara se ve de goma, no plana
    pa.rect_filled(Rect::from_min_size(cara.min, Vec2::new(cara.width(), cara.height() * 0.5)), egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, Color32::from_white_alpha((10.0 + 18.0 * t) as u8));
    pa.hline(cara.x_range().shrink(6.0), cara.top() + 1.0, Stroke::new(1.0, Color32::from_white_alpha((22.0 + 40.0 * t) as u8)));
    // línea de luz de abajo, del color del plato
    let led = Rect::from_center_size(Pos2::new(cara.center().x, cara.bottom() - 4.0), Vec2::new(cara.width() * 0.42, 2.0));
    pa.rect_filled(led, 1, if t > 0.5 { Color32::from_white_alpha(150) } else { color.gamma_multiply(0.35 + 0.3 * resp.hovered() as u8 as f32) });
    if apretado && t < 0.5 {
        pa.rect_filled(cara, 6, color.gamma_multiply(0.35));
    }
    let c_txt = if t > 0.5 { letra_sobre(f) } else { Color32::from_gray(if resp.hovered() { 225 } else { 190 }) };
    // número del pad en la esquina cuando el nombre no es el número
    let num = format!("{}", indice + 1);
    if txt != num && tam.y >= 30.0 && tam.x >= 50.0 {
        pa.text(cara.left_top() + Vec2::new(6.0, 4.0), Align2::LEFT_TOP, &num, FontId::monospace(8.5), c_txt.gamma_multiply(0.55));
    }
    let grande = (tam.y * 0.28).clamp(10.5, 16.0);
    // los nombres largos se achican para entrar en el pad
    let mut tl = grande;
    while tl > 8.5 && pa.layout_no_wrap(txt.to_string(), FontId::proportional(tl), c_txt).size().x > cara.width() - 8.0 {
        tl -= 0.5;
    }
    let centro = cara.center() - Vec2::new(0.0, 1.5);
    if sub.is_empty() || tam.y < 34.0 {
        pa.text(centro, Align2::CENTER_CENTER, txt, FontId::proportional(tl), c_txt);
    } else {
        pa.text(centro - Vec2::new(0.0, tl * 0.4), Align2::CENTER_CENTER, txt, FontId::proportional(tl), c_txt);
        pa.text(centro + Vec2::new(0.0, tl * 0.62), Align2::CENTER_CENTER, sub, FontId::proportional(9.0), c_txt.gamma_multiply(0.7));
    }
    resp
}

/// Botón que va pegado a otros en un mismo grupo (como un control segmentado). `lado`: 0 = el de
/// la izquierda, 1 = uno del medio, 2 = el de la derecha, 3 = solo.
fn segmento(ui: &mut Ui, tam: Vec2, texto: &str, on: bool, color: Color32, lado: u8) -> Response {
    let (r, resp) = ui.allocate_exact_size(tam, Sense::click());
    mano(ui, &resp);
    let t = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, 0.12);
    let k = 6u8;
    let cr = match lado {
        0 => egui::CornerRadius { nw: k, sw: k, ne: 0, se: 0 },
        1 => egui::CornerRadius::ZERO,
        2 => egui::CornerRadius { nw: 0, sw: 0, ne: k, se: k },
        _ => egui::CornerRadius::same(k),
    };
    let pa = ui.painter();
    let base = Color32::from_gray(if resp.hovered() { 40 } else { 29 });
    let f = lerp_col(base, color, t);
    pa.rect_filled(r, cr, f);
    pa.hline(r.x_range().shrink(if lado == 1 { 0.0 } else { 4.0 }), r.top() + 0.5, Stroke::new(1.0, Color32::from_white_alpha((14.0 + 30.0 * t) as u8)));
    if resp.is_pointer_button_down_on() {
        pa.rect_filled(r, cr, Color32::from_black_alpha(70));
    }
    let tl = if tam.y < 22.0 { 10.5 } else { 11.5 };
    pa.text(r.center(), Align2::CENTER_CENTER, texto, FontId::proportional(tl), lerp_col(Color32::from_gray(205), letra_sobre(color), t));
    resp
}

/// Ícono chico dibujado: 0 = bucle (flecha en círculo), 1 = salto (flecha hasta una raya).
fn icono_fila(ui: &mut Ui, tam: Vec2, cual: u8, color: Color32) {
    let (r, _) = ui.allocate_exact_size(tam, Sense::hover());
    let pa = ui.painter();
    let c = r.center();
    let s = Stroke::new(1.6, color);
    if cual == 0 {
        let pts: Vec<Pos2> = (0..=24).map(|i| c + Vec2::angled(-1.2 + 5.0 * i as f32 / 24.0) * 5.5).collect();
        let fin = *pts.last().unwrap();
        pa.add(egui::Shape::line(pts, s));
        pa.add(egui::Shape::convex_polygon(vec![fin + Vec2::new(-3.5, -1.5), fin + Vec2::new(2.5, -2.5), fin + Vec2::new(0.5, 3.0)], color, Stroke::NONE));
    } else {
        pa.line_segment([c - Vec2::new(6.0, 0.0), c + Vec2::new(3.0, 0.0)], s);
        pa.line_segment([c + Vec2::new(3.5, 0.0), c + Vec2::new(0.0, -3.0)], s);
        pa.line_segment([c + Vec2::new(3.5, 0.0), c + Vec2::new(0.0, 3.0)], s);
        pa.line_segment([c + Vec2::new(6.0, -4.5), c + Vec2::new(6.0, 4.5)], s);
    }
}

/// Ícono de carpeta: pestaña y cuerpo en los grises de NoName Studio.
fn icono_carpeta(pa: &egui::Painter, c: Pos2) {
    let col = Color32::from_gray(165);
    let cuerpo = Rect::from_center_size(c + Vec2::new(0.0, 1.5), Vec2::new(15.0, 10.0));
    let pestana = Rect::from_min_size(cuerpo.left_top() + Vec2::new(0.0, -3.0), Vec2::new(7.0, 4.0));
    pa.rect_filled(pestana, 1, col.gamma_multiply(0.75));
    pa.rect_filled(cuerpo, 2, col);
    pa.hline(cuerpo.x_range().shrink(2.0), cuerpo.top() + 2.5, Stroke::new(1.0, Color32::from_gray(95)));
}

/// Ícono de canción: un disquito con la etiqueta del color de su formato (mp3 ámbar, wav verde,
/// flac violeta, m4a azul, ogg rosa). Si está en un plato, el aro toma el color del plato y, si
/// suena, la marca gira.
fn icono_disco(pa: &egui::Painter, c: Pos2, ruta: &std::path::Path, plato: Option<Color32>, giro: Option<f32>) {
    let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let etiqueta = match ext.as_str() {
        "mp3" => Color32::from_rgb(255, 184, 0),
        "wav" | "aif" | "aiff" => Color32::from_rgb(60, 210, 120),
        "flac" => Color32::from_rgb(170, 110, 255),
        "m4a" | "aac" | "mp4" => Color32::from_rgb(70, 150, 255),
        "ogg" | "opus" => Color32::from_rgb(255, 90, 170),
        _ => Color32::from_gray(170),
    };
    pa.circle_filled(c, 7.5, Color32::from_gray(14));
    pa.circle_stroke(c, 7.0, Stroke::new(1.5, plato.unwrap_or(Color32::from_gray(80))));
    pa.circle_stroke(c, 5.0, Stroke::new(0.8, Color32::from_gray(42)));
    pa.circle_filled(c, 3.0, etiqueta);
    pa.circle_filled(c, 0.9, Color32::from_gray(14));
    if let Some(a) = giro {
        pa.line_segment([c + Vec2::angled(a) * 3.6, c + Vec2::angled(a) * 6.6], Stroke::new(1.6, plato.unwrap_or(Color32::WHITE)));
    }
}

/// Arco de circunferencia (ángulos en radianes, 0 = a la derecha, sentido horario en pantalla).
fn arco(pa: &egui::Painter, c: Pos2, radio: f32, desde: f32, hasta: f32, trazo: Stroke) {
    let n = (((hasta - desde).abs() / 0.15).ceil() as usize).max(2);
    let pts: Vec<Pos2> = (0..=n).map(|i| c + Vec2::angled(desde + (hasta - desde) * i as f32 / n as f32) * radio).collect();
    pa.add(egui::Shape::line(pts, trazo));
}

/// Minúsculas y sin tildes, para buscar («canción» = «cancion»).
fn sin_tildes(t: &str) -> String {
    t.to_lowercase().chars().map(|c| match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        c => c,
    }).collect()
}

/// Todas las canciones de una carpeta y sus subcarpetas (hasta 4 niveles y 5000 canciones),
/// ordenadas por nombre.
fn canciones_dentro(d: &std::path::Path) -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    let mut pend = vec![(d.to_path_buf(), 0u8)];
    while let Some((dir, nivel)) = pend.pop() {
        let Ok(it) = std::fs::read_dir(&dir) else { continue };
        for e in it.flatten() {
            let p = e.path();
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                if nivel < 4 {
                    pend.push((p, nivel + 1));
                }
            } else if media::is_audio(&p) {
                v.push((n, p));
                if v.len() >= 5000 {
                    pend.clear();
                    break;
                }
            }
        }
    }
    v.sort_by_key(|x| x.0.to_lowercase());
    v
}

/// Audífonos: la vincha y las dos almohadillas.
fn icono_audifonos(pa: &egui::Painter, c: Pos2, r: f32, col: Color32) {
    arco(pa, c + Vec2::new(0.0, r * 0.15), r, std::f32::consts::PI, std::f32::consts::TAU, Stroke::new(1.5, col));
    for lado in [-1.0, 1.0] {
        let m = Rect::from_center_size(c + Vec2::new(lado * (r - 0.6), r * 0.55), Vec2::new(r * 0.55, r * 0.95));
        pa.rect_filled(m, 1.5, col);
    }
}

/// Separa «Artista - Título» del nombre del archivo.
fn artista_titulo(n: &str) -> (String, String) {
    let n = nombre_limpio(n);
    match n.split_once(" - ") {
        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
        None => (String::new(), n),
    }
}

impl StudioApp {
    pub(crate) fn mixengine(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.mix.sobre_sample = None;
        self.mix_paso(&ctx);
        let movil = self.plat.mobile || ui.available_width() < 900.0;
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
        self.mix_barra(ui, movil);
        let alto_onda = if movil { 40.0 } else { 58.0 };
        Frame::new().fill(Color32::from_gray(7)).corner_radius(6).inner_margin(Margin::same(2)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for p in 0..2 {
                self.mix_onda(ui, p, alto_onda);
            }
        });
        if movil {
            egui::ScrollArea::vertical().id_salt("mix_movil").auto_shrink([false, false]).show(ui, |ui| {
                ui.columns(2, |c| {
                    self.mix_plato(&mut c[0], 0, 330.0, true);
                    self.mix_plato(&mut c[1], 1, 330.0, true);
                });
                self.mix_mezclador(ui, true, 0.0);
                if boton(ui, if self.mix.ver_lista { "Ocultar canciones" } else { "Canciones y cola de AutoMix" }, self.mix.ver_lista, Vec2::new(ui.available_width(), 32.0)).clicked() {
                    self.mix.ver_lista = !self.mix.ver_lista;
                }
                if self.mix.ver_lista {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 340.0), Sense::hover());
                    self.mix_navegador(ui, r, true);
                }
            });
            return;
        }
        // PC: plato A · mezclador · plato B y abajo el navegador, que ocupa casi la mitad
        // sin barras de desplazamiento: los platos y el mezclador se acomodan al alto que tienen;
        // si la ventana es muy baja, el navegador cede lo que falte
        let alto_nav = (ui.available_height() * 0.47).clamp(170.0, 620.0);
        let minimo = 330.0;
        let alto_zona = (ui.available_height() - alto_nav - 5.0).max(minimo).min(ui.available_height() - 120.0);
        let (zona, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), alto_zona), Sense::hover());
        let w_mez = 236.0f32.min(zona.width() * 0.2);
        let w_plato = (zona.width() - w_mez - 10.0) / 2.0;
        let rects = [
            Rect::from_min_size(zona.min, Vec2::new(w_plato, zona.height())),
            Rect::from_min_size(zona.min + Vec2::new(w_plato + 5.0, 0.0), Vec2::new(w_mez, zona.height())),
            Rect::from_min_size(zona.min + Vec2::new(w_plato + w_mez + 10.0, 0.0), Vec2::new(w_plato, zona.height())),
        ];
        for (i, r) in rects.into_iter().enumerate() {
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                ui.set_clip_rect(r.intersect(ui.clip_rect()));
                match i {
                    0 => self.mix_plato(ui, 0, r.height(), false),
                    1 => self.mix_mezclador(ui, false, r.height()),
                    _ => self.mix_plato(ui, 1, r.height(), false),
                }
            });
        }
        let (nav, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ui.available_height()), Sense::hover());
        self.mix_navegador(ui, nav, false);
        self.mix_soltar(&ctx);
        self.mix_aviso_sustituir(&ctx);
    }

    /// Aviso al cargar en un plato que suena: «¿Sustituir?» Sí / No. El plato sigue sonando hasta
    /// que elijas (Enter = sí, Esc = no).
    fn mix_aviso_sustituir(&mut self, ctx: &egui::Context) {
        let Some((p, ruta)) = self.mix.confirmar.clone() else { return };
        let nueva = if ruta == std::path::Path::new(RUTA_MI_CANCION) {
            "tu canción del estudio".to_string()
        } else {
            format!("«{}»", nombre_limpio(&ruta.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
        };
        let actual = self.mix.platos[p].pista.as_ref().map(|t| nombre_limpio(&t.nombre)).unwrap_or_default();
        let col = color_plato(p);
        let mut resp = None;
        egui::Modal::new(egui::Id::new("mix_sustituir")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(format!("El plato {} está sonando", if p == 0 { "A" } else { "B" })).size(16.0).strong().color(col));
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Ahora suena «{actual}».")).size(12.5).color(Color32::from_gray(200)));
            ui.label(RichText::new(format!("¿Sustituirla por {nueva}?")).size(12.5).color(Color32::from_gray(200)));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 8.0) / 2.0;
                if boton_c(ui, "Sí, sustituir", true, Vec2::new(w, 30.0), Some(col)).clicked() {
                    resp = Some(true);
                }
                if boton(ui, "No", false, Vec2::new(w, 30.0)).clicked() {
                    resp = Some(false);
                }
            });
        });
        if resp.is_none() {
            ctx.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, Key::Enter) {
                    resp = Some(true);
                } else if i.consume_key(egui::Modifiers::NONE, Key::Escape) {
                    resp = Some(false);
                }
            });
        }
        if let Some(si) = resp {
            self.mix_responder_sustituir(si);
        }
    }

    /// Canción arrastrada desde la lista: la etiqueta sigue al ratón, el plato de abajo se ilumina
    /// y al soltarla ahí se carga.
    fn mix_soltar(&mut self, ctx: &egui::Context) {
        let Some(c) = egui::DragAndDrop::payload::<CancionArrastrada>(ctx) else { return };
        let Some(m) = ctx.input(|i| i.pointer.latest_pos()) else { return };
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        let capa = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("mix_soltar")));
        let sobre_sample = self.mix.sobre_sample;
        let destino = if sobre_sample.is_some() { None } else { (0..2).find(|&p| self.mix.zonas[p].iter().flatten().any(|r| r.contains(m))) };
        let a_cola = self.mix.zona_cola.filter(|r| r.contains(m));
        if let Some(r) = a_cola {
            let col = Color32::from_gray(225);
            capa.rect_filled(r, 8, col.gamma_multiply(0.06));
            capa.rect_stroke(r, 8, Stroke::new(2.0, col), StrokeKind::Inside);
        }
        if let Some(p) = destino {
            let col = color_plato(p);
            for r in self.mix.zonas[p].iter().flatten() {
                capa.rect_filled(*r, 8, col.gamma_multiply(0.08));
                capa.rect_stroke(*r, 8, Stroke::new(2.0, col), StrokeKind::Inside);
            }
        }
        let txt = match (destino, a_cola) {
            (Some(p), _) => format!("Soltar en el plato {} · {}", if p == 0 { "A" } else { "B" }, c.nombre),
            (None, Some(_)) => format!("Agregar a la cola de AutoMix · {}", c.nombre),
            _ if sobre_sample.is_some() => format!("Poner en el pad {} del sampler · {}", sobre_sample.unwrap_or(0) + 1, c.nombre),
            _ => c.nombre.clone(),
        };
        let gal = capa.layout_no_wrap(txt, FontId::proportional(12.0), Color32::WHITE);
        let caja = Rect::from_min_size(m + Vec2::new(18.0, 12.0), gal.size() + Vec2::new(36.0, 12.0));
        capa.rect_filled(caja, 5, Color32::from_gray(28));
        capa.rect_stroke(caja, 5, Stroke::new(1.0, destino.map(color_plato).unwrap_or(Color32::from_gray(70))), StrokeKind::Inside);
        icono_disco(&capa, caja.left_center() + Vec2::new(14.0, 0.0), &c.ruta, destino.map(color_plato), None);
        capa.galley(caja.min + Vec2::new(28.0, 6.0), gal, Color32::WHITE);
        if ctx.input(|i| i.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(ctx);
            if a_cola.is_some() {
                if self.mix.cola.contains(&c.ruta) {
                    self.msg = "Esa canción ya está en la cola de AutoMix.".into();
                } else {
                    self.mix.cola.push(c.ruta.clone());
                    self.msg = format!("«{}» en la cola de AutoMix ({}).", c.nombre, self.mix.cola.len());
                }
            }
            if let Some(p) = destino {
                self.mix_pedir_cargar(p, c.ruta.clone());
            }
        }
        ctx.request_repaint();
    }

    /// Barra fina de arriba: marca a la izquierda, reloj y vúmetro del master al centro, botones a la derecha.
    fn mix_barra(&mut self, ui: &mut Ui, movil: bool) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if movil { 34.0 } else { 40.0 }), Sense::hover());
        ui.painter().rect_filled(r, 6, CAJA);
        // centro: reloj y vúmetro horizontal del master
        if !movil {
            let c = r.center();
            let hora = chrono_simple();
            let hora = hora.split(' ').nth(1).unwrap_or("").replace('.', ":");
            ui.painter().text(c - Vec2::new(0.0, 5.0), Align2::CENTER_CENTER, &hora[..hora.len().min(5)], FontId::monospace(13.0), Color32::from_gray(200));
            for (k, dy) in [(0usize, 7.0f32), (1, 11.0)] {
                let db = if self.mix.master[k] > 0.0 { 20.0 * self.mix.master[k].log10() } else { -99.0 };
                let f = ((db + 40.0) / 40.0).clamp(0.0, 1.0);
                let barra = Rect::from_min_size(Pos2::new(c.x - 60.0, c.y + dy), Vec2::new(120.0, 2.5));
                ui.painter().rect_filled(barra, 1, Color32::from_gray(30));
                let col = if f > 0.92 { Color32::from_rgb(255, 80, 80) } else { Color32::from_gray(210) };
                ui.painter().rect_filled(Rect::from_min_size(barra.min, Vec2::new(120.0 * f, 2.5)), 1, col);
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(8.0, 3.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
            if let Some(t) = &self.logo {
                ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::splat(18.0)));
            }
            ui.label(RichText::new("MixEngine").size(14.5).strong().color(Color32::from_gray(232)))
                .on_hover_text("Teclas: Espacio = play / pausa del plato que tiene el ratón encima · 1 a 8 = sus cues · Q W E = Play, Cue y Sync del plato A · I O P = los del B · T = transición · Ctrl+F = buscar · flechas izquierda y derecha = crossfader · F5 = volver al estudio · arrastra una canción de la lista a un plato para cargarla");
            if movil {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if boton(ui, "Estudio", false, Vec2::new(70.0, 26.0)).clicked() {
                        self.alternar_mix();
                    }
                    self.mix_grabar(ui, Vec2::new(78.0, 26.0));
                });
                return;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // master
                let mut mv = self.mix.mezcla.master;
                perilla(ui, &mut mv, 0.0, 1.5, 0.9, Color32::from_gray(225), false, |v| format!("{:.0}%", v / 0.9 * 100.0)).on_hover_text("Volumen del master");
                self.mix.mezcla.master = mv;
                ui.label(RichText::new("MASTER").size(9.5).color(Color32::from_gray(120)));
                ui.add_space(10.0);
                self.mix_grabar(ui, Vec2::new(128.0, 30.0));
                ui.add_space(4.0);
                // tu canción del estudio al plato que no suena
                let t_mia = match &self.mix.preparando {
                    Some((_, av)) => format!("Preparando {:.0} %", av.load(Ordering::Relaxed) as f32 / 10.0),
                    None => "Tu canción".into(),
                };
                if boton(ui, &t_mia, self.mix.preparando.is_some(), Vec2::new(116.0, 30.0))
                    .on_hover_text("Pone la canción de tu Playlist en el plato que no está sonando, para compararla con una canción de referencia o mezclarla (también en el menú «···» de cada plato)")
                    .clicked()
                    && self.mix.preparando.is_none()
                {
                    // el plato libre; si los dos suenan, el que está más bajo en el crossfader (pregunta antes)
                    let p = (0..2).find(|&p| !self.mix_sonando(p) && self.mix.platos[p].pista.is_none())
                        .or_else(|| (0..2).find(|&p| !self.mix_sonando(p)))
                        .unwrap_or(if self.mix.mezcla.cruce > 0.0 { 0 } else { 1 });
                    self.mix_mi_cancion(p);
                }
            });
        });
    }

    /// Transición, en el mezclador justo debajo del crossfader (es la que lo mueve sola): un botón
    /// partido. La parte grande la hace (de qué plato a cuál, el tipo y cuánto dura, y se llena con
    /// el avance); la flechita de la derecha elige el tipo y el largo.
    fn mix_transicion_ui(&mut self, ui: &mut Ui, tam: Vec2) {
        let estado = self.mix_transicion_estado();
        let (r, _) = ui.allocate_exact_size(tam, Sense::hover());
        let w_flecha = 30.0;
        let r_main = Rect::from_min_max(r.min, Pos2::new(r.right() - w_flecha, r.bottom()));
        let r_flecha = Rect::from_min_max(Pos2::new(r.right() - w_flecha, r.top()), r.max);
        let main = ui.interact(r_main, ui.scope_id().with("mix_trans"), Sense::click());
        let flecha = ui.interact(r_flecha, ui.scope_id().with("mix_trans_tipo"), Sense::click());
        mano(ui, &main);
        mano(ui, &flecha);
        let abierto = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&flecha));
        // de qué plato a cuál (como lo decide la transición)
        let sonando = [self.mix_sonando(0), self.mix_sonando(1)];
        let desde = match (sonando[0], sonando[1]) {
            (true, false) => Some(0),
            (false, true) => Some(1),
            (true, true) => Some(if self.mix.mezcla.cruce <= 0.0 { 0 } else { 1 }),
            _ => None,
        };
        let desde = self.mix.transicion.as_ref().map(|t| t.desde).or(desde);
        let hacia = desde.map(|d| 1 - d);
        let listo = hacia.is_some_and(|h| self.mix.platos[h].pista.is_some() && self.mix.platos[h].cargando.is_none());
        let pa = ui.painter();
        let base = Color32::from_gray(if main.hovered() && listo { 46 } else if listo { 34 } else { 24 });
        pa.rect_filled(r, 7, base);
        pa.rect_filled(r_flecha, egui::CornerRadius { nw: 0, sw: 0, ne: 7, se: 7 }, Color32::from_gray(if flecha.hovered() || abierto { 52 } else { 30 }));
        pa.vline(r_flecha.left(), r.y_range().shrink(6.0), Stroke::new(1.0, Color32::from_gray(14)));
        // avance: se llena de blanco
        let mut oscuro = false;
        match estado {
            Some(None) => {
                let a = (ui.input(|i| i.time) * 3.0).sin() as f32 * 0.5 + 0.5;
                pa.rect_stroke(r_main, egui::CornerRadius { nw: 7, sw: 7, ne: 0, se: 0 }, Stroke::new(1.5, Color32::from_white_alpha((60.0 + 150.0 * a) as u8)), StrokeKind::Inside);
                ui.ctx().request_repaint();
            }
            Some(Some(a)) => {
                let lleno = Rect::from_min_size(r_main.min, Vec2::new(r_main.width() * a, r_main.height()));
                pa.rect_filled(lleno, egui::CornerRadius { nw: 7, sw: 7, ne: 0, se: 0 }, Color32::from_gray(232));
                oscuro = a > 0.5;
                ui.ctx().request_repaint();
            }
            None => {}
        }
        // izquierda: A → B con los colores de los platos
        let cy = r.center().y;
        let x0 = r.left() + 12.0;
        let tenue = !listo && estado.is_none();
        let letra_plato = |p: usize| if tenue { Color32::from_gray(95) } else { color_plato(p) };
        let (pd, ph) = (desde.unwrap_or(0), hacia.unwrap_or(1));
        pa.text(Pos2::new(x0, cy), Align2::LEFT_CENTER, if pd == 0 { "A" } else { "B" }, FontId::proportional(13.0), letra_plato(pd));
        let fl = if oscuro { Color32::from_gray(40) } else { Color32::from_gray(if tenue { 90 } else { 200 }) };
        let (ax, bx) = (x0 + 12.0, x0 + 26.0);
        pa.line_segment([Pos2::new(ax, cy), Pos2::new(bx, cy)], Stroke::new(1.5, fl));
        pa.line_segment([Pos2::new(bx - 4.0, cy - 3.5), Pos2::new(bx, cy)], Stroke::new(1.5, fl));
        pa.line_segment([Pos2::new(bx - 4.0, cy + 3.5), Pos2::new(bx, cy)], Stroke::new(1.5, fl));
        pa.text(Pos2::new(bx + 4.0, cy), Align2::LEFT_CENTER, if ph == 0 { "A" } else { "B" }, FontId::proportional(13.0), letra_plato(ph));
        // texto: qué hace y, abajo, el tipo y cuánto dura
        let est = self.mix.trans_estilo as usize % ESTILOS.len();
        let largo = if est == 10 { "al compás".to_string() } else if self.mix.trans_largo <= 4.0 { "1 compás".into() } else { format!("{:.0} compases", self.mix.trans_largo / 4.0) };
        let titulo = match estado {
            Some(None) => "Esperando compás…".to_string(),
            Some(Some(a)) if a >= 1.0 => "Lista".to_string(),
            Some(Some(a)) => format!("Mezclando {:.0} %", a * 100.0),
            None => "TRANSICIÓN".to_string(),
        };
        let tx = bx + 22.0;
        let c1 = if oscuro { Color32::from_gray(15) } else if tenue { Color32::from_gray(120) } else { Color32::WHITE };
        let c2 = if oscuro { Color32::from_gray(60) } else { Color32::from_gray(if tenue { 90 } else { 150 }) };
        pa.text(Pos2::new(tx, cy - 6.5), Align2::LEFT_CENTER, titulo, FontId::proportional(12.0), c1);
        pa.text(Pos2::new(tx, cy + 7.5), Align2::LEFT_CENTER, format!("{} · {largo}", ESTILOS[est].0), FontId::proportional(10.0), c2);
        // tecla
        if estado.is_none() && !self.plat.mobile && r_main.width() > 150.0 {
            let rt = Rect::from_center_size(Pos2::new(r_main.right() - 13.0, cy), Vec2::new(15.0, 15.0));
            pa.rect_stroke(rt, 3, Stroke::new(1.0, Color32::from_gray(70)), StrokeKind::Inside);
            pa.text(rt.center(), Align2::CENTER_CENTER, "T", FontId::proportional(9.5), Color32::from_gray(140));
        }
        // flechita
        let c = r_flecha.center();
        let s = 4.0;
        pa.line_segment([c + Vec2::new(-s, -s * 0.5), c + Vec2::new(0.0, s * 0.5)], Stroke::new(1.6, Color32::from_gray(220)));
        pa.line_segment([c + Vec2::new(0.0, s * 0.5), c + Vec2::new(s, -s * 0.5)], Stroke::new(1.6, Color32::from_gray(220)));
        let ayuda = if estado.is_some() {
            "Otra vez (o mover el crossfader): cancelar · tecla T".to_string()
        } else if desde.is_none() {
            "Pon a sonar una canción y carga otra en el otro plato".to_string()
        } else if !listo {
            format!("Carga una canción en el plato {}", if ph == 0 { "A" } else { "B" })
        } else {
            format!("Pasa del plato {} al {} como un DJ: la nueva se pone al mismo tempo y en el mismo lugar del compás, entra al empezar un compás y el crossfader, los graves, el filtro y los efectos hacen el cambio solos. Al terminar, la velocidad vuelve despacio a la normal · tecla T", if pd == 0 { "A" } else { "B" }, if ph == 0 { "A" } else { "B" })
        };
        if main.on_hover_text(ayuda).clicked() {
            self.mix_transicion();
        }
        let flecha = flecha.on_hover_text(format!("Tipo de transición: {} · {largo}", ESTILOS[est].0));
        egui::Popup::menu(&flecha).show(|ui| self.mix_menu_transicion(ui));
    }

    /// Grabar el master: una cápsula con el punto rojo; grabando, el punto late y corre el tiempo.
    fn mix_grabar(&mut self, ui: &mut Ui, tam: Vec2) {
        let g = self.mix.grabando;
        let (r, resp) = ui.allocate_exact_size(tam, Sense::click());
        mano(ui, &resp);
        let pa = ui.painter();
        let rojo = Color32::from_rgb(230, 45, 55);
        let fondo = if g { Color32::from_rgb(52, 14, 17) } else if resp.hovered() { Color32::from_gray(40) } else { Color32::from_gray(27) };
        pa.rect_filled(r, r.height() * 0.5, fondo);
        if g {
            pa.rect_stroke(r, r.height() * 0.5, Stroke::new(1.2, rojo), StrokeKind::Inside);
            ui.ctx().request_repaint();
        }
        // el punto: anillo apagado; grabando, lleno y latiendo
        let c = Pos2::new(r.left() + r.height() * 0.5 + 2.0, r.center().y);
        if g {
            let a = (ui.input(|i| i.time) * 4.0).sin() as f32 * 0.5 + 0.5;
            pa.circle_filled(c, 7.0 + 2.0 * a, rojo.gamma_multiply(0.25));
            pa.circle_filled(c, 5.0, rojo);
        } else {
            pa.circle_stroke(c, 5.5, Stroke::new(1.5, rojo));
            pa.circle_filled(c, 3.0, rojo);
        }
        let x = c.x + 12.0;
        if g {
            pa.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, "REC", FontId::proportional(11.5), rojo);
            pa.text(Pos2::new(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, mmss(dj::estado().segundos_grabados() as f64).split('.').next().unwrap_or("").to_string(), FontId::monospace(12.5), Color32::WHITE);
        } else {
            pa.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, if r.width() < 110.0 { "Grabar" } else { "Grabar mezcla" }, FontId::proportional(12.0), Color32::from_gray(215));
        }
        if resp.on_hover_text(if g { "Parar: se guarda un WAV en tu carpeta de exportar y cae en una pista nueva de la Playlist (Ctrl+Z la quita)" } else { "Graba todo lo que sale por el master" }).clicked() {
            self.mix.grabando = !g;
            dj::enviar(DjCmd::Grabar(!g));
        }
    }

    /// Onda de un plato que corre bajo la línea fija del medio, en el color del plato (graves oscuros,
    /// medios del color, agudos casi blancos), con la rejilla de tiempos, los cues y el bucle.
    fn mix_onda(&mut self, ui: &mut Ui, p: usize, alto: f32) {
        let ancho = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ancho, alto), Sense::click_and_drag());
        self.mix.zonas[p][1] = Some(r.intersect(ui.clip_rect()));
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 4, Color32::from_gray(9));
        let cx = r.center().x;
        let zoom = self.mix.zoom_s.max(1.0) as f64;
        let pos = self.mix_pos(p);
        let col = color_plato(p);
        if let Some(t) = &self.mix.platos[p].pista {
            let seg_px = zoom / ancho as f64;
            let n = t.an.picos.len();
            let mid = r.center().y;
            let h = alto * 0.47;
            let tonos = [col.gamma_multiply(0.42), col, lerp_col(col, Color32::WHITE, 0.6)];
            let mut x = r.left();
            while x < r.right() {
                let s0 = pos + (x - cx) as f64 * seg_px;
                let s1 = s0 + seg_px * 2.0;
                if s1 >= 0.0 && s0 <= t.dur && n > 0 {
                    let i0 = ((s0 / PICO_S).max(0.0) as usize).min(n - 1);
                    let i1 = ((s1 / PICO_S) as usize).min(n - 1).max(i0);
                    let mut v = [0.0f32; 3];
                    for pk in &t.an.picos[i0..=i1] {
                        for b in 0..3 {
                            v[b] = v[b].max(pk[b]);
                        }
                    }
                    let atenua = if x < cx { 0.5 } else { 1.0 };
                    for b in 0..3 {
                        let a = (v[b] * [1.1, 1.6, 2.3][b]).min(1.0) * h * [1.0, 0.8, 0.55][b];
                        if a > 0.5 {
                            painter.line_segment([Pos2::new(x, mid - a), Pos2::new(x, mid + a)], Stroke::new(2.0, tonos[b].gamma_multiply(atenua)));
                        }
                    }
                }
                x += 2.0;
            }
            let beat = 60.0 / t.an.bpm.max(40.0) as f64;
            let desde = ((pos - zoom / 2.0 - t.an.primer_beat) / beat).floor() as i64;
            let hasta = ((pos + zoom / 2.0 - t.an.primer_beat) / beat).ceil() as i64;
            if hasta - desde < 400 {
                for k in desde..=hasta {
                    let s = t.an.primer_beat + k as f64 * beat;
                    let x = cx + ((s - pos) / seg_px) as f32;
                    let fuerte = k.rem_euclid(4) == 0;
                    let a = if fuerte { 0.5 } else { 0.2 };
                    let l = if fuerte { 7.0 } else { 4.0 };
                    painter.line_segment([Pos2::new(x, r.top()), Pos2::new(x, r.top() + l)], Stroke::new(1.0, Color32::WHITE.gamma_multiply(a)));
                    painter.line_segment([Pos2::new(x, r.bottom() - l), Pos2::new(x, r.bottom())], Stroke::new(1.0, Color32::WHITE.gamma_multiply(a)));
                }
            }
            if let Some((a, z)) = self.mix.platos[p].bucle {
                let xa = cx + ((a - pos) / seg_px) as f32;
                let xz = cx + ((z - pos) / seg_px) as f32;
                painter.rect_filled(Rect::from_x_y_ranges(xa..=xz, r.y_range()), 0, col.gamma_multiply(0.14));
                painter.vline(xa, r.y_range(), Stroke::new(1.0, col));
                painter.vline(xz, r.y_range(), Stroke::new(1.0, col));
            }
            let marca = |s: f64, txt: &str| {
                let x = cx + ((s - pos) / seg_px) as f32;
                if x > r.left() - 10.0 && x < r.right() + 10.0 {
                    painter.vline(x, r.y_range(), Stroke::new(1.0, Color32::from_gray(140)));
                    painter.add(egui::Shape::convex_polygon(vec![Pos2::new(x - 4.0, r.top()), Pos2::new(x + 4.0, r.top()), Pos2::new(x, r.top() + 5.0)], Color32::WHITE, Stroke::NONE));
                    painter.text(Pos2::new(x + 3.0, r.bottom() - 1.0), Align2::LEFT_BOTTOM, txt, FontId::proportional(9.0), Color32::from_gray(190));
                }
            };
            marca(self.mix.platos[p].cue, "CUE");
            for (i, c) in self.mix.platos[p].cues.iter().enumerate() {
                if let Some(s) = c {
                    marca(*s, &(i + 1).to_string());
                }
            }
        } else {
            let txt = match &self.mix.platos[p].cargando {
                Some((_, n, _)) => format!("Analizando «{}»…", nombre_limpio(n)),
                None => String::new(),
            };
            painter.text(r.center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, txt, FontId::proportional(11.0), DIM);
        }
        painter.vline(cx, r.y_range(), Stroke::new(2.0, Color32::WHITE));
        // etiqueta del plato en su color
        let et = Rect::from_min_size(r.left_top() + Vec2::new(4.0, 4.0), Vec2::new(16.0, 16.0));
        painter.rect_filled(et, 3, col);
        painter.text(et.center(), Align2::CENTER_CENTER, if p == 0 { "A" } else { "B" }, FontId::proportional(11.0), letra_sobre(col));
        if self.mix.platos[p].pista.is_some() {
            if resp.dragged() {
                let dx = resp.drag_delta().x as f64;
                let seg = -dx * zoom / ancho as f64;
                if self.mix_sonando(p) {
                    let dt = ui.input(|i| i.stable_dt).max(0.004) as f64;
                    let v = 1.0 + seg / dt / self.mix.platos[p].k.tempo.max(0.1) as f64;
                    dj::enviar(DjCmd::Scratch { p, v: Some(v.clamp(-6.0, 6.0) as f32) });
                } else {
                    self.mix_ir(p, (pos + seg).max(0.0));
                }
                self.mix.platos[p].onda_arrastre = true;
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            } else if self.mix.platos[p].onda_arrastre {
                self.mix.platos[p].onda_arrastre = false;
                dj::enviar(DjCmd::Scratch { p, v: None });
            } else if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                let z = ui.input(|i| i.zoom_delta());
                if (z - 1.0).abs() > 1e-3 {
                    self.mix.zoom_s = (self.mix.zoom_s / z).clamp(2.0, 40.0);
                }
            }
        }
    }

    /// Un plato entero. `alto` = lo que tiene para dibujarse (el giradiscos se ajusta a eso).
    fn mix_plato(&mut self, ui: &mut Ui, p: usize, alto: f32, movil: bool) {
        let fr = Frame::new().fill(FONDO).stroke(Stroke::new(1.0, BORDE)).corner_radius(8).inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.set_width(ui.available_width().max(10.0));
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
            // borde de abajo del plato (sin los márgenes): los pads se estiran hasta ahí
            let y_fin = ui.cursor().top() + alto - 14.0;
            self.mix_cabeza(ui, p, movil);
            self.mix_vista_general(ui, p);
            let ancho = ui.available_width();
            if movil {
                // teléfono: giradiscos y velocidad, transporte, pads
                let jog = (ancho - 46.0).clamp(80.0, 150.0);
                ui.horizontal_top(|ui| {
                    self.mix_jog(ui, p, jog);
                    self.mix_velocidad(ui, p, jog);
                });
                self.mix_transporte(ui, p, ancho);
                self.mix_bucle_fila(ui, p);
                self.mix_pads(ui, p, ancho, 34.0, true);
                return;
            }
            // PC: hacia afuera los grupos de pads y, a su lado, bucle, efectos, interruptores y pads;
            // hacia adentro (junto al mezclador) el giradiscos con CUE · PLAY · SYNC y la velocidad
            let alto_cols = (y_fin - ui.cursor().top()).max(150.0);
            let jog = (alto_cols - 46.0).min(ancho * 0.42 - 46.0).clamp(110.0, 270.0);
            let w_dentro = jog + 46.0;
            let w_grupos = 88.0;
            let w_pads = (ancho - w_dentro - w_grupos - 10.0).max(220.0);
            ui.horizontal_top(|ui| {
                let grupos = |this: &mut Self, ui: &mut Ui| this.mix_grupos(ui, p, w_grupos, alto_cols);
                let pads = |this: &mut Self, ui: &mut Ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w_pads);
                        this.mix_bucle_fila(ui, p);
                        this.mix_efectos(ui, p);
                        this.mix_interruptores(ui, p);
                        let alto_pad = ((y_fin - ui.cursor().top() - 4.0) / 2.0).clamp(26.0, 72.0);
                        this.mix_pads(ui, p, w_pads, alto_pad, false);
                    });
                };
                let dentro = |this: &mut Self, ui: &mut Ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w_dentro);
                        ui.horizontal_top(|ui| {
                            if p == 0 {
                                this.mix_jog(ui, p, jog);
                                this.mix_velocidad(ui, p, jog);
                            } else {
                                this.mix_velocidad(ui, p, jog);
                                this.mix_jog(ui, p, jog);
                            }
                        });
                        this.mix_transporte(ui, p, w_dentro);
                    });
                };
                if p == 0 {
                    grupos(self, ui);
                    pads(self, ui);
                    dentro(self, ui);
                } else {
                    dentro(self, ui);
                    pads(self, ui);
                    grupos(self, ui);
                }
            });
        });
        self.mix.zonas[p][0] = Some(fr.response.rect.intersect(ui.clip_rect()));
    }

    /// Grupos de pads en una columna (hacia afuera del plato): tocar uno cambia lo que hacen los 8 pads.
    fn mix_grupos(&mut self, ui: &mut Ui, p: usize, w: f32, alto: f32) {
        ui.vertical(|ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 4.0;
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 14.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, "PADS", FontId::proportional(9.5), Color32::from_gray(120));
            let n = GRUPOS.len() as f32;
            let h = ((alto - 18.0 - 4.0 * (n - 1.0)) / n).clamp(14.0, 46.0);
            let color = color_plato(p);
            for (modo, nombre, ayuda) in GRUPOS {
                let on = self.mix.platos[p].modo_pads == modo;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
                mano(ui, &resp);
                let pa = ui.painter();
                let t = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, 0.12);
                // el elegido: fondo teñido del color del plato y una barra del lado de los pads
                let base = Color32::from_gray(if resp.hovered() { 32 } else { 21 });
                pa.rect_filled(r, 5, lerp_col(base, lerp_col(Color32::from_gray(26), color, 0.22), t));
                if t > 0.01 {
                    let x = if p == 0 { r.right() - 2.0 } else { r.left() + 2.0 };
                    let barra = Rect::from_center_size(Pos2::new(x, r.center().y), Vec2::new(3.0, (r.height() - 8.0) * t));
                    pa.rect_filled(barra, 2, color);
                }
                let tl = if h < 20.0 { 9.5 } else { 10.5 };
                pa.text(r.center(), Align2::CENTER_CENTER, nombre, FontId::proportional(tl), lerp_col(Color32::from_gray(if resp.hovered() { 210 } else { 160 }), Color32::WHITE, t));
                if resp.on_hover_text(ayuda).clicked() {
                    self.mix_soltar_roll(p);
                    self.mix.platos[p].modo_pads = modo;
                }
            }
        });
    }

    /// Cabeza del plato: título y artista; a la derecha los tiempos y el BPM grande en el color del plato.
    fn mix_cabeza(&mut self, ui: &mut Ui, p: usize, movil: bool) {
        let col = color_plato(p);
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if movil { 38.0 } else { 44.0 }), Sense::hover());
        // menú del plato: clonar, tono igual, repetir, deshacer carga y expulsar
        let rm = Rect::from_min_size(r.left_top(), Vec2::new(22.0, 20.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(rm), |ui| {
            ui.menu_button("···", |ui| self.mix_menu_plato(ui, p)).response.on_hover_text("Opciones del plato");
        });
        let r = Rect::from_min_max(r.left_top() + Vec2::new(26.0, 0.0), r.right_bottom());
        let pa = ui.painter_at(r);
        let pos = self.mix_pos(p);
        let tempo = self.mix.platos[p].k.tempo;
        let Some(t) = &self.mix.platos[p].pista else {
            let txt = if self.mix.platos[p].cargando.is_some() { "Cargando…" } else { "Elige una canción abajo" };
            pa.text(r.left_center(), Align2::LEFT_CENTER, txt, FontId::proportional(13.0), Color32::from_gray(110));
            return;
        };
        let (artista, titulo) = artista_titulo(&t.nombre);
        let cambio = self.mix.mi_cancion_cambio[p] && t.ruta.as_os_str() == RUTA_MI_CANCION;
        // derecha: BPM grande
        let bpm_txt = format!("{:.1}", t.an.bpm * tempo);
        let g_bpm = pa.layout_no_wrap(bpm_txt.clone(), FontId::monospace(if movil { 17.0 } else { 23.0 }), col);
        let x_bpm = r.right() - g_bpm.size().x - 2.0;
        pa.text(Pos2::new(r.right() - 2.0, r.top() - 1.0), Align2::RIGHT_TOP, &bpm_txt, FontId::monospace(if movil { 17.0 } else { 23.0 }), col);
        pa.text(Pos2::new(r.right() - 2.0, r.bottom()), Align2::RIGHT_BOTTOM, format!("{:+.1}%", (tempo - 1.0) * 100.0), FontId::monospace(10.0), Color32::from_gray(150));
        // tiempos y tonalidad
        let mut x_fin = x_bpm - 12.0;
        if !movil {
            let queda = (t.dur - pos).max(0.0) / tempo.max(0.1) as f64;
            // aviso de fin: los últimos 30 segundos el tiempo que queda parpadea en rojo
            let fin = queda < 30.0 && !self.mix.platos[p].k.repetir && dj::estado().sonando[p].load(Ordering::Relaxed);
            let c_queda = if fin && ui.input(|i| i.time).fract() < 0.5 { ROJO } else { Color32::from_gray(232) };
            pa.text(Pos2::new(x_fin, r.top() + 1.0), Align2::RIGHT_TOP, format!("-{}{}", if self.mix.platos[p].k.repetir { "REP " } else { "" }, mmss(queda)), FontId::monospace(15.0), c_queda);
            pa.text(Pos2::new(x_fin, r.bottom()), Align2::RIGHT_BOTTOM, format!("{}  ·  {}", mmss(pos), t.an.tono), FontId::monospace(10.0), Color32::from_gray(140));
            x_fin -= 150.0;
        }
        // izquierda: título y artista (se cortan si no entran)
        let ancho_txt = (x_fin - r.left()).max(40.0);
        let corta = |s: &str, tam: f32| -> String {
            let mut s = s.to_string();
            while s.chars().count() > 3 && pa.layout_no_wrap(s.clone(), FontId::proportional(tam), Color32::WHITE).size().x > ancho_txt {
                s.pop();
                s = s.trim_end_matches('…').to_string();
                s.push('…');
                if s.chars().count() <= 4 {
                    break;
                }
                let n = s.chars().count();
                s = s.chars().take(n - 2).collect::<String>() + "…";
            }
            s
        };
        pa.text(r.left_top() + Vec2::new(2.0, 1.0), Align2::LEFT_TOP, corta(&titulo, 15.0), FontId::proportional(if movil { 12.5 } else { 15.0 }), Color32::from_gray(240));
        if cambio {
            // tu canción cambió en el estudio: aviso que se puede tocar para prepararla otra vez
            let txt = corta("Cambió en el estudio · actualizar", 11.5);
            let g = pa.layout_no_wrap(txt.clone(), FontId::proportional(11.5), Color32::WHITE);
            let ra = Rect::from_min_size(Pos2::new(r.left() + 2.0, r.bottom() - g.size().y - 1.0), g.size() + Vec2::new(2.0, 1.0));
            let resp = ui.interact(ra, ui.scope_id().with(("mix_actualizar", p)), Sense::click());
            mano(ui, &resp);
            let parpadeo = ui.input(|i| i.time).fract() < 0.6;
            let c = if resp.hovered() { Color32::WHITE } else if parpadeo { color_plato(p) } else { Color32::from_gray(170) };
            pa.text(ra.left_top(), Align2::LEFT_TOP, &txt, FontId::proportional(11.5), c);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            if resp.on_hover_text("Tu canción cambió desde que la pusiste en este plato: se prepara otra vez y sigue desde donde iba").clicked() {
                self.mix_actualizar_mi_cancion(p);
            }
        } else if !artista.is_empty() {
            pa.text(r.left_bottom() + Vec2::new(2.0, 0.0), Align2::LEFT_BOTTOM, corta(&artista, 11.5), FontId::proportional(11.5), Color32::from_gray(140));
        }
    }

    /// Menú del plato (botón «⋯» de la cabeza).
    fn mix_menu_plato(&mut self, ui: &mut Ui, p: usize) {
        let otro = if p == 0 { "B" } else { "A" };
        let hay = self.mix.platos[p].pista.is_some();
        let hay_otro = self.mix.platos[1 - p].pista.is_some();
        if ui.add_enabled(self.mix.preparando.is_none(), egui::Button::new("Cargar tu canción del estudio")).on_hover_text("Pone aquí la canción de tu Playlist, tal como saldría al exportarla, para compararla con una canción de referencia o mezclarla").clicked() {
            self.mix_mi_cancion(p);
            ui.close();
        }
        ui.separator();
        if ui.add_enabled(hay_otro, egui::Button::new(format!("Clonar el plato {otro}"))).on_hover_text("Pone aquí la misma canción del otro plato, en el mismo lugar y a la misma velocidad").clicked() {
            self.mix_clonar(p);
            ui.close();
        }
        if ui.add_enabled(hay && hay_otro, egui::Button::new(format!("Tono igual al plato {otro}"))).on_hover_text("Sube o baja el tono para que las dos canciones combinen").clicked() {
            self.mix_tono_igual(p);
            ui.close();
        }
        if ui.add_enabled(hay && self.mix.platos[p].k.semitonos != 0.0, egui::Button::new("Tono original")).clicked() {
            self.mix.platos[p].k.semitonos = 0.0;
            ui.close();
        }
        let mut rep = self.mix.platos[p].k.repetir;
        if ui.checkbox(&mut rep, "Repetir canción al terminar").changed() {
            self.mix.platos[p].k.repetir = rep;
        }
        ui.separator();
        let anterior = self.mix.platos[p].anterior.as_ref().and_then(|(r, _)| r.file_stem()).map(|n| n.to_string_lossy().to_string());
        if ui.add_enabled(anterior.is_some(), egui::Button::new("Deshacer carga")).on_hover_text(anterior.map(|n| format!("Vuelve a poner «{n}» donde iba")).unwrap_or_default()).clicked() {
            self.mix_deshacer_carga(p);
            ui.close();
        }
        if ui.add_enabled(hay, egui::Button::new("Expulsar canción")).clicked() {
            self.mix_expulsar(p);
            ui.close();
        }
        // llevar al estudio: el bucle puesto (o la canción entera), toda o una parte
        ui.separator();
        let bucle = self.mix.platos[p].bucle.is_some() && self.mix.platos[p].roll.is_none();
        ui.label(RichText::new(if bucle { "Llevar el bucle al estudio" } else { "Llevar la canción al estudio" }).size(11.0).color(Color32::from_gray(150)))
            .on_hover_text("Con un bucle puesto se lleva solo ese trozo. En la Playlist queda ajustado al tempo de tu proyecto.");
        let partes = self.mix.platos[p].partes_buf.is_some();
        let mut filas: Vec<(Option<usize>, &str)> = vec![(None, "Todo")];
        if partes {
            filas.extend((0..4).map(|i| (Some(i), dj::PARTES[i])));
        }
        let mut hacer = None;
        egui::Grid::new(("llevar", p)).spacing(Vec2::new(6.0, 3.0)).show(ui, |ui| {
            for (parte, n) in filas {
                ui.label(n);
                if ui.add_enabled(hay, egui::Button::new("a la Playlist")).clicked() {
                    hacer = Some((parte, false));
                }
                if ui.add_enabled(hay, egui::Button::new("al NN Sampler")).clicked() {
                    hacer = Some((parte, true));
                }
                ui.end_row();
            }
        });
        if hay && !partes {
            ui.label(RichText::new("Para llevar solo la voz, la batería o el bajo, sepárala primero con los pads PARTES.").size(10.5).color(Color32::from_gray(120)));
        }
        if let Some((parte, sampler)) = hacer {
            self.mix_al_estudio(p, parte, sampler);
            ui.close();
        }
    }

    /// Toda la canción en una franja: lo que ya sonó más apagado; tocarla salta ahí.
    fn mix_vista_general(&mut self, ui: &mut Ui, p: usize) {
        let col = color_plato(p);
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click_and_drag());
        mano(ui, &resp);
        let pa = ui.painter_at(r);
        pa.rect_filled(r, 4, Color32::from_gray(8));
        let pos = self.mix_pos(p);
        let sonando = self.mix_sonando(p);
        let Some(t) = &self.mix.platos[p].pista else { return };
        let n = t.an.picos.len().max(1);
        let w = r.width().max(1.0) as usize;
        let f_pos = (pos / t.dur.max(0.01)) as f32;
        for x in 0..w {
            let i0 = (x * n / w).min(n - 1);
            let i1 = ((x + 1) * n / w).clamp(i0 + 1, n);
            let v = t.an.picos[i0..i1].iter().fold(0f32, |m, k| m.max(k[0] * 0.6 + k[1] * 0.8 + k[2]));
            let a = (v * 0.6).min(1.0) * r.height() * 0.46;
            let xx = r.left() + x as f32;
            let ya = (x as f32 / w as f32) < f_pos;
            pa.vline(xx, (r.center().y - a)..=(r.center().y + a), Stroke::new(1.0, if ya { col.gamma_multiply(0.35) } else { col.gamma_multiply(0.9) }));
        }
        for c in self.mix.platos[p].cues.iter().flatten() {
            let x = r.left() + r.width() * (*c / t.dur.max(0.01)) as f32;
            pa.vline(x, (r.top())..=(r.top() + 6.0), Stroke::new(1.5, Color32::WHITE));
        }
        let xp = r.left() + r.width() * f_pos;
        pa.vline(xp, r.y_range(), Stroke::new(2.0, Color32::WHITE));
        if let (true, Some(m)) = (resp.clicked() || resp.dragged(), resp.interact_pointer_pos()) {
            let s = ((m.x - r.left()) / r.width()).clamp(0.0, 1.0) as f64 * t.dur;
            self.mix_ir(p, s);
        }
        // aviso de final: en los últimos 30 s el borde parpadea
        let queda = (t.dur - pos) / self.mix.platos[p].k.tempo.max(0.1) as f64;
        if sonando && queda < 30.0 && (ui.input(|i| i.time) * 2.0) as i64 % 2 == 0 {
            pa.rect_stroke(r, 4, Stroke::new(1.5, col), StrokeKind::Inside);
        }
    }

    /// CUE · PLAY · SYNC en una fila.
    fn mix_transporte(&mut self, ui: &mut Ui, p: usize, ancho: f32) {
        let col = color_plato(p);
        let pos = self.mix_pos(p);
        let sonando = self.mix_sonando(p);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let w_stop = 34.0;
            let w = (ancho - w_stop - 15.0) / 3.0;
            let tam = Vec2::new(w, 40.0);
            // STOP (cuadrado): para y vuelve al principio de la canción
            let (rs, resp_s) = ui.allocate_exact_size(Vec2::new(w_stop, 40.0), Sense::click());
            mano(ui, &resp_s);
            ui.painter().rect_filled(rs, 5, Color32::from_gray(if resp_s.hovered() { 40 } else { 27 }));
            ui.painter().rect_filled(Rect::from_center_size(rs.center(), Vec2::splat(11.0)), 1, Color32::from_gray(225));
            if resp_s.on_hover_text("Stop: para la canción y la deja al principio").clicked() {
                self.mix_stop(p);
            }
            // CUE (como en las bandejas):
            // · sonando: vuelve al punto de cue y se queda quieto ahí (sin mover el cue)
            // · quieto: marca el cue donde estás y suena mientras lo mantienes; al soltar vuelve al cue
            let cue = boton_c(ui, "CUE", self.mix.platos[p].cue_previo, tam, Some(Color32::from_gray(235))).on_hover_text("Sonando: vuelve al cue y para · Quieto: marca el cue aquí y suena mientras lo mantienes; al soltar vuelve al cue");
            let abajo = cue.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
            let recien = abajo && !self.mix.platos[p].cue_abajo;
            self.mix.platos[p].cue_abajo = abajo;
            if recien && self.mix.platos[p].pista.is_some() {
                let c = self.mix.platos[p].cue;
                if sonando {
                    dj::enviar(DjCmd::Tocar { p, on: false });
                    self.mix.automix_pausa = self.mix.automix;
                    self.mix_ir(p, c);
                } else {
                    // quieto en el cue: solo lo hace sonar; en otro lugar: el cue pasa a ser este
                    if (pos - c).abs() > 0.02 {
                        let n = self.mix_al_tiempo(p, pos);
                        let n = if (n - pos).abs() < 0.08 { n } else { pos };
                        self.mix.platos[p].cue = n;
                        self.mix_ir(p, n);
                    }
                    self.mix.platos[p].cue_previo = true;
                    dj::enviar(DjCmd::Tocar { p, on: true });
                }
            } else if !abajo && self.mix.platos[p].cue_previo {
                self.mix.platos[p].cue_previo = false;
                dj::enviar(DjCmd::Tocar { p, on: false });
                let c = self.mix.platos[p].cue;
                self.mix_ir(p, c);
            }
            // PLAY: se enciende del color del plato mientras suena
            let (rect, resp) = ui.allocate_exact_size(tam, Sense::click());
            let t = ui.ctx().animate_bool_with_time(resp.id, sonando, 0.12);
            let base = if resp.hovered() { Color32::from_gray(40) } else { Color32::from_gray(27) };
            ui.painter().rect_filled(rect, 5, lerp_col(base, col, t));
            let c = rect.center();
            let ic = lerp_col(Color32::from_gray(225), letra_sobre(col), t);
            // play y pausa juntos, como en las bandejas
            ui.painter().add(egui::Shape::convex_polygon(vec![c + Vec2::new(-11.0, -7.0), c + Vec2::new(-11.0, 7.0), c + Vec2::new(-1.0, 0.0)], ic, Stroke::NONE));
            for dx in [4.0, 9.0] {
                ui.painter().rect_filled(Rect::from_center_size(c + Vec2::new(dx, 0.0), Vec2::new(3.0, 13.0)), 1, ic);
            }
            mano(ui, &resp);
            // al apretar (no al soltar), para que entre justo en el golpe
            let apretado = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
            resp.on_hover_text("Reproducir / pausar");
            if apretado {
                self.mix_tocar(p);
            }
            if boton(ui, "SYNC", false, tam).on_hover_text("Toma el tempo del otro plato y cae en el mismo lugar del compás").clicked() {
                self.mix_sync(p);
            }
        });
    }

    /// Control de velocidad vertical, con el porcentaje arriba y el rango abajo.
    fn mix_velocidad(&mut self, ui: &mut Ui, p: usize, alto: f32) {
        let col = color_plato(p);
        ui.vertical(|ui| {
            ui.set_width(40.0);
            ui.spacing_mut().item_spacing.y = 3.0;
            let rango = self.mix.platos[p].rango.max(0.02);
            let mut t = self.mix.platos[p].k.tempo;
            let r = fader_v(ui, &mut t, (1.0 - rango).max(0.02), 1.0 + rango, 1.0, Vec2::new(38.0, (alto - 48.0).max(60.0)), true, col);
            if r.changed() {
                self.mix.platos[p].k.tempo = t;
                self.mix.platos[p].volver_tempo = None;
            }
            r.on_hover_text(format!("Velocidad {:+.1} %: arriba más lenta, abajo más rápida (Shift = fino) · doble clic: 0 % de golpe", (t - 1.0) * 100.0));
            // botón chiquito: vuelve a la velocidad normal despacio
            let volviendo = self.mix.platos[p].volver_tempo.is_some();
            if boton_c(ui, "0", volviendo, Vec2::new(38.0, 20.0), Some(col)).on_hover_text("Vuelve a la velocidad normal poco a poco").clicked() && (t - 1.0).abs() > 1e-4 {
                let ahora = ui.input(|i| i.time);
                self.mix.platos[p].volver_tempo = Some((ahora, t, (1.0 + (t - 1.0).abs() as f64 * 8.0).min(3.0)));
            }
            let txt = format!("±{}", (rango * 100.0).round() as u32);
            if boton(ui, &txt, false, Vec2::new(38.0, 20.0)).on_hover_text("Rango: ±8, ±16, ±25, ±50 o ±100 %").clicked() {
                let i = RANGOS.iter().position(|r| (r - rango).abs() < 1e-3).unwrap_or(0);
                let sig = RANGOS[(i + 1) % RANGOS.len()];
                self.mix.platos[p].rango = sig;
                let k = &mut self.mix.platos[p].k;
                k.tempo = k.tempo.clamp((1.0 - sig).max(0.02), 1.0 + sig);
            }
        });
    }

    /// Giradiscos: un vinilo negro con surcos finos y brillo de luz que no gira, la etiqueta del
    /// color del plato que sí gira, y afuera un aro fino con lo que va sonado de la canción.
    fn mix_jog(&mut self, ui: &mut Ui, p: usize, tam: f32) {
        use std::f32::consts::{FRAC_PI_2, PI, TAU};
        let col = color_plato(p);
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(tam), Sense::click_and_drag());
        let c = r.center();
        let rad = tam * 0.5 - 2.0;
        let pos = self.mix_pos(p);
        let sonando = self.mix_sonando(p);
        let hay = self.mix.platos[p].pista.is_some();
        let pa = ui.painter();
        let arco = |desde: f32, hasta: f32, radio: f32, grosor: f32, color: Color32| {
            let n = ((hasta - desde).abs() / TAU * 90.0).ceil().max(2.0) as usize;
            let pts: Vec<Pos2> = (0..=n).map(|i| c + Vec2::angled(desde + (hasta - desde) * i as f32 / n as f32) * radio).collect();
            pa.add(egui::Shape::line(pts, Stroke::new(grosor, color)));
        };
        // aro de avance por fuera del disco
        let r_aro = rad - 1.5;
        arco(0.0, TAU, r_aro, 3.0, Color32::from_gray(30));
        if let Some(t) = &self.mix.platos[p].pista {
            let f = (pos / t.dur.max(0.01)) as f32;
            if f > 0.0 {
                arco(-FRAC_PI_2, -FRAC_PI_2 + TAU * f, r_aro, 3.0, col);
            }
        }
        // el disco
        let r_disco = rad - 6.0;
        pa.circle_filled(c, r_disco, Color32::from_gray(10));
        // surcos: anillos finos que alternan apenas el tono, con una pista lisa entre medio
        let r_etiqueta = r_disco * 0.36;
        let mut k = r_etiqueta + 3.0;
        let mut i = 0;
        while k < r_disco - 2.0 {
            let liso = (r_disco * 0.62..r_disco * 0.645).contains(&k);
            let g = if liso { 6 } else if i % 2 == 0 { 17 } else { 13 };
            pa.circle_stroke(c, k, Stroke::new(1.0, Color32::from_gray(g)));
            k += 2.0;
            i += 1;
        }
        pa.circle_stroke(c, r_disco, Stroke::new(1.0, Color32::from_gray(38)));
        // brillo de la luz del cuarto: dos reflejos opuestos que no giran con el disco
        for (centro, ancho) in [(-PI * 0.75, 0.55f32), (PI * 0.25, 0.4)] {
            for (j, rr) in [0.5f32, 0.62, 0.74, 0.86].into_iter().enumerate() {
                let a = (16 - j * 3) as u8;
                arco(centro - ancho * 0.5, centro + ancho * 0.5, r_disco * rr, r_disco * 0.1, Color32::from_white_alpha(a));
            }
        }
        // etiqueta del centro: gira a 33⅓ vueltas por minuto
        let ang = (pos * 33.333 / 60.0 * std::f64::consts::TAU) as f32 - FRAC_PI_2;
        let et = if hay { col } else { Color32::from_gray(45) };
        let et = if sonando || !hay { et } else { et.gamma_multiply(0.7) };
        pa.circle_filled(c, r_etiqueta, et);
        pa.circle_filled(c, r_etiqueta * 0.78, lerp_col(et, Color32::BLACK, 0.18));
        // media etiqueta más clara para que se vea girar
        let medio: Vec<Pos2> = std::iter::once(c).chain((0..=24).map(|i| c + Vec2::angled(ang + PI * i as f32 / 24.0) * r_etiqueta * 0.78)).collect();
        pa.add(egui::Shape::convex_polygon(medio, lerp_col(et, Color32::WHITE, 0.14), Stroke::NONE));
        pa.circle_stroke(c, r_etiqueta, Stroke::new(1.0, lerp_col(et, Color32::BLACK, 0.4)));
        // la marca que gira: una línea blanca de la etiqueta al borde
        if hay {
            pa.line_segment([c + Vec2::angled(ang) * r_etiqueta * 0.35, c + Vec2::angled(ang) * (r_disco - 2.0)], Stroke::new(2.0, Color32::from_white_alpha(if sonando { 220 } else { 120 })));
        }
        // eje
        pa.circle_filled(c, (tam * 0.022).max(2.5), Color32::from_gray(200));
        pa.circle_filled(c, (tam * 0.011).max(1.2), Color32::from_gray(60));
        if !hay {
            return;
        }
        let agarrado = resp.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
        if agarrado {
            if let Some(m) = ui.input(|i| i.pointer.interact_pos()) {
                let a = (m - c).angle();
                let dt = ui.input(|i| i.stable_dt).max(0.004);
                if let Some(a_prev) = self.mix.platos[p].jog_ang {
                    let mut da = a - a_prev;
                    if da > std::f32::consts::PI {
                        da -= std::f32::consts::TAU;
                    }
                    if da < -std::f32::consts::PI {
                        da += std::f32::consts::TAU;
                    }
                    let vueltas_s = da / std::f32::consts::TAU / dt;
                    if self.mix.platos[p].vinilo {
                        dj::enviar(DjCmd::Scratch { p, v: Some((vueltas_s * 60.0 / 33.333).clamp(-8.0, 8.0)) });
                    } else {
                        dj::enviar(DjCmd::Empujar { p, d: (vueltas_s * 0.25).clamp(-0.3, 0.3) });
                    }
                }
                self.mix.platos[p].jog_ang = Some(a);
            }
        } else if self.mix.platos[p].jog_ang.take().is_some() {
            if self.mix.platos[p].vinilo {
                dj::enviar(DjCmd::Scratch { p, v: None });
            } else {
                dj::enviar(DjCmd::Empujar { p, d: 0.0 });
            }
        }
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }

    /// Fila del bucle: [‹ largo ›] · [Entrada Salida] · [« salto »], en grupos pegados que ocupan
    /// todo el ancho. Con un bucle puesto, el largo se enciende y abajo corre por dónde va.
    fn mix_bucle_fila(&mut self, ui: &mut Ui, p: usize) {
        let col = color_plato(p);
        Frame::new().fill(CAJA).stroke(Stroke::new(1.0, BORDE)).corner_radius(7).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                // anchos de base; todo se estira o se achica parejo para llenar la fila
                let base = 18.0 + 20.0 + 40.0 + 20.0 + 10.0 + 52.0 + 48.0 + 10.0 + 18.0 + 20.0 + 32.0 + 20.0;
                let f = ((ui.available_width() - 12.0) / base).clamp(0.55, 1.7);
                let h = 26.0;
                let tam = |w: f32| Vec2::new((w * f).floor(), h);
                let b = self.mix.platos[p].bucle_beats;
                let bucle = self.mix.platos[p].bucle;
                let on = bucle.is_some();
                // bucle automático
                icono_fila(ui, tam(18.0), 0, if on { col } else { Color32::from_gray(120) });
                if segmento(ui, tam(20.0), "‹", false, col, 0).on_hover_text("Bucle de la mitad").clicked() {
                    self.mix_bucle_largo(p, 0.5);
                }
                let r = segmento(ui, tam(40.0), &txt_beats(b), on, col, 1).on_hover_text("Bucle automático de estos tiempos (otra vez: salir)");
                if let Some((a, z)) = bucle {
                    // por dónde va dentro del bucle
                    let k = ((self.mix_pos(p) - a) / (z - a).max(1e-6)).clamp(0.0, 1.0) as f32;
                    let barra = Rect::from_min_size(Pos2::new(r.rect.left() + 3.0, r.rect.bottom() - 3.0), Vec2::new((r.rect.width() - 6.0) * k, 2.0));
                    ui.painter().rect_filled(barra, 1, letra_sobre(col).gamma_multiply(0.8));
                }
                if r.clicked() {
                    self.mix_bucle(p, b);
                }
                if segmento(ui, tam(20.0), "›", false, col, 2).on_hover_text("Bucle del doble").clicked() {
                    self.mix_bucle_largo(p, 2.0);
                }
                ui.add_space(9.0 * f);
                // bucle a mano
                let ent = self.mix.platos[p].entrada.is_some();
                if segmento(ui, tam(52.0), "Entrada", ent, col, 0).on_hover_text("Marca dónde empieza un bucle a mano").clicked() {
                    let pos = self.mix_pos(p);
                    self.mix.platos[p].entrada = Some(pos);
                }
                if segmento(ui, tam(48.0), "Salida", false, col, 2).on_hover_text("Cierra el bucle aquí y empieza a repetir (si ya hay uno: salir)").clicked() {
                    if on {
                        self.mix.platos[p].bucle = None;
                        dj::enviar(DjCmd::Bucle { p, b: None });
                    } else if let Some(a) = self.mix.platos[p].entrada.take() {
                        let z = self.mix_pos(p);
                        if z > a + 0.05 {
                            self.mix.platos[p].bucle = Some((a, z));
                            self.mix.platos[p].bucle_beats = ((z - a) / self.mix_beat(p)) as f32;
                            dj::enviar(DjCmd::Bucle { p, b: Some((a, z)) });
                        }
                    }
                }
                ui.add_space(9.0 * f);
                // salto: « y » saltan los tiempos del medio; tocar el número cambia el largo
                let s = if self.mix.platos[p].salto > 0.0 { self.mix.platos[p].salto } else { 4.0 };
                icono_fila(ui, tam(18.0), 1, Color32::from_gray(120));
                if segmento(ui, tam(20.0), "«", false, col, 0).on_hover_text(format!("Saltar {} atrás (el bucle salta también)", txt_beats(s as f32))).clicked() {
                    self.mix_saltar(p, -s);
                }
                let r = segmento(ui, tam(32.0), &txt_beats(s as f32), false, col, 1).on_hover_text("Tiempos del salto · clic: más · clic derecho: menos");
                let k = SALTOS.iter().position(|&x| x == s).unwrap_or(3);
                if r.clicked() {
                    self.mix.platos[p].salto = SALTOS[(k + 1) % SALTOS.len()];
                } else if r.secondary_clicked() {
                    self.mix.platos[p].salto = SALTOS[(k + SALTOS.len() - 1) % SALTOS.len()];
                }
                if segmento(ui, tam(20.0), "»", false, col, 2).on_hover_text(format!("Saltar {} adelante (el bucle salta también)", txt_beats(s as f32))).clicked() {
                    self.mix_saltar(p, s);
                }
            });
        });
    }

    /// EFECTOS: seis ranuras; clic = prender o apagar; arrastrar de lado = cantidad.
    fn mix_efectos(&mut self, ui: &mut Ui, p: usize) {
        let col = color_plato(p);
        seccion(ui, "EFECTOS", |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            // dos páginas de 5: la flechita del final cambia de página (con un punto si hay
            // efectos prendidos en la otra)
            let por_pagina = 5;
            let pagina = self.mix.platos[p].pagina_fx as usize;
            let n = por_pagina as f32;
            let w_flecha = 20.0;
            let w = ((ui.available_width() - w_flecha - 4.0 * n) / n).floor().max(38.0);
            for e in pagina * por_pagina..((pagina + 1) * por_pagina).min(dj::N_FX) {
                let on = self.mix.platos[p].k.fx[e];
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click_and_drag());
                mano(ui, &resp);
                let pa = ui.painter();
                pa.rect_filled(r, 5, if resp.hovered() { Color32::from_gray(36) } else { Color32::from_gray(26) });
                let cant = self.mix.platos[p].k.fx_cant[e];
                // barra de cantidad abajo
                let barra = Rect::from_min_size(Pos2::new(r.left() + 4.0, r.bottom() - 4.0), Vec2::new((r.width() - 8.0) * cant, 2.0));
                pa.rect_filled(barra, 1, if on { col } else { Color32::from_gray(70) });
                if on {
                    pa.rect_stroke(r, 5, Stroke::new(1.5, col), StrokeKind::Inside);
                }
                pa.text(r.center() - Vec2::new(0.0, 2.0), Align2::CENTER_CENTER, dj::EFECTOS[e], FontId::proportional(10.5), if on { Color32::WHITE } else { Color32::from_gray(170) });
                if resp.dragged() {
                    self.mix.platos[p].k.fx_cant[e] = (cant + resp.drag_delta().x / 120.0).clamp(0.0, 1.0);
                } else if resp.clicked() {
                    self.mix.platos[p].k.fx[e] = !on;
                }
                let ayuda = match e {
                    0 => "Eco a 3/4 de tiempo · clic: prender o apagar · arrastra de lado: cuánto se repite",
                    1 => "Flanger: sonido de avión que va y viene · clic: prender o apagar · arrastra de lado: cuánto",
                    2 => "Filtro que abre y cierra cada 4 tiempos · clic: prender o apagar · arrastra de lado: cuánto se mueve",
                    3 => "Corta el sonido al ritmo · clic: prender o apagar · arrastra de lado: más rápido (1/2, 1/4 o 1/8 de tiempo)",
                    4 => "Reverb: como en una sala grande · clic: prender o apagar · arrastra de lado: cuánto",
                    5 => "Crusher: sonido de consola vieja · clic: prender o apagar · arrastra de lado: cuánto",
                    6 => "Phaser: un remolino suave que gira cada 8 tiempos · clic: prender o apagar · arrastra de lado: cuánto",
                    7 => "Ping-pong: eco a medio tiempo que salta de izquierda a derecha · clic: prender o apagar · arrastra de lado: cuánto se repite",
                    8 => "Wah: el sonido «habla», sube y baja en cada tiempo · clic: prender o apagar · arrastra de lado: cuánto",
                    _ => "Ruido: barrido de ruido que sube en 8 tiempos, para las subidas antes de un drop · clic: prender o apagar · arrastra de lado: volumen",
                };
                resp.on_hover_text(ayuda);
            }
            let otra = 1 - pagina.min(1);
            let hay_otra = (otra * por_pagina..((otra + 1) * por_pagina).min(dj::N_FX)).any(|e| self.mix.platos[p].k.fx[e]);
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w_flecha, 24.0), Sense::click());
            mano(ui, &resp);
            let pa = ui.painter();
            pa.rect_filled(r, 5, if resp.hovered() { Color32::from_gray(40) } else { Color32::from_gray(26) });
            pa.text(r.center() - Vec2::new(0.0, 1.0), Align2::CENTER_CENTER, if pagina == 0 { "›" } else { "‹" }, FontId::proportional(14.0), Color32::from_gray(200));
            if hay_otra {
                pa.circle_filled(Pos2::new(r.center().x, r.bottom() - 4.0), 2.0, col);
            }
            if resp.on_hover_text(if pagina == 0 { "Más efectos: Phaser, Ping-pong, Wah y Ruido" } else { "Volver a Eco, Flanger, Filtro, Cortar y Reverb" }).clicked() {
                self.mix.platos[p].pagina_fx = otra as u8;
            }
        });
    }

    /// Tono fijo, Slip, Vinilo, Reversa, Freno y semitonos.
    fn mix_interruptores(&mut self, ui: &mut Ui, p: usize) {
        let col = color_plato(p);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            let w = ((ui.available_width() - 24.0) / 6.0).floor().max(46.0);
            let tam = Vec2::new(w, 22.0);
            let tf = self.mix.platos[p].k.tono_fijo;
            if boton_c(ui, "Tono fijo", tf, tam, Some(col)).on_hover_text("La canción no se vuelve aguda ni grave al cambiar la velocidad").clicked() {
                self.mix.platos[p].k.tono_fijo = !tf;
            }
            let sl = self.mix.platos[p].k.slip;
            if boton_c(ui, "Slip", sl, tam, Some(col)).on_hover_text("Bucles y scratch encima: al soltar, sigue donde habría ido").clicked() {
                self.mix.platos[p].k.slip = !sl;
            }
            let vi = self.mix.platos[p].vinilo;
            if boton_c(ui, "Vinilo", vi, tam, Some(col)).on_hover_text("Puesto: el giradiscos hace scratch · quitado: lo empuja para acomodar el tempo").clicked() {
                self.mix.platos[p].vinilo = !vi;
            }
            let rv = self.mix.platos[p].reversa;
            if boton_c(ui, "Reversa", rv, tam, Some(col)).clicked() {
                self.mix.platos[p].reversa = !rv;
                dj::enviar(DjCmd::Reversa { p, on: !rv });
            }
            if boton(ui, "Freno", false, tam).on_hover_text("Se detiene despacio, como un tocadiscos al apagarlo").clicked() {
                dj::enviar(DjCmd::Frenar { p });
            }
            let mut semi = self.mix.platos[p].k.semitonos;
            if ui.add_sized(tam, egui::DragValue::new(&mut semi).range(-12.0..=12.0).speed(0.05).fixed_decimals(0).prefix("Tono ")).on_hover_text("Sube o baja el tono en semitonos sin cambiar la velocidad").changed() {
                self.mix.platos[p].k.semitonos = semi.round();
            }
        });
    }

    /// Pads: 2 filas de 4 del grupo elegido (en el teléfono, con las pestañas de los grupos encima).
    fn mix_pads(&mut self, ui: &mut Ui, p: usize, ancho: f32, alto_pad: f32, pestanas: bool) {
        let col = color_plato(p);
        if pestanas {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                let w = ((ancho - 3.0 * 3.0) / 4.0).floor().max(36.0);
                for (modo, n, _) in GRUPOS {
                    let c = col;
                    let on = self.mix.platos[p].modo_pads == modo;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::click());
                    let pa = ui.painter();
                    pa.rect_filled(r, 4, if on { c } else { Color32::from_gray(24) });
                    pa.text(r.center(), Align2::CENTER_CENTER, n, FontId::proportional(9.5), if on { letra_sobre(c) } else { Color32::from_gray(170) });
                    if resp.clicked() {
                        self.mix_soltar_roll(p);
                        self.mix.platos[p].modo_pads = modo;
                    }
                }
            });
        }
        let modo = self.mix.platos[p].modo_pads;
        if modo == 3 && !self.mix.platos[p].partes {
            if let Some((_, av)) = &self.mix.platos[p].separando {
                let f = av.load(Ordering::Relaxed) as f32 / 1000.0;
                ui.add(egui::ProgressBar::new(f).fill(col.gamma_multiply(0.7)).text(format!("Separando voz, batería, bajo y lo demás… {:.0} %", f * 100.0)).desired_height(alto_pad));
            } else if boton(ui, "Separar en partes: voz, batería, bajo y lo demás", false, Vec2::new(ancho, alto_pad * 2.0 + 4.0)).clicked() {
                self.mix_separar(p);
            }
            return;
        }
        // scratch: 16 patrones en dos páginas de 8
        let mut alto_pad = alto_pad;
        if modo == 6 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                let w = ((ancho - 1.0) / 2.0).floor();
                for (k, n) in ["Patrones 1 a 8", "Patrones 9 a 16"].into_iter().enumerate() {
                    if segmento(ui, Vec2::new(w, 18.0), n, self.mix.platos[p].pagina_scratch == k as u8, col, k as u8 * 2).clicked() {
                        self.mix.platos[p].pagina_scratch = k as u8;
                    }
                }
            });
            alto_pad = (alto_pad - 11.0).max(24.0);
        }
        let st = dj::estado();
        let patron_sonando = st.patron[p].load(Ordering::Relaxed);
        let hay_arrastre = egui::DragAndDrop::has_payload_of_type::<CancionArrastrada>(ui.ctx());
        let pauta = st.pauta[p].load(Ordering::Relaxed);
        let slice = if modo == 10 { self.mix_slice_actual(p) } else { None };
        let w = ((ancho - 15.0) / 4.0).max(36.0);
        // la cuadrícula tiene 4 pautas: una fila de pads del doble de alto
        let (n_pads, alto_pad) = if modo == 5 { (4, alto_pad * 2.0 + 4.0) } else { (8, alto_pad) };
        egui::Grid::new(("pads_mix", p)).spacing(Vec2::splat(5.0)).show(ui, |ui| {
            for i in 0..n_pads {
                // (texto grande, texto chico, color del pad, encendido)
                let (txt, sub, color, on) = match modo {
                    0 => match self.mix.platos[p].cues[i] {
                        Some(s) => (format!("{}", i + 1), mmss(s).split('.').next().unwrap_or("").to_string(), col, true),
                        None => (format!("{}", i + 1), String::new(), col, false),
                    },
                    1 => {
                        let b = BEATS_BUCLE[i];
                        let on = self.mix.platos[p].bucle.is_some() && self.mix.platos[p].roll.is_none() && (self.mix.platos[p].bucle_beats - b).abs() < 1e-3;
                        (txt_beats(b), String::new(), col, on)
                    }
                    4 => (txt_beats(BEATS_REPETIR[i]), String::new(), col, self.mix.platos[p].roll.is_some_and(|(k, _)| k == i)),
                    5 => (format!("PAUTA {}", i + 1), String::new(), col, pauta == i as i32),
                    10 => {
                        let roll = self.mix.platos[p].roll;
                        let on = roll.is_some_and(|(k, _)| k == i) || (roll.is_none() && slice == Some(i));
                        (format!("{}", i + 1), String::new(), col, on)
                    }
                    6 => {
                        let n = self.mix.platos[p].pagina_scratch as usize * 8 + i;
                        (dj::PATRONES[n].0.to_string(), String::new(), col, patron_sonando == n as i32)
                    }
                    7 => {
                        let nombre = self.mix.nombres_sample.get(i).cloned().unwrap_or_default();
                        (nombre, format!("{}", i + 1), col, st.sample_sonando[i].load(Ordering::Relaxed))
                    }
                    _ => {
                        let m = self.mix.platos[p].k.mudo;
                        match i {
                            0..=3 => (dj::PARTES[i].to_string(), String::new(), col, !m[i]),
                            4 => ("Solo voz".into(), String::new(), col, m == [false, true, true, true]),
                            5 => ("Sin voz".into(), String::new(), col, m == [true, false, false, false]),
                            6 => ("Solo ritmo".into(), String::new(), col, m == [true, false, false, true]),
                            _ => ("Todo".into(), String::new(), col, m == [false; 4]),
                        }
                    }
                };
                let resp = pad(ui, Vec2::new(w, alto_pad), i, &txt, &sub, color, on);
                let ayuda = match modo {
                    0 => "Vacío: marca un cue aquí · con cue: salta ahí · clic derecho: borrarlo (sin saltar)",
                    1 => "Bucle de tantos tiempos desde el tiempo más cercano (otra vez: salir)",
                    4 => "Mantenlo apretado: repite un trozo de ese largo (efecto de tartamudeo); al soltar, la canción sigue donde habría ido",
                    5 => "Reordena los trozos de cada compás con esta pauta, al ritmo (otra vez: la canción suena normal)",
                    6 => "Hace este scratch al ritmo de la canción y después sigue donde habría ido",
                    7 => "Suena encima de la mezcla (otra vez: lo calla) · arrastra una canción aquí para ponerla en este pad",
                    10 => "Mantén apretado: repite este tiempo de los 8 donde va la canción; al soltar sigue donde habría ido",
                    _ => "Prende o apaga cada parte de la canción",
                };
                // solo el botón izquierdo aprieta los pads (el derecho borra cues y no hace sonar nada)
                let abajo = resp.is_pointer_button_down_on() && ui.input(|inp| inp.pointer.primary_down());
                // rolls: suenan mientras se mantiene apretado
                if modo == 4 {
                    if abajo && self.mix.platos[p].roll.is_none() {
                        self.mix_roll(p, i, BEATS_REPETIR[i]);
                    } else if !abajo && self.mix.platos[p].roll.is_some_and(|(k, _)| k == i) {
                        self.mix_soltar_roll(p);
                    }
                }
                // slicer: repite el tiempo mientras se mantiene
                if modo == 10 {
                    if abajo && self.mix.platos[p].roll.is_none() {
                        self.mix_slice(p, i);
                    } else if !abajo && self.mix.platos[p].roll.is_some_and(|(k, _)| k == i) {
                        self.mix_soltar_roll(p);
                    }
                }
                // sampler: soltar una canción encima la pone en ese pad
                if modo == 7 && hay_arrastre {
                    if resp.dnd_hover_payload::<CancionArrastrada>().is_some() {
                        self.mix.sobre_sample = Some(i);
                        ui.painter().rect_stroke(resp.rect.expand(1.5), 6, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
                    }
                    if let Some(c) = resp.dnd_release_payload::<CancionArrastrada>() {
                        self.mix_asignar_sample(i, c.ruta.clone(), c.nombre.clone());
                    }
                }
                // scratch, sampler y cuadrícula: al apretar (sin esperar a soltar)
                if abajo && ui.input(|inp| inp.pointer.primary_pressed()) {
                    match modo {
                        6 => {
                            let n = self.mix.platos[p].pagina_scratch * 8 + i as u8;
                            dj::enviar(DjCmd::Patron { p, n });
                        }
                        7 => dj::enviar(DjCmd::Sample(i)),
                        5 => dj::enviar(DjCmd::Pauta { p, n: if pauta == i as i32 { None } else { Some(i as u8) } }),
                        _ => {}
                    }
                }
                let resp = resp.on_hover_text(ayuda);
                if resp.secondary_clicked() && modo == 0 {
                    self.mix.platos[p].cues[i] = None;
                }
                // cues, bucles y partes también al apretar: al soltar se atrasaban y, si el dedo
                // quedaba un rato apretado o se corría un poco, el toque no contaba
                if abajo && ui.input(|inp| inp.pointer.primary_pressed()) {
                    match modo {
                        0 => self.mix_cue_pad(p, i),
                        1 => self.mix_bucle(p, BEATS_BUCLE[i]),
                        2 | 4..=10 => {}
                        _ => {
                            let m = &mut self.mix.platos[p].k.mudo;
                            match i {
                                0..=3 => m[i] = !m[i],
                                4 => *m = [false, true, true, true],
                                5 => *m = [true, false, false, false],
                                6 => *m = [true, false, false, true],
                                _ => *m = [false; 4],
                            }
                        }
                    }
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
    }

    /// Mezclador del medio: perillas de A y B frente a frente con el nombre al medio, volúmenes con
    /// vúmetros, pre-escucha y crossfader.
    fn mix_mezclador(&mut self, ui: &mut Ui, movil: bool, alto: f32) {
        Frame::new().fill(FONDO).stroke(Stroke::new(1.0, BORDE)).corner_radius(8).inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.set_width(ui.available_width().max(10.0));
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 1.0);
            let filas: [(&str, usize); 5] = [("GANANCIA", 9), ("AGUDOS", 2), ("MEDIOS", 1), ("GRAVES", 0), ("FILTRO", 8)];
            if !movil {
                self.mix_perillas_pc(ui, &filas, alto);
            }
            for (nombre, b) in filas.into_iter().filter(|_| movil) {
                ui.horizontal(|ui| {
                    let w = ui.available_width();
                    for p in 0..2 {
                        if p == 1 {
                            let (r, _) = ui.allocate_exact_size(Vec2::new((w - 2.0 * 42.0 - 8.0).max(20.0), 42.0), Sense::hover());
                            ui.painter().text(r.center() - Vec2::new(0.0, 4.0), Align2::CENTER_CENTER, nombre, FontId::proportional(9.5), Color32::from_gray(125));
                        }
                        let col = color_plato(p);
                        let k = &mut self.mix.platos[p].k;
                        let r = match b {
                            9 => perilla(ui, &mut k.gain, 0.0, 2.0, 1.0, col, false, |v| format!("{:+.0} dB", 20.0 * v.max(1e-3).log10())),
                            8 => {
                                let r = perilla(ui, &mut k.filtro, -1.0, 1.0, 0.0, col, false, |v| if v.abs() < 0.03 { "—".into() } else if v < 0.0 { "GRAVES".into() } else { "AGUDOS".into() });
                                if k.filtro.abs() < 0.03 {
                                    k.filtro = 0.0;
                                }
                                r
                            }
                            _ => {
                                let apagada = k.corte[b];
                                let r = perilla(ui, &mut k.eq[b], -26.0, 6.0, 0.0, col, apagada, |v| format!("{:+.0}", v));
                                if r.secondary_clicked() {
                                    k.corte[b] = !apagada;
                                }
                                r
                            }
                        };
                        r.on_hover_text(if b < 3 { "Arrastra para ajustar · doble clic: normal · clic derecho: corte (quita la banda)" } else { "Arrastra para ajustar · doble clic: normal" });
                    }
                });
            }
            ui.add_space(4.0);
            // volúmenes, con los vúmetros al medio (en PC van junto a las perillas)
            let alto_f = 92.0;
            if movil { ui.horizontal(|ui| {
                let w = ui.available_width();
                let fader = |this: &mut Self, ui: &mut Ui, p: usize| {
                    let col = color_plato(p);
                    let k = &mut this.mix.platos[p].k;
                    let mut v = k.vol;
                    fader_v(ui, &mut v, 0.0, 1.0, 0.5, Vec2::new(34.0, alto_f), false, col).on_hover_text(format!("Volumen del plato: {:.0} % · 50 % = la canción como viene, 100 % = el doble · doble clic: 50 %", v * 100.0));
                    k.vol = v;
                };
                ui.add_space(((w - 2.0 * 34.0 - 2.0 * 8.0 - 3.0 * 4.0) * 0.5 - 20.0).max(0.0));
                fader(self, ui, 0);
                ui.add_space(8.0);
                meter(ui, Vec2::new(7.0, alto_f), self.mix.niveles[0]);
                meter(ui, Vec2::new(7.0, alto_f), self.mix.niveles[1]);
                ui.add_space(8.0);
                fader(self, ui, 1);
            }); }
            ui.add_space(5.0);
            // crossfader
            {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click_and_drag());
                mano(ui, &resp);
                let pa = ui.painter();
                let riel = Rect::from_center_size(r.center(), Vec2::new(r.width() - 28.0, 4.0));
                pa.rect_filled(riel, 2, Color32::from_gray(8));
                let ancho = riel.width() - 20.0;
                if resp.dragged() {
                    self.mix.cruce_anim = None;
                    self.mix.mezcla.cruce = (self.mix.mezcla.cruce + resp.drag_delta().x / (ancho * 0.5)).clamp(-1.0, 1.0);
                }
                if resp.double_clicked() {
                    self.mix.mezcla.cruce = 0.0;
                }
                let x = r.center().x + self.mix.mezcla.cruce * ancho * 0.5;
                // el riel se pinta del lado del plato que manda
                if self.mix.mezcla.cruce.abs() > 0.01 {
                    let colr = if self.mix.mezcla.cruce < 0.0 { ROJO } else { CIAN };
                    pa.rect_filled(Rect::from_x_y_ranges(x.min(r.center().x)..=x.max(r.center().x), riel.y_range()), 2, colr.gamma_multiply(0.8));
                }
                pa.text(Pos2::new(r.left() + 3.0, r.center().y), Align2::LEFT_CENTER, "A", FontId::proportional(11.0), ROJO);
                pa.text(Pos2::new(r.right() - 3.0, r.center().y), Align2::RIGHT_CENTER, "B", FontId::proportional(11.0), CIAN);
                let tapa = Rect::from_center_size(Pos2::new(x, r.center().y), Vec2::new(16.0, 26.0));
                pa.rect_filled(tapa, 3, Color32::from_gray(if resp.dragged() || resp.hovered() { 235 } else { 190 }));
                pa.vline(x, (tapa.top() + 4.0)..=(tapa.bottom() - 4.0), Stroke::new(1.5, Color32::from_gray(25)));
                resp.on_hover_text("Crossfader · doble clic: al medio");
            }
            // debajo del crossfader, la transición (es la que lo mueve sola); después la curva y los audífonos
            ui.add_space(3.0);
            self.mix_transicion_ui(ui, Vec2::new(ui.available_width(), 34.0));
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let w = ui.available_width();
                let corte = self.mix.mezcla.curva == 1;
                if boton(ui, if corte { "CURVA: CORTE" } else { "CURVA: SUAVE" }, false, Vec2::new((w - 4.0) * 0.4, 24.0))
                    .on_hover_text("Cómo pasa el crossfader de un plato al otro (clic para cambiar):\n· Suave: para mezclar; en el medio suenan las dos canciones enteras.\n· Corte: para scratch; la canción entra entera apenas mueves el crossfader.")
                    .clicked()
                {
                    self.mix.mezcla.curva = if corte { 0 } else { 1 };
                }
                self.mix_audifonos(ui, Vec2::new(ui.available_width(), 24.0));
            });
        });
    }

    /// Menú de la transición (la flechita del botón): todos los tipos a la vista y cuánto dura.
    fn mix_menu_transicion(&mut self, ui: &mut Ui) {
        ui.set_width(340.0);
        ui.label(RichText::new("TIPO DE TRANSICIÓN").size(9.5).color(Color32::from_gray(130)));
        ui.add_space(2.0);
        for (i, (n, ayuda)) in ESTILOS.iter().enumerate() {
            let on = self.mix.trans_estilo as usize == i;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
            mano(ui, &resp);
            let pa = ui.painter();
            if on || resp.hovered() {
                pa.rect_filled(r, 5, Color32::from_gray(if on { 48 } else { 34 }));
            }
            // bolita de elegido
            let c = Pos2::new(r.left() + 11.0, r.center().y);
            pa.circle_stroke(c, 5.0, Stroke::new(1.2, Color32::from_gray(if on { 230 } else { 90 })));
            if on {
                pa.circle_filled(c, 2.6, Color32::from_gray(235));
            }
            pa.text(Pos2::new(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, *n, FontId::proportional(12.5), if on { Color32::WHITE } else { Color32::from_gray(200) });
            if resp.on_hover_text(*ayuda).clicked() {
                self.mix.trans_estilo = i as u8;
            }
        }
        ui.add_space(4.0);
        let est = self.mix.trans_estilo as usize % ESTILOS.len();
        ui.label(RichText::new(ESTILOS[est].1).size(10.5).color(Color32::from_gray(150)));
        ui.separator();
        if est == 10 {
            ui.label(RichText::new("«Corte» entra justo al empezar el compás: no tiene largo.").size(10.5).color(Color32::from_gray(130)));
            return;
        }
        ui.label(RichText::new("CUÁNTO DURA").size(9.5).color(Color32::from_gray(130)));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let largos = [4.0f32, 8.0, 16.0, 32.0];
            for (i, l) in largos.iter().enumerate() {
                let lado = if i == 0 { 0 } else if i == largos.len() - 1 { 2 } else { 1 };
                let on = (self.mix.trans_largo - l).abs() < 0.1;
                let txt = if *l == 4.0 { "1 compás".to_string() } else { format!("{} compases", l / 4.0) };
                if segmento(ui, Vec2::new(78.0, 24.0), &txt, on, Color32::from_gray(225), lado).on_hover_text(format!("{l} tiempos")).clicked() {
                    self.mix.trans_largo = *l;
                }
            }
        });
        if matches!(est, 2 | 3) && self.mix.trans_largo > 16.0 {
            ui.label(RichText::new("Con eco dura como mucho 4 compases.").size(10.5).color(Color32::from_gray(120)));
        }
    }

    /// Audífonos, al lado de la curva. Apagados: un botón que, al tocarlo, divide la salida
    /// (parlantes por la izquierda, audífonos por la derecha), manda a los audífonos el plato que
    /// no suena y abre su panel. Encendidos: un botón por plato para elegir qué escuchas y «···»
    /// con el resto.
    fn mix_audifonos(&mut self, ui: &mut Ui, tam: Vec2) {
        if !self.mix.mezcla.dividir {
            let (r, resp) = ui.allocate_exact_size(tam, Sense::click());
            mano(ui, &resp);
            let pa = ui.painter();
            pa.rect_filled(r, 5, Color32::from_gray(if resp.hovered() { 40 } else { 27 }));
            let ancho_txt = pa.layout_no_wrap("AUDÍFONOS".into(), FontId::proportional(10.5), Color32::WHITE).size().x;
            let x = r.center().x - (ancho_txt + 18.0) * 0.5;
            icono_audifonos(pa, Pos2::new(x + 6.0, r.center().y), 6.0, Color32::from_gray(200));
            pa.text(Pos2::new(x + 18.0, r.center().y), Align2::LEFT_CENTER, "AUDÍFONOS", FontId::proportional(10.5), Color32::from_gray(200));
            if resp.on_hover_text("Escucha la próxima canción por audífonos antes de que suene en los parlantes: divide la salida en dos (necesitas un cable en Y)").clicked() {
                self.mix.mezcla.dividir = true;
                if !self.mix.platos.iter().any(|d| d.k.pfl) {
                    // a los audífonos, el plato que no está sonando (la próxima canción)
                    let p = match (self.mix_sonando(0), self.mix_sonando(1)) {
                        (true, false) => 1,
                        (false, true) => 0,
                        // ninguno o los dos: el que está del otro lado del crossfader
                        _ => if self.mix.mezcla.cruce <= 0.0 { 1 } else { 0 },
                    };
                    self.mix.platos[p].k.pfl = true;
                }
                self.mix.abrir_audifonos = true;
            }
            return;
        }
        ui.spacing_mut().item_spacing.x = 3.0;
        let w_mas = 24.0;
        let w_p = ((tam.x - w_mas - 6.0) / 2.0).max(20.0);
        for p in 0..2 {
            let on = self.mix.platos[p].k.pfl;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w_p, tam.y), Sense::click());
            mano(ui, &resp);
            let col = color_plato(p);
            let pa = ui.painter();
            let fondo = if on { col } else if resp.hovered() { Color32::from_gray(40) } else { Color32::from_gray(27) };
            pa.rect_filled(r, 5, fondo);
            if !on {
                pa.rect_stroke(r, 5, Stroke::new(1.0, col.gamma_multiply(0.55)), StrokeKind::Inside);
            }
            let letra = if on { letra_sobre(col) } else { Color32::from_gray(200) };
            icono_audifonos(pa, Pos2::new(r.center().x - 6.0, r.center().y), 5.5, letra);
            pa.text(Pos2::new(r.center().x + 6.0, r.center().y), Align2::LEFT_CENTER, if p == 0 { "A" } else { "B" }, FontId::proportional(11.5), letra);
            let ayuda = if on { format!("Estás escuchando el plato {} por los audífonos · clic: dejar de escucharlo", if p == 0 { "A" } else { "B" }) } else { format!("Escuchar el plato {} por los audífonos", if p == 0 { "A" } else { "B" }) };
            if resp.on_hover_text(ayuda).clicked() {
                self.mix.platos[p].k.pfl = !on;
            }
        }
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w_mas, tam.y), Sense::click());
        mano(ui, &resp);
        let abierto = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
        let pa = ui.painter();
        pa.rect_filled(r, 5, Color32::from_gray(if resp.hovered() || abierto { 52 } else { 32 }));
        for dx in [-5.0, 0.0, 5.0] {
            pa.circle_filled(r.center() + Vec2::new(dx, 0.0), 1.6, Color32::from_gray(220));
        }
        if self.mix.abrir_audifonos {
            self.mix.abrir_audifonos = false;
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
        }
        let resp = resp.on_hover_text("Audífonos: cuánto del master escuchas, el volumen, o apagarlos");
        egui::Popup::menu(&resp).show(|ui| self.mix_menu_audifonos(ui));
    }

    /// Panel de los audífonos: cómo va el cable, qué plato escuchas, la mezcla y el volumen.
    fn mix_menu_audifonos(&mut self, ui: &mut Ui) {
        ui.set_width(290.0);
        ui.label(RichText::new("AUDÍFONOS").size(9.5).color(Color32::from_gray(130)));
        ui.add_space(2.0);
        // dibujo: la salida se divide en dos con un cable en Y
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 66.0), Sense::hover());
        let pa = ui.painter();
        pa.rect_filled(r, 6, Color32::from_gray(20));
        let jack = Pos2::new(r.left() + 40.0, r.center().y);
        pa.rect_filled(Rect::from_center_size(jack - Vec2::new(14.0, 0.0), Vec2::new(26.0, 18.0)), 3, Color32::from_gray(60));
        pa.text(jack - Vec2::new(14.0, 0.0), Align2::CENTER_CENTER, "PC", FontId::proportional(9.5), Color32::from_gray(220));
        let partir = jack + Vec2::new(22.0, 0.0);
        pa.line_segment([jack, partir], Stroke::new(2.0, Color32::from_gray(150)));
        let arriba = Pos2::new(r.left() + 118.0, r.top() + 18.0);
        let abajo = Pos2::new(r.left() + 118.0, r.bottom() - 18.0);
        for (dest, col) in [(arriba, Color32::from_gray(200)), (abajo, Color32::from_gray(200))] {
            let pts: Vec<Pos2> = (0..=12).map(|i| {
                let t = i as f32 / 12.0;
                let e = t * t * (3.0 - 2.0 * t);
                Pos2::new(partir.x + (dest.x - partir.x) * t, partir.y + (dest.y - partir.y) * e)
            }).collect();
            pa.add(egui::Shape::line(pts, Stroke::new(2.0, col.gamma_multiply(0.7))));
        }
        // parlante arriba, audífonos abajo
        let pc = arriba + Vec2::new(12.0, 0.0);
        pa.rect_filled(Rect::from_center_size(pc + Vec2::new(-3.0, 0.0), Vec2::new(5.0, 7.0)), 1, Color32::from_gray(220));
        pa.add(egui::Shape::convex_polygon(vec![pc + Vec2::new(-1.0, -3.5), pc + Vec2::new(5.0, -7.0), pc + Vec2::new(5.0, 7.0), pc + Vec2::new(-1.0, 3.5)], Color32::from_gray(220), Stroke::NONE));
        pa.text(arriba + Vec2::new(26.0, 0.0), Align2::LEFT_CENTER, "Parlantes · lado izquierdo (L)", FontId::proportional(11.0), Color32::from_gray(210));
        icono_audifonos(pa, abajo + Vec2::new(12.0, 0.0), 6.5, Color32::from_gray(220));
        pa.text(abajo + Vec2::new(26.0, 0.0), Align2::LEFT_CENTER, "Audífonos · lado derecho (R)", FontId::proportional(11.0), Color32::from_gray(210));
        ui.label(RichText::new("Conecta un cable en Y (divisor) a la salida de audio. El público oye la mezcla y tú, la próxima canción.").size(10.5).color(Color32::from_gray(150)));
        ui.add_space(4.0);
        ui.label(RichText::new("QUÉ ESCUCHAS").size(9.5).color(Color32::from_gray(130)));
        ui.horizontal(|ui| {
            for p in 0..2 {
                let on = self.mix.platos[p].k.pfl;
                if boton_c(ui, &format!("Plato {}", if p == 0 { "A" } else { "B" }), on, Vec2::new(90.0, 24.0), Some(color_plato(p))).clicked() {
                    self.mix.platos[p].k.pfl = !on;
                }
            }
        });
        ui.add_space(4.0);
        egui::Grid::new("mix_aud_grid").num_columns(2).spacing(Vec2::new(8.0, 4.0)).show(ui, |ui| {
            ui.label(RichText::new("Mezcla").size(11.0).color(Color32::from_gray(170)));
            let mut cm = self.mix.mezcla.cue_mix;
            ui.add(egui::Slider::new(&mut cm, 0.0..=1.0).show_value(false)).on_hover_text("Izquierda: solo el plato elegido · derecha: lo mismo que suena en los parlantes");
            self.mix.mezcla.cue_mix = cm;
            ui.end_row();
            ui.label("");
            ui.label(RichText::new(format!("Plato {:.0} %  ·  master {:.0} %", (1.0 - cm) * 100.0, cm * 100.0)).size(10.0).color(Color32::from_gray(130)));
            ui.end_row();
            ui.label(RichText::new("Volumen").size(11.0).color(Color32::from_gray(170)));
            let mut au = self.mix.mezcla.audifonos;
            ui.add(egui::Slider::new(&mut au, 0.0..=1.5).custom_formatter(|v, _| format!("{:.0} %", v / 0.8 * 100.0))).on_hover_text("Volumen de los audífonos");
            self.mix.mezcla.audifonos = au;
            ui.end_row();
        });
        ui.add_space(6.0);
        if ui.button("Apagar audífonos").on_hover_text("La mezcla vuelve a sonar por los dos lados").clicked() {
            self.mix.mezcla.dividir = false;
            for p in 0..2 {
                self.mix.platos[p].k.pfl = false;
            }
            ui.close();
        }
    }

    /// PC: perillas de A en columna, volúmenes con vúmetros al medio y perillas de B en columna,
    /// todo del alto que quede libre para que el mezclador entre entero sin desplazarse.
    fn mix_perillas_pc(&mut self, ui: &mut Ui, filas: &[(&str, usize); 5], alto: f32) {
        let fijo = 14.0 + 4.0 + 5.0 + 30.0 + 3.0 + 34.0 + 3.0 + 24.0 + 8.0;
        let k = ((alto - fijo) / 5.0 - 1.0).clamp(28.0, 42.0);
        let alto_col = 5.0 * (k + 1.0) - 1.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 1.0);
            let w = ui.available_width();
            ui.add_space(((w - 2.0 * k - 2.0 * 30.0 - 2.0 * 7.0 - 5.0 * 4.0 - 6.0) * 0.5).max(0.0));
            let perillas = |this: &mut Self, ui: &mut Ui, p: usize| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let col = color_plato(p);
                    for &(nombre, b) in filas {
                        let corto = match b { 9 => "GAN", 2 => "AGU", 1 => "MED", 0 => "GRA", _ => "FILTRO" };
                        let k_ = &mut this.mix.platos[p].k;
                        let r = match b {
                            9 => perilla_t(ui, k, Some(corto), &mut k_.gain, 0.0, 2.0, 1.0, col, false, |v| format!("{:+.0} dB", 20.0 * v.max(1e-3).log10())),
                            8 => {
                                let r = perilla_t(ui, k, Some(corto), &mut k_.filtro, -1.0, 1.0, 0.0, col, false, |v| if v.abs() < 0.03 { "—".into() } else if v < 0.0 { "GRAVES".into() } else { "AGUDOS".into() });
                                if k_.filtro.abs() < 0.03 {
                                    k_.filtro = 0.0;
                                }
                                r
                            }
                            _ => {
                                let apagada = k_.corte[b];
                                let r = perilla_t(ui, k, Some(corto), &mut k_.eq[b], -26.0, 6.0, 0.0, col, apagada, |v| format!("{:+.0}", v));
                                if r.secondary_clicked() {
                                    k_.corte[b] = !apagada;
                                }
                                r
                            }
                        };
                        r.on_hover_text(format!("{nombre} · {}", if b < 3 { "arrastra para ajustar · doble clic: normal · clic derecho: corte (quita la banda)" } else { "arrastra para ajustar · doble clic: normal" }));
                    }
                });
            };
            let fader = |this: &mut Self, ui: &mut Ui, p: usize| {
                let col = color_plato(p);
                let k_ = &mut this.mix.platos[p].k;
                let mut v = k_.vol;
                fader_v(ui, &mut v, 0.0, 1.0, 0.5, Vec2::new(30.0, alto_col), false, col).on_hover_text(format!("Volumen del plato: {:.0} % · 50 % = la canción como viene, 100 % = el doble · doble clic: 50 %", v * 100.0));
                k_.vol = v;
            };
            perillas(self, ui, 0);
            ui.add_space(2.0);
            fader(self, ui, 0);
            meter(ui, Vec2::new(7.0, alto_col), self.mix.niveles[0]);
            meter(ui, Vec2::new(7.0, alto_col), self.mix.niveles[1]);
            fader(self, ui, 1);
            ui.add_space(2.0);
            perillas(self, ui, 1);
        });
    }

    /// Navegador: carpetas · canciones en columnas · cola de AutoMix.
    fn mix_navegador(&mut self, ui: &mut Ui, zona: Rect, movil: bool) {
        #[cfg(target_os = "android")]
        if !self.mix.permiso {
            self.mix.permiso = true;
            audio::pedir_permisos(&["android.permission.READ_MEDIA_AUDIO", "android.permission.READ_EXTERNAL_STORAGE"]);
        }
        let _ = &self.mix.permiso;
        ui.painter().rect_filled(zona, 8, FONDO);
        ui.painter().rect_stroke(zona, 8, Stroke::new(1.0, BORDE), StrokeKind::Inside);
        let z = zona.shrink(5.0);
        let w_arbol = if movil { 0.0 } else { 190.0 };
        let w_cola = if movil { 0.0 } else { 250.0 };
        let r_arbol = Rect::from_min_size(z.min, Vec2::new(w_arbol, z.height()));
        let r_lista = Rect::from_min_max(Pos2::new(z.left() + w_arbol + if movil { 0.0 } else { 6.0 }, z.top()), Pos2::new(z.right() - w_cola - if movil { 0.0 } else { 6.0 }, z.bottom()));
        let r_cola = Rect::from_min_max(Pos2::new(z.right() - w_cola, z.top()), z.max);
        self.mix.zona_cola = if movil { None } else { Some(r_cola.expand(3.0)) };
        if !movil {
            ui.scope_builder(egui::UiBuilder::new().max_rect(r_arbol), |ui| self.mix_arbol(ui));
            ui.painter().vline(r_arbol.right() + 3.0, z.y_range(), Stroke::new(1.0, BORDE));
            ui.painter().vline(r_cola.left() - 3.0, z.y_range(), Stroke::new(1.0, BORDE));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r_cola), |ui| self.mix_cola(ui));
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(r_lista), |ui| {
            if movil {
                ui.horizontal(|ui| {
                    for (i, n) in ["Canciones", "Cola de AutoMix"].into_iter().enumerate() {
                        if boton(ui, n, self.mix.pestana == i as u8, Vec2::new(120.0, 24.0)).clicked() {
                            self.mix.pestana = i as u8;
                        }
                    }
                });
                if self.mix.pestana == 1 {
                    self.mix_cola(ui);
                    return;
                }
            }
            self.mix_lista(ui, movil);
        });
    }

    /// Lugares y carpetas favoritas (columna de la izquierda).
    fn mix_arbol(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("CARPETAS").size(9.5).color(Color32::from_gray(120)));
        let raices = self.browser_roots();
        egui::ScrollArea::vertical().id_salt("mix_arbol").auto_shrink([false, false]).max_height(ui.available_height() - 30.0).show(ui, |ui| {
            for (n, ruta) in raices {
                let activa = self.mix.carpeta.as_ref().is_some_and(|c| c.starts_with(&ruta));
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
                let pa = ui.painter();
                if activa {
                    pa.rect_filled(r, 4, Color32::from_gray(32));
                    pa.vline(r.left() + 1.0, r.y_range().shrink(5.0), Stroke::new(2.0, Color32::from_gray(225)));
                } else if resp.hovered() {
                    pa.rect_filled(r, 4, Color32::from_gray(24));
                }
                icono_carpeta(pa, r.left_center() + Vec2::new(16.0, 0.0));
                pa.text(r.left_center() + Vec2::new(30.0, 0.0), Align2::LEFT_CENTER, &n, FontId::proportional(12.0), if activa { Color32::WHITE } else { Color32::from_gray(180) });
                if resp.clicked() {
                    self.mix.carpeta = Some(ruta.clone());
                    self.mix.lista = None;
                    self.mix.buscar.clear();
                }
                // las carpetas que agregaste se pueden quitar de la lista (no se borra nada del disco)
                let s = ruta.to_string_lossy().to_string();
                if self.settings.fav_dirs.contains(&s) {
                    resp.on_hover_text("Clic derecho: quitarla de la lista").context_menu(|ui| {
                        if ui.button("Quitar de la lista").clicked() {
                            self.settings.fav_dirs.retain(|x| *x != s);
                            self.save_settings();
                            ui.close();
                        }
                    });
                }
            }
        });
        #[cfg(not(target_os = "android"))]
        if boton(ui, "Otra carpeta…", false, Vec2::new(ui.available_width(), 24.0)).on_hover_text("Elige una carpeta con canciones: queda guardada en esta lista").clicked() {
            if let Some(d) = rfd::FileDialog::new().set_title("Carpeta con canciones").pick_folder() {
                let s = d.to_string_lossy().to_string();
                if !self.settings.fav_dirs.contains(&s) {
                    self.settings.fav_dirs.push(s);
                    self.save_settings();
                }
                self.mix.carpeta = Some(d);
                self.mix.lista = None;
            }
        }
    }

    /// Canciones de la carpeta en columnas: Título · Artista · BPM · Tono · Duración.
    /// Sin carpeta elegida queda vacía (en el teléfono, que no tiene la columna de carpetas,
    /// muestra los lugares). Arriba, el buscador busca también en las subcarpetas.
    fn mix_lista(&mut self, ui: &mut Ui, movil: bool) {
        let Some(d) = self.mix.carpeta.clone() else {
            self.mix.visibles.clear();
            if movil {
                ui.label(RichText::new("Elige una carpeta").size(12.0).color(DIM));
                let raices = self.browser_roots();
                egui::ScrollArea::vertical().id_salt("mix_lugares").auto_shrink([false, false]).show(ui, |ui| {
                    for (n, ruta) in raices {
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 3, Color32::from_gray(30));
                        }
                        icono_carpeta(ui.painter(), r.left_center() + Vec2::new(16.0, 0.0));
                        ui.painter().text(r.left_center() + Vec2::new(32.0, 0.0), Align2::LEFT_CENTER, format!("{}  ›", nombre_limpio(&n)), FontId::proportional(12.5), Color32::from_gray(205));
                        if resp.clicked() {
                            self.mix.carpeta = Some(ruta);
                            self.mix.lista = None;
                        }
                    }
                });
            } else {
                let r = ui.available_rect_before_wrap();
                let c = r.center();
                icono_carpeta(ui.painter(), c - Vec2::new(0.0, 18.0));
                ui.painter().text(c + Vec2::new(0.0, 6.0), Align2::CENTER_TOP, "Elige una carpeta a la izquierda", FontId::proportional(13.0), Color32::from_gray(150));
                ui.painter().text(c + Vec2::new(0.0, 26.0), Align2::CENTER_TOP, "y aquí aparecen sus canciones", FontId::proportional(11.0), Color32::from_gray(95));
            }
            return;
        };
        // las canciones de esta carpeta (se leen una vez)
        if self.mix.lista.as_ref().is_none_or(|(p, _)| *p != d) {
            let mut v: Vec<(String, PathBuf, bool)> = std::fs::read_dir(&d)
                .map(|it| {
                    it.flatten()
                        .filter_map(|e| {
                            let p = e.path();
                            let n = e.file_name().to_string_lossy().to_string();
                            if n.starts_with('.') {
                                None
                            } else if p.is_dir() {
                                Some((n, p, true))
                            } else if media::is_audio(&p) {
                                Some((n, p, false))
                            } else {
                                None
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            v.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.to_lowercase().cmp(&b.0.to_lowercase())));
            // las canciones que todavía no se conocen se analizan en segundo plano
            let canciones: Vec<PathBuf> = v.iter().filter(|x| !x.2).map(|x| x.1.clone()).collect();
            self.mix_analizar_carpeta(&d, canciones);
            self.mix.lista = Some((d.clone(), v));
            self.mix.todas_sub = None;
        }
        let todas = self.mix.lista.as_ref().map(|(_, v)| v.clone()).unwrap_or_default();
        let n_canciones = todas.iter().filter(|x| !x.2).count();
        // arriba: volver, dónde estás y el buscador
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if boton(ui, "‹", false, Vec2::new(26.0, 28.0)).on_hover_text("Subir una carpeta").clicked() {
                let raiz = self.browser_roots().iter().any(|(_, p)| *p == d);
                self.mix.carpeta = if raiz { None } else { d.parent().map(|p| p.to_path_buf()) };
                self.mix.lista = None;
                self.mix.buscar.clear();
            }
            let nombre = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| d.display().to_string());
            let w_buscar = if movil { (ui.available_width() * 0.5).max(130.0) } else { (ui.available_width() * 0.42).clamp(220.0, 380.0) };
            ui.allocate_ui_with_layout(Vec2::new((ui.available_width() - w_buscar - 6.0).max(40.0), 28.0), Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(nombre).size(12.5).strong().color(Color32::from_gray(230))).truncate());
                if !movil {
                    let txt = match self.mix_analisis_avance() {
                        Some((h, t)) => format!("Analizando {h}/{t}"),
                        None => format!("{n_canciones} canciones"),
                    };
                    ui.label(RichText::new(txt).size(10.5).color(DIM))
                        .on_hover_text("El BPM y el tono de las canciones de esta carpeta se calculan solos y quedan guardados");
                }
            });
            self.mix_buscador(ui, Vec2::new(w_buscar, 28.0), movil);
        });
        ui.add_space(3.0);
        // qué se ve: con búsqueda, lo de esta carpeta y lo de sus subcarpetas que coincida
        let palabras: Vec<String> = sin_tildes(&self.mix.buscar).split_whitespace().map(|w| w.to_string()).collect();
        let coincide = |n: &str| {
            let n = sin_tildes(n);
            palabras.iter().all(|w| n.contains(w.as_str()))
        };
        let filas: Vec<(String, PathBuf, bool)> = if palabras.is_empty() {
            todas
        } else {
            if self.mix.todas_sub.as_ref().is_none_or(|(p, _)| *p != d) {
                self.mix.todas_sub = Some((d.clone(), canciones_dentro(&d)));
            }
            let mut v: Vec<(String, PathBuf, bool)> = todas.into_iter().filter(|(n, _, dir)| *dir && coincide(n)).collect();
            if let Some((_, sub)) = &self.mix.todas_sub {
                v.extend(sub.iter().filter(|(n, _)| coincide(n)).map(|(n, p)| (n.clone(), p.clone(), false)));
            }
            v
        };
        self.mix.visibles = filas.iter().filter(|x| !x.2).map(|x| x.1.clone()).collect();
        // columnas
        let ancho = ui.available_width();
        let cols: Vec<(&str, f32)> = if movil {
            vec![("TÍTULO", 0.78), ("BPM", 0.22)]
        } else {
            vec![("TÍTULO", 0.40), ("ARTISTA", 0.27), ("BPM", 0.09), ("TONO", 0.13), ("DURACIÓN", 0.11)]
        };
        let xs: Vec<f32> = cols.iter().scan(0.0, |acc, (_, f)| {
            let x = *acc;
            *acc += f * ancho;
            Some(x)
        }).collect();
        {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ancho, 18.0), Sense::hover());
            ui.painter().rect_filled(r, 3, Color32::from_gray(22));
            for (i, (n, _)) in cols.iter().enumerate() {
                ui.painter().text(Pos2::new(r.left() + xs[i] + 6.0, r.center().y), Align2::LEFT_CENTER, *n, FontId::proportional(9.5), Color32::from_gray(120));
            }
        }
        if filas.is_empty() {
            ui.add_space(14.0);
            ui.vertical_centered(|ui| {
                let t = if palabras.is_empty() { "No hay canciones en esta carpeta".to_string() } else { format!("Nada con «{}» en esta carpeta ni en sus subcarpetas", self.mix.buscar.trim()) };
                ui.label(RichText::new(t).size(12.0).color(Color32::from_gray(120)));
            });
            return;
        }
        egui::ScrollArea::vertical().id_salt("mix_lista").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut k = 0;
            for (n, ruta, dir) in filas {
                k += 1;
                // en la PC las canciones se arrastran a un plato; en el teléfono arrastrar es desplazar la lista
                let sentido = if dir || movil { Sense::click() } else { Sense::click_and_drag() };
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ancho, if movil { 30.0 } else { 24.0 }), sentido);
                let cargado: Option<usize> = (0..2).find(|&p| self.mix.platos[p].pista.as_ref().is_some_and(|t| t.ruta == ruta));
                let pa = ui.painter().clone();
                if resp.hovered() {
                    pa.rect_filled(r, 3, Color32::from_gray(30));
                } else if k % 2 == 0 {
                    pa.rect_filled(r, 0, Color32::from_gray(14));
                }
                if let Some(p) = cargado {
                    pa.vline(r.left() + 1.0, r.y_range().shrink(4.0), Stroke::new(3.0, color_plato(p)));
                }
                // la primera columna deja lugar al ícono
                let en_cola = self.mix.cola.iter().position(|c| *c == ruta);
                // a la derecha del título, la etiqueta «COLA n»
                let w_tag = if en_cola.is_some() { 52.0 } else { 0.0 };
                let celda = |i: usize, s: &str, col: Color32| {
                    let extra = if i == 0 { 24.0 } else { 0.0 };
                    let w = cols[i].1 * ancho - 10.0 - extra - if i == 0 { w_tag } else { 0.0 };
                    let mut s = s.to_string();
                    while s.chars().count() > 2 && pa.layout_no_wrap(s.clone(), FontId::proportional(12.0), col).size().x > w {
                        let n = s.chars().count();
                        s = s.chars().take(n.saturating_sub(2)).collect::<String>() + "…";
                    }
                    pa.text(Pos2::new(r.left() + xs[i] + 6.0 + extra, r.center().y), Align2::LEFT_CENTER, s, FontId::proportional(12.0), col);
                };
                let c_icono = Pos2::new(r.left() + xs[0] + 16.0, r.center().y);
                if dir {
                    icono_carpeta(&pa, c_icono);
                    celda(0, &format!("{}  ›", nombre_limpio(&n)), Color32::from_gray(200));
                    if resp.clicked() {
                        self.mix.carpeta = Some(ruta.clone());
                        self.mix.lista = None;
                        self.mix.buscar.clear();
                    }
                    continue;
                }
                let tallo = std::path::Path::new(&n).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(n.clone());
                let (artista, titulo) = artista_titulo(&tallo);
                // el disquito es el botón de escucha previa: suena desde el principio; otra vez,
                // se calla y vuelve al principio
                let disco = Rect::from_center_size(c_icono, Vec2::splat(22.0));
                let dresp = ui.interact(disco, ui.scope_id().with(("mix_disco", &ruta)), Sense::click());
                mano(ui, &dresp);
                let previa: Option<Option<f32>> = self.mix_previa_estado().filter(|(r, _)| *r == ruta.as_path()).map(|(_, a)| a);
                let giro = match previa {
                    Some(Some(a)) => Some(a * 600.0),
                    _ => cargado.filter(|&p| self.mix_sonando(p)).map(|p| (self.mix_pos(p) * 33.333 / 60.0 * std::f64::consts::TAU) as f32),
                };
                icono_disco(&pa, c_icono, &ruta, if previa.is_some() { Some(Color32::WHITE) } else { cargado.map(color_plato) }, giro);
                match previa {
                    // abriéndose: un arco que da vueltas
                    Some(None) => {
                        let t = ui.input(|i| i.time) as f32 * 6.0;
                        arco(&pa, c_icono, 9.5, t, t + 1.6, Stroke::new(1.5, Color32::from_gray(200)));
                    }
                    // sonando: el aro muestra cuánto va de la canción
                    Some(Some(a)) => {
                        pa.circle_stroke(c_icono, 9.5, Stroke::new(1.5, Color32::from_gray(45)));
                        let ini = -std::f32::consts::FRAC_PI_2;
                        arco(&pa, c_icono, 9.5, ini, ini + a.max(0.01) * std::f32::consts::TAU, Stroke::new(1.8, Color32::WHITE));
                        if dresp.hovered() {
                            pa.circle_filled(c_icono, 7.5, Color32::from_black_alpha(190));
                            pa.rect_filled(Rect::from_center_size(c_icono, Vec2::splat(6.0)), 1, Color32::WHITE);
                        }
                    }
                    None if dresp.hovered() => {
                        pa.circle_filled(c_icono, 7.5, Color32::from_black_alpha(190));
                        pa.add(egui::Shape::convex_polygon(vec![c_icono + Vec2::new(-2.5, -4.0), c_icono + Vec2::new(-2.5, 4.0), c_icono + Vec2::new(4.5, 0.0)], Color32::WHITE, Stroke::NONE));
                    }
                    None => {}
                }
                let ayuda_disco = if previa.is_some() { "Parar la escucha y volver al principio" } else { "Escuchar cómo suena (otra vez: parar y volver al principio)" };
                if dresp.on_hover_text(ayuda_disco).clicked() {
                    self.mix_previa(&ruta);
                }
                resp.dnd_set_drag_payload(CancionArrastrada { ruta: ruta.clone(), nombre: if artista.is_empty() { titulo.clone() } else { format!("{artista} - {titulo}") } });
                let info = self.mix_info(&ruta);
                let blanco = Color32::from_gray(225);
                let gris = Color32::from_gray(150);
                // las que ya sonaron salen más apagadas; las de la cola llevan su número
                let marca = if self.mix.tocadas.contains(&ruta) && en_cola.is_none() { "  · ya sonó" } else { "" };
                let col_titulo = if marca.is_empty() { blanco } else { Color32::from_gray(120) };
                celda(0, &format!("{titulo}{marca}"), col_titulo);
                if let Some(i) = en_cola {
                    let rt = Rect::from_min_size(Pos2::new(r.left() + xs[1] - w_tag - 2.0, r.center().y - 8.0), Vec2::new(w_tag - 6.0, 16.0));
                    pa.rect_filled(rt, 8, Color32::from_gray(48));
                    pa.text(rt.center(), Align2::CENTER_CENTER, format!("COLA {}", i + 1), FontId::proportional(9.5), Color32::from_gray(225));
                }
                if movil {
                    celda(1, &info.as_ref().map(|i| format!("{:.0}", i.0)).unwrap_or_default(), gris);
                } else {
                    celda(1, &artista, gris);
                    celda(2, &info.as_ref().map(|i| format!("{:.1}", i.0)).unwrap_or_default(), gris);
                    celda(3, &info.as_ref().map(|i| i.1.split(" · ").last().unwrap_or("").to_string() + " " + i.1.split(" · ").next().unwrap_or("")).unwrap_or_default(), gris);
                    celda(4, &info.as_ref().map(|i| mmss(i.2).split('.').next().unwrap_or("").to_string()).unwrap_or_default(), gris);
                }
                // cargar o mandar a la cola: en la PC con clic derecho (o arrastrando, o doble clic);
                // en el teléfono, tocando la canción
                let menu = |this: &mut Self, ui: &mut Ui| {
                    ui.set_min_width(200.0);
                    for p in 0..2 {
                        let t = format!("Cargar en el plato {}", if p == 0 { "A" } else { "B" });
                        if ui.add(egui::Button::new(RichText::new(t).color(color_plato(p)))).clicked() {
                            this.mix_pedir_cargar(p, ruta.clone());
                            ui.close();
                        }
                    }
                    if en_cola.is_some() {
                        if ui.button("Quitar de la cola de AutoMix").clicked() {
                            this.mix.cola.retain(|c| *c != ruta);
                            ui.close();
                        }
                    } else if ui.button("Agregar a la cola de AutoMix").clicked() {
                        this.mix.cola.push(ruta.clone());
                        ui.close();
                    }
                };
                if movil {
                    egui::Popup::menu(&resp).show(|ui| menu(self, ui));
                } else {
                    let resp = resp.on_hover_text("Arrástrala a un plato o a la cola · doble clic: al plato que no suena · clic derecho: más opciones");
                    if resp.double_clicked() {
                        if let Some(p) = (0..2).find(|&p| !self.mix_sonando(p)) {
                            self.mix_cargar(p, ruta.clone());
                        }
                    }
                    resp.context_menu(|ui| menu(self, ui));
                }
            }
        });
    }

    /// Buscador de la lista: bien a la vista, con lupa y × para borrar. Ctrl+F lo enfoca.
    fn mix_buscador(&mut self, ui: &mut Ui, tam: Vec2, movil: bool) {
        let (r, _) = ui.allocate_exact_size(tam, Sense::hover());
        let id = ui.scope_id().with("mix_buscar");
        let enfocado = ui.memory(|m| m.has_focus(id));
        let hay = !self.mix.buscar.is_empty();
        let pa = ui.painter();
        pa.rect_filled(r, r.height() * 0.5, Color32::from_gray(if enfocado { 34 } else { 26 }));
        pa.rect_stroke(r, r.height() * 0.5, Stroke::new(if enfocado { 1.5 } else { 1.0 }, Color32::from_gray(if enfocado { 210 } else if hay { 150 } else { 72 })), StrokeKind::Inside);
        // lupa
        let c = Pos2::new(r.left() + 16.0, r.center().y - 1.0);
        let col = Color32::from_gray(if enfocado || hay { 230 } else { 170 });
        pa.circle_stroke(c, 5.0, Stroke::new(1.6, col));
        pa.line_segment([c + Vec2::new(3.6, 3.6), c + Vec2::new(7.5, 7.5)], Stroke::new(1.8, col));
        let w_x = if hay { 26.0 } else { 6.0 };
        let r_txt = Rect::from_min_max(Pos2::new(r.left() + 28.0, r.top() + 2.0), Pos2::new(r.right() - w_x, r.bottom() - 2.0));
        let pista = if movil { "Buscar…" } else { "Buscar canción o artista  (Ctrl+F)" };
        let te = egui::TextEdit::singleline(&mut self.mix.buscar)
            .id(id)
            .frame(Frame::NONE)
            .hint_text(RichText::new(pista).color(Color32::from_gray(125)))
            .text_color(Color32::WHITE)
            .font(FontId::proportional(12.5))
            .align(Align2::LEFT_CENTER)
            .desired_width(r_txt.width());
        let resp = ui.put(r_txt, te);
        if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.mix.buscar.clear();
            resp.surrender_focus();
        }
        if !movil && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
            resp.request_focus();
        }
        if hay {
            let rx = Rect::from_center_size(Pos2::new(r.right() - 15.0, r.center().y), Vec2::splat(20.0));
            let bx = ui.interact(rx, id.with("x"), Sense::click());
            mano(ui, &bx);
            ui.painter().circle_filled(rx.center(), 8.0, Color32::from_gray(if bx.hovered() { 80 } else { 55 }));
            let s = 3.2;
            for (a, b) in [(Vec2::new(-s, -s), Vec2::new(s, s)), (Vec2::new(-s, s), Vec2::new(s, -s))] {
                ui.painter().line_segment([rx.center() + a, rx.center() + b], Stroke::new(1.4, Color32::WHITE));
            }
            if bx.on_hover_text("Borrar la búsqueda (Esc)").clicked() {
                self.mix.buscar.clear();
            }
        }
    }

    /// Botón ancho de la cola: «Pasar esta carpeta» (con +) o «Quitar» (con −).
    fn mix_boton_carpeta(&mut self, ui: &mut Ui, txt: &str, quitar: bool) -> Response {
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
        mano(ui, &resp);
        let pa = ui.painter();
        let fondo = if quitar { Color32::from_gray(if resp.hovered() { 44 } else { 30 }) } else { Color32::from_gray(if resp.hovered() { 245 } else { 225 }) };
        let letra = if quitar { Color32::from_gray(220) } else { Color32::from_gray(18) };
        pa.rect_filled(r, 6, fondo);
        if quitar {
            pa.rect_stroke(r, 6, Stroke::new(1.0, Color32::from_gray(70)), StrokeKind::Inside);
        }
        // ícono: tres rayitas (la lista) y un + o −
        let x = r.left() + 12.0;
        for k in 0..3 {
            let y = r.center().y - 4.0 + k as f32 * 4.0;
            pa.hline(x..=(x + if k == 2 { 6.0 } else { 10.0 }), y, Stroke::new(1.4, letra));
        }
        let c = Pos2::new(x + 11.0, r.center().y + 4.0);
        pa.hline((c.x - 2.5)..=(c.x + 2.5), c.y, Stroke::new(1.4, letra));
        if !quitar {
            pa.vline(c.x, (c.y - 2.5)..=(c.y + 2.5), Stroke::new(1.4, letra));
        }
        pa.text(Pos2::new(x + 22.0, r.center().y), Align2::LEFT_CENTER, txt, FontId::proportional(12.0), letra);
        resp
    }

    /// Cola de AutoMix (columna de la derecha).
    fn mix_cola(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("AUTOMIX").size(9.5).color(Color32::from_gray(120)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let am = self.mix.automix;
                if boton(ui, if am { "Encendido" } else { "Apagado" }, am, Vec2::new(78.0, 20.0)).clicked() {
                    self.mix.automix = !am;
                    self.mix.automix_pausa = false;
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Cruce").size(10.5).color(DIM));
            ui.add(egui::Slider::new(&mut self.mix.automix_s, 2.0..=30.0).suffix(" s")).on_hover_text("Cuántos segundos dura el paso de una canción a la otra");
        });
        // la carpeta del medio entera (solo las canciones que se ven) a la cola, o fuera de ella
        let vis: Vec<PathBuf> = self.mix.visibles.clone();
        if !vis.is_empty() {
            let faltan: Vec<PathBuf> = vis.iter().filter(|r| !self.mix.cola.contains(r)).cloned().collect();
            let buscando = !self.mix.buscar.trim().is_empty();
            let (txt, ayuda) = if faltan.is_empty() {
                (
                    format!("Quitar {} de la cola ({})", if buscando { "las encontradas" } else { "esta carpeta" }, vis.len()),
                    "Saca de la cola las canciones que se ven en la lista del medio",
                )
            } else {
                (
                    format!("Pasar {} a la cola ({})", if buscando { "las encontradas" } else { "esta carpeta" }, faltan.len()),
                    "Agrega al final de la cola todas las canciones que se ven en la lista del medio (las que ya están no se repiten)",
                )
            };
            let quitar = faltan.is_empty();
            if self.mix_boton_carpeta(ui, &txt, quitar).on_hover_text(ayuda).clicked() {
                if quitar {
                    self.mix.cola.retain(|r| !vis.contains(r));
                } else {
                    self.mix.cola.extend(faltan);
                }
            }
            ui.add_space(2.0);
        }
        if self.mix.cola.is_empty() {
            ui.add_space(6.0);
            let t = if self.mix.visibles.is_empty() { "Elige una carpeta y pásala entera a la cola, o arrastra canciones aquí (también con clic derecho en una canción)." } else { "Arrastra canciones aquí o usa el botón de arriba (también con clic derecho en una canción)." };
            ui.label(RichText::new(t).size(11.0).color(DIM));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} en la cola", self.mix.cola.len())).size(10.5).color(DIM));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("Vaciar").size(10.5)).small()).on_hover_text("Saca todas las canciones de la cola").clicked() {
                    self.mix.cola.clear();
                }
            });
        });
        let mut quitar = None;
        let mut subir = None;
        egui::ScrollArea::vertical().id_salt("mix_cola").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, r) in self.mix.cola.iter().enumerate() {
                let (fila, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
                let pa = ui.painter();
                pa.rect_filled(fila, 3, if resp.hovered() { Color32::from_gray(30) } else { Color32::from_gray(19) });
                pa.text(fila.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, format!("{}", i + 1), FontId::monospace(10.5), Color32::from_gray(110));
                let n = nombre_limpio(&r.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                let n: String = if n.chars().count() > 28 { n.chars().take(27).collect::<String>() + "…" } else { n };
                icono_disco(pa, fila.left_center() + Vec2::new(31.0, 0.0), r, None, None);
                pa.text(fila.left_center() + Vec2::new(44.0, 0.0), Align2::LEFT_CENTER, n, FontId::proportional(11.5), Color32::from_gray(210));
                if resp.hovered() {
                    pa.text(fila.right_center() - Vec2::new(6.0, 0.0), Align2::RIGHT_CENTER, "×", FontId::proportional(14.0), Color32::from_gray(200));
                }
                let resp = resp.on_hover_text("Clic: quitarla · clic derecho: subirla");
                if resp.clicked() {
                    quitar = Some(i);
                }
                if resp.secondary_clicked() && i > 0 {
                    subir = Some(i);
                }
            }
        });
        if let Some(i) = subir {
            self.mix.cola.swap(i, i - 1);
        }
        if let Some(i) = quitar {
            self.mix.cola.remove(i);
        }
    }
}

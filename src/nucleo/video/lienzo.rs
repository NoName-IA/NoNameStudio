//! Lienzo en memoria (RGBA) y un pintor sencillo con bordes suaves: rectángulos, círculos, líneas,
//! imágenes (escaladas, giradas o recortadas en círculo) y texto. Dibuja cada cuadro del video igual
//! en la PC y en el teléfono, sin depender de la tarjeta de video.
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

pub type Col = [u8; 3];

pub struct Lienzo {
    pub w: usize,
    pub h: usize,
    /// RGBA, fila por fila de arriba hacia abajo
    pub px: Vec<u8>,
}

/// Imagen RGBA en memoria.
#[derive(Clone)]
pub struct Imagen {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Imagen {
    #[inline]
    fn muestra(&self, x: f32, y: f32) -> [f32; 4] {
        // bilineal, con los bordes repetidos
        let x = x.clamp(0.0, self.w as f32 - 1.001);
        let y = y.clamp(0.0, self.h as f32 - 1.001);
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let p = |xx: usize, yy: usize, k: usize| self.px[(yy * self.w + xx) * 4 + k] as f32;
        let mut o = [0.0; 4];
        for (k, v) in o.iter_mut().enumerate() {
            let a = p(x0, y0, k) + (p(x1, y0, k) - p(x0, y0, k)) * fx;
            let b = p(x0, y1, k) + (p(x1, y1, k) - p(x0, y1, k)) * fx;
            *v = a + (b - a) * fy;
        }
        o
    }

    /// Copia achicada (promedio de cada bloque): para difuminar o para la vista previa.
    pub fn achicar(&self, w: usize, h: usize) -> Imagen {
        let (w, h) = (w.max(1), h.max(1));
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            let (ya, yb) = (y * self.h / h, ((y + 1) * self.h / h).max(y * self.h / h + 1).min(self.h));
            for x in 0..w {
                let (xa, xb) = (x * self.w / w, ((x + 1) * self.w / w).max(x * self.w / w + 1).min(self.w));
                let mut s = [0u32; 4];
                for yy in ya..yb {
                    for xx in xa..xb {
                        for (k, v) in s.iter_mut().enumerate() {
                            *v += self.px[(yy * self.w + xx) * 4 + k] as u32;
                        }
                    }
                }
                let n = ((yb - ya) * (xb - xa)).max(1) as u32;
                for k in 0..4 {
                    px[(y * w + x) * 4 + k] = (s[k] / n) as u8;
                }
            }
        }
        Imagen { w, h, px }
    }

    /// Color más vivo de la imagen (para la paleta «De la portada»).
    pub fn color_vivo(&self) -> Col {
        let chica = self.achicar(24, 24);
        let mut mejor = ([200u8, 200, 200], -1.0f32);
        for c in chica.px.chunks(4) {
            let (r, g, b) = (c[0] as f32, c[1] as f32, c[2] as f32);
            let mx = r.max(g).max(b);
            let mn = r.min(g).min(b);
            let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
            let puntaje = sat * (mx / 255.0).powf(0.7);
            if puntaje > mejor.1 {
                mejor = ([c[0], c[1], c[2]], puntaje);
            }
        }
        // si es muy oscuro se aclara un poco para que se vea sobre el fondo
        let c = mejor.0;
        let mx = c[0].max(c[1]).max(c[2]) as f32;
        if mx < 150.0 && mx > 0.0 {
            let k = 170.0 / mx;
            [(c[0] as f32 * k).min(255.0) as u8, (c[1] as f32 * k).min(255.0) as u8, (c[2] as f32 * k).min(255.0) as u8]
        } else {
            c
        }
    }
}

/// Fuente de letra cargada.
pub struct Letra {
    pub f: FontVec,
    /// engrosar a mano (cuando no hay una versión en negrita en el sistema)
    pub engrosar: bool,
}

impl Letra {
    /// Busca una letra del sistema (en negrita o normal); si no hay, usa la de la interfaz.
    pub fn cargar(negrita: bool) -> Letra {
        let rutas: &[&str] = if negrita {
            &["C:/Windows/Fonts/segoeuib.ttf", "C:/Windows/Fonts/arialbd.ttf", "/system/fonts/Roboto-Bold.ttf", "/system/fonts/NotoSans-Bold.ttf", "/system/fonts/DroidSans-Bold.ttf"]
        } else {
            &["C:/Windows/Fonts/segoeui.ttf", "C:/Windows/Fonts/arial.ttf", "/system/fonts/Roboto-Regular.ttf", "/system/fonts/NotoSans-Regular.ttf", "/system/fonts/DroidSans.ttf"]
        };
        for r in rutas {
            if let Some(f) = std::fs::read(r).ok().and_then(|b| FontVec::try_from_vec(b).ok()) {
                return Letra { f, engrosar: false };
            }
        }
        Letra { f: FontVec::try_from_vec(epaint_default_fonts::UBUNTU_LIGHT.to_vec()).expect("letra de la interfaz"), engrosar: negrita }
    }

    /// Ancho de un texto a ese tamaño (px).
    pub fn ancho(&self, txt: &str, tam: f32) -> f32 {
        let s = self.f.as_scaled(PxScale::from(tam));
        let mut w = 0.0;
        let mut prev = None;
        for ch in txt.chars() {
            let g = s.glyph_id(ch);
            if let Some(p) = prev {
                w += s.kern(p, g);
            }
            w += s.h_advance(g);
            prev = Some(g);
        }
        w
    }

    /// Corta un texto en renglones que entren en `ancho` (como mucho `max` renglones; el último con «…»).
    pub fn renglones(&self, txt: &str, tam: f32, ancho: f32, max: usize) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        let mut linea = String::new();
        for palabra in txt.split_whitespace() {
            let prueba = if linea.is_empty() { palabra.to_string() } else { format!("{linea} {palabra}") };
            if self.ancho(&prueba, tam) <= ancho || linea.is_empty() {
                linea = prueba;
            } else {
                out.push(std::mem::take(&mut linea));
                linea = palabra.to_string();
            }
        }
        if !linea.is_empty() {
            out.push(linea);
        }
        if out.len() > max {
            out.truncate(max);
            if let Some(u) = out.last_mut() {
                while !u.is_empty() && self.ancho(&format!("{u}…"), tam) > ancho {
                    u.pop();
                }
                u.push('…');
            }
        }
        out
    }
}

impl Lienzo {
    pub fn new(w: usize, h: usize) -> Lienzo {
        Lienzo { w, h, px: vec![255; w * h * 4] }
    }

    #[inline]
    fn poner(&mut self, x: i32, y: i32, c: Col, a: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || a <= 0.0 {
            return;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        let a = a.min(1.0);
        let p = &mut self.px[i..i + 3];
        for k in 0..3 {
            p[k] = (p[k] as f32 + (c[k] as f32 - p[k] as f32) * a) as u8;
        }
    }

    /// Suma luz (para los brillos).
    #[inline]
    fn sumar(&mut self, x: i32, y: i32, c: Col, a: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || a <= 0.0 {
            return;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        for k in 0..3 {
            self.px[i + k] = (self.px[i + k] as f32 + c[k] as f32 * a).min(255.0) as u8;
        }
    }

    pub fn copiar_de(&mut self, otro: &Lienzo) {
        self.px.copy_from_slice(&otro.px);
    }

    pub fn llenar(&mut self, c: Col) {
        for p in self.px.chunks_mut(4) {
            p[0] = c[0];
            p[1] = c[1];
            p[2] = c[2];
            p[3] = 255;
        }
    }

    /// Degradado de arriba (c0) hacia abajo (c1).
    pub fn degradado(&mut self, c0: Col, c1: Col) {
        for y in 0..self.h {
            let t = y as f32 / (self.h - 1).max(1) as f32;
            let c = [lerp(c0[0], c1[0], t), lerp(c0[1], c1[1], t), lerp(c0[2], c1[2], t)];
            for x in 0..self.w {
                let i = (y * self.w + x) * 4;
                self.px[i] = c[0];
                self.px[i + 1] = c[1];
                self.px[i + 2] = c[2];
                self.px[i + 3] = 255;
            }
        }
    }

    /// Oscurece los bordes (viñeta).
    pub fn vineta(&mut self, fuerza: f32) {
        let (cx, cy) = (self.w as f32 / 2.0, self.h as f32 / 2.0);
        let rmax = (cx * cx + cy * cy).sqrt();
        for y in 0..self.h {
            for x in 0..self.w {
                let d = (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / rmax).powi(2);
                let k = 1.0 - fuerza * d;
                let i = (y * self.w + x) * 4;
                for c in 0..3 {
                    self.px[i + c] = (self.px[i + c] as f32 * k) as u8;
                }
            }
        }
    }

    /// Rectángulo con esquinas redondeadas (`radio` 0 = esquinas rectas).
    pub fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, radio: f32, c: Col, a: f32) {
        let (x0, x1) = (x0.min(x1), x0.max(x1));
        let (y0, y1) = (y0.min(y1), y0.max(y1));
        let radio = radio.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hx, hy) = ((x1 - x0) / 2.0 - radio, (y1 - y0) / 2.0 - radio);
        for y in (y0.floor() as i32)..=(y1.ceil() as i32) {
            for x in (x0.floor() as i32)..=(x1.ceil() as i32) {
                let px = x as f32 + 0.5 - cx;
                let py = y as f32 + 0.5 - cy;
                let qx = px.abs() - hx;
                let qy = py.abs() - hy;
                let fuera = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radio;
                let cob = (0.5 - fuera).clamp(0.0, 1.0);
                if cob > 0.0 {
                    self.poner(x, y, c, cob * a);
                }
            }
        }
    }

    pub fn circulo(&mut self, cx: f32, cy: f32, r: f32, c: Col, a: f32) {
        for y in ((cy - r).floor() as i32)..=((cy + r).ceil() as i32) {
            for x in ((cx - r).floor() as i32)..=((cx + r).ceil() as i32) {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let cob = (r - d + 0.5).clamp(0.0, 1.0);
                if cob > 0.0 {
                    self.poner(x, y, c, cob * a);
                }
            }
        }
    }

    /// Mancha de luz redonda que se desvanece hacia afuera (se suma a lo que hay).
    pub fn brillo(&mut self, cx: f32, cy: f32, r: f32, c: Col, a: f32) {
        for y in ((cy - r).floor() as i32)..=((cy + r).ceil() as i32) {
            for x in ((cx - r).floor() as i32)..=((cx + r).ceil() as i32) {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() / r;
                if d < 1.0 {
                    let k = (1.0 - d).powi(2);
                    self.sumar(x, y, c, k * a);
                }
            }
        }
    }

    pub fn anillo(&mut self, cx: f32, cy: f32, r: f32, grosor: f32, c: Col, a: f32) {
        let ext = r + grosor / 2.0 + 1.0;
        for y in ((cy - ext).floor() as i32)..=((cy + ext).ceil() as i32) {
            for x in ((cx - ext).floor() as i32)..=((cx + ext).ceil() as i32) {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let cob = (grosor / 2.0 - (d - r).abs() + 0.5).clamp(0.0, 1.0);
                if cob > 0.0 {
                    self.poner(x, y, c, cob * a);
                }
            }
        }
    }

    /// Línea gruesa con puntas redondas.
    pub fn linea(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, grosor: f32, c: Col, a: f32) {
        let r = grosor / 2.0;
        let (minx, maxx) = (x0.min(x1) - r - 1.0, x0.max(x1) + r + 1.0);
        let (miny, maxy) = (y0.min(y1) - r - 1.0, y0.max(y1) + r + 1.0);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let l2 = (dx * dx + dy * dy).max(1e-6);
        for y in (miny.floor() as i32)..=(maxy.ceil() as i32) {
            for x in (minx.floor() as i32)..=(maxx.ceil() as i32) {
                let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
                let t = ((px * dx + py * dy) / l2).clamp(0.0, 1.0);
                let d = ((px - dx * t).powi(2) + (py - dy * t).powi(2)).sqrt();
                let cob = (r - d + 0.5).clamp(0.0, 1.0);
                if cob > 0.0 {
                    self.poner(x, y, c, cob * a);
                }
            }
        }
    }

    /// Imagen en el rectángulo dado (recortada para llenarlo sin deformarse), con esquinas redondeadas
    /// o en círculo, y girada `giro` radianes alrededor de su centro.
    pub fn imagen(&mut self, img: &Imagen, x0: f32, y0: f32, w: f32, h: f32, radio: f32, circulo: bool, giro: f32, a: f32) {
        if img.w == 0 || img.h == 0 || w < 1.0 || h < 1.0 {
            return;
        }
        // recorte tipo «llenar»: se usa la parte central de la imagen con la proporción del destino
        let esc = (img.w as f32 / w).min(img.h as f32 / h);
        let (sw, sh) = (w * esc, h * esc);
        let (sx0, sy0) = ((img.w as f32 - sw) / 2.0, (img.h as f32 - sh) / 2.0);
        let (cx, cy) = (x0 + w / 2.0, y0 + h / 2.0);
        let (sn, cs) = giro.sin_cos();
        let rad = w.min(h) / 2.0;
        let radio = radio.min(w / 2.0).min(h / 2.0);
        let ext = if giro != 0.0 { (w * w + h * h).sqrt() / 2.0 } else { w.max(h) / 2.0 };
        let (bx0, bx1) = ((cx - ext).floor() as i32, (cx + ext).ceil() as i32);
        let (by0, by1) = ((cy - ext).floor() as i32, (cy + ext).ceil() as i32);
        for y in by0.max(0)..=by1.min(self.h as i32 - 1) {
            for x in bx0.max(0)..=bx1.min(self.w as i32 - 1) {
                let (px, py) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                // coordenadas dentro de la imagen sin girar
                let (ux, uy) = (px * cs + py * sn, -px * sn + py * cs);
                let cob = if circulo {
                    (rad - (ux * ux + uy * uy).sqrt() + 0.5).clamp(0.0, 1.0)
                } else {
                    let (hx, hy) = (w / 2.0 - radio, h / 2.0 - radio);
                    let (qx, qy) = (ux.abs() - hx, uy.abs() - hy);
                    let fuera = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radio;
                    (0.5 - fuera).clamp(0.0, 1.0)
                };
                if cob <= 0.0 {
                    continue;
                }
                let s = img.muestra(sx0 + (ux + w / 2.0) * esc, sy0 + (uy + h / 2.0) * esc);
                self.poner(x, y, [s[0] as u8, s[1] as u8, s[2] as u8], cob * a * s[3] / 255.0);
            }
        }
    }

    /// Imagen estirada a todo el lienzo (recortada para llenarlo), con un factor de luz.
    pub fn imagen_fondo(&mut self, img: &Imagen, luz: f32) {
        let esc = (img.w as f32 / self.w as f32).min(img.h as f32 / self.h as f32);
        let (sx0, sy0) = ((img.w as f32 - self.w as f32 * esc) / 2.0, (img.h as f32 - self.h as f32 * esc) / 2.0);
        for y in 0..self.h {
            for x in 0..self.w {
                let s = img.muestra(sx0 + x as f32 * esc, sy0 + y as f32 * esc);
                let i = (y * self.w + x) * 4;
                for k in 0..3 {
                    self.px[i + k] = (s[k] * luz).min(255.0) as u8;
                }
                self.px[i + 3] = 255;
            }
        }
    }

    /// Texto con la base de la letra en `y`. `alin`: 0 = desde x, 1 = centrado en x, 2 = termina en x.
    /// Devuelve el ancho dibujado.
    pub fn texto(&mut self, letra: &Letra, txt: &str, x: f32, y: f32, tam: f32, c: Col, a: f32, alin: u8) -> f32 {
        let ancho = letra.ancho(txt, tam);
        let x0 = match alin {
            1 => x - ancho / 2.0,
            2 => x - ancho,
            _ => x,
        };
        let s = letra.f.as_scaled(PxScale::from(tam));
        let mut pos = x0;
        let mut prev = None;
        let pasadas: &[f32] = if letra.engrosar { &[0.0, 0.035, 0.07] } else { &[0.0] };
        for ch in txt.chars() {
            let gid = s.glyph_id(ch);
            if let Some(p) = prev {
                pos += s.kern(p, gid);
            }
            for &dx in pasadas {
                let g = gid.with_scale_and_position(PxScale::from(tam), ab_glyph::point(pos + dx * tam, y));
                if let Some(o) = letra.f.outline_glyph(g) {
                    let b = o.px_bounds();
                    let (bx, by) = (b.min.x as i32, b.min.y as i32);
                    o.draw(|gx, gy, cob| self.poner(bx + gx as i32, by + gy as i32, c, cob * a));
                }
            }
            pos += s.h_advance(gid);
            prev = Some(gid);
        }
        ancho
    }

    /// Lo mismo que `texto` pero con una sombra suave debajo (se lee sobre cualquier fondo).
    pub fn texto_sombra(&mut self, letra: &Letra, txt: &str, x: f32, y: f32, tam: f32, c: Col, a: f32, alin: u8) -> f32 {
        let d = (tam * 0.05).max(1.0);
        self.texto(letra, txt, x + d, y + d, tam, [0, 0, 0], a * 0.45, alin);
        self.texto(letra, txt, x, y, tam, c, a, alin)
    }
}

#[inline]
fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t) as u8
}

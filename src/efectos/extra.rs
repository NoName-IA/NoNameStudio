//! Efectos agregados después: amplificadores y pedales (guitarra y bajo), gabinete, auto-wah,
//! auto-pan, de-esser, doblador de voz, reverbs shimmer y de resorte, y los de una sola perilla
//! (como los «One Knob» de otros estudios: Grave, Brillo, Pegada, Cálido, Sala, Nivelador, Sucio, Eco).
use super::{db, div_idx, EfectoP, Linea, Proceso, TipoEfecto, DIVISIONES};
use crate::dsp::{Biquad, FType};
use crate::fx::Verb;
use crate::project::VerbP;
use std::f32::consts::{PI, TAU};

/// Tipos de gabinete: nombre, (corte de graves, resonancia, corte de agudos) en Hz.
const GABINETES: [(&str, f32, f32, f32); 4] = [("1×12 abierto", 95.0, 125.0, 5600.0), ("2×12", 80.0, 110.0, 5000.0), ("4×12 cerrado", 70.0, 100.0, 4300.0), ("Bajo 8×10", 40.0, 70.0, 3200.0)];

fn gabinete(v: f32) -> usize {
    ((v * 3.999) as usize).min(3)
}

/// Estado de los efectos nuevos.
pub(super) struct Extra {
    bq: [[Biquad; 2]; 8],
    /// parámetros con que se calcularon los filtros (para no recalcular en cada bloque)
    clave: [f32; 5],
    verb: Option<Box<Verb>>,
    /// envolventes y estados sueltos por lado
    env: [f32; 4],
    s: [[f32; 4]; 2],
    /// octavador: signo actual de la subarmónica y el último valor filtrado
    oct: [[f32; 2]; 2],
    /// contador para recalcular el filtro del auto-wah cada pocas muestras
    cont: u32,
    /// realimentación del shimmer y del resorte
    fbk: [f32; 2],
    /// fase de los cabezales del desplazador de tono (shimmer y doblador)
    fase2: [f32; 2],
}

impl Extra {
    pub(super) fn new(tipo: TipoEfecto, sr: f32) -> Extra {
        let verb = matches!(tipo, TipoEfecto::Shimmer | TipoEfecto::Resorte | TipoEfecto::Sala).then(|| Box::new(Verb::new(sr)));
        Extra { bq: [[Biquad::default(); 2]; 8], clave: [-1.0; 5], verb, env: [0.0; 4], s: [[0.0; 4]; 2], oct: [[1.0, 0.0]; 2], cont: 0, fbk: [0.0; 2], fase2: [0.0, 0.5] }
    }
    /// Pone el filtro `i` (los dos lados) sin perder su estado.
    fn filtro(&mut self, i: usize, t: FType, f: f32, q: f32, g: f32, sr: f32) {
        for k in 0..2 {
            let z = self.bq[i][k];
            self.bq[i][k] = Biquad::new(t, f, q, g, sr);
            self.bq[i][k].copy_state(&z);
        }
    }
}

impl TipoEfecto {
    pub(super) fn es_extra(self) -> bool {
        !matches!(
            self,
            TipoEfecto::Chorus
                | TipoEfecto::Flanger
                | TipoEfecto::Phaser
                | TipoEfecto::Tremolo
                | TipoEfecto::Gate
                | TipoEfecto::Bitcrusher
                | TipoEfecto::Waveshaper
                | TipoEfecto::TapeStop
                | TipoEfecto::TapeDelay
                | TipoEfecto::TranceDelay
                | TipoEfecto::Multibanda
                | TipoEfecto::Spreader
                | TipoEfecto::Pitcher
        )
    }
    /// Los efectos de una sola perilla («Cantidad»): no muestran las otras ni la mezcla.
    pub fn una_perilla(self) -> bool {
        matches!(self, TipoEfecto::Grave | TipoEfecto::Brillo | TipoEfecto::Pegada | TipoEfecto::Calido | TipoEfecto::Sala | TipoEfecto::Nivelador | TipoEfecto::Sucio | TipoEfecto::Eco)
    }
    pub(super) fn nombre_extra(self) -> &'static str {
        match self {
            TipoEfecto::Amplificador => "Amplificador de guitarra",
            TipoEfecto::AmpBajo => "Amplificador de bajo",
            TipoEfecto::Gabinete => "Gabinete",
            TipoEfecto::Overdrive => "Overdrive (pedal verde)",
            TipoEfecto::Fuzz => "Fuzz",
            TipoEfecto::Distorsion => "Distorsión",
            TipoEfecto::Octavador => "Octavador",
            TipoEfecto::AutoWah => "Auto-wah",
            TipoEfecto::AutoPan => "Auto-pan",
            TipoEfecto::DeEsser => "De-esser (quita las eses)",
            TipoEfecto::Doblador => "Doblador de voz",
            TipoEfecto::Shimmer => "Reverb shimmer",
            TipoEfecto::Resorte => "Reverb de resorte",
            TipoEfecto::Grave => "Grave",
            TipoEfecto::Brillo => "Brillo",
            TipoEfecto::Pegada => "Pegada",
            TipoEfecto::Calido => "Cálido",
            TipoEfecto::Sala => "Sala",
            TipoEfecto::Nivelador => "Nivelador",
            TipoEfecto::Sucio => "Sucio",
            TipoEfecto::Eco => "Eco",
            _ => "",
        }
    }
    pub(super) fn categoria_extra(self) -> &'static str {
        match self {
            t if t.una_perilla() => "Una perilla",
            TipoEfecto::Amplificador | TipoEfecto::AmpBajo | TipoEfecto::Gabinete => "Amplificadores",
            TipoEfecto::Overdrive | TipoEfecto::Fuzz | TipoEfecto::Distorsion | TipoEfecto::Octavador | TipoEfecto::AutoWah => "Pedales",
            TipoEfecto::DeEsser | TipoEfecto::Doblador => "Voz",
            TipoEfecto::Shimmer | TipoEfecto::Resorte => "Reverb",
            _ => "Modulación",
        }
    }
    pub(super) fn ayuda_extra(self) -> &'static str {
        match self {
            TipoEfecto::Amplificador => "Simula un amplificador a válvulas: de limpio a saturado, con graves, medios y agudos",
            TipoEfecto::AmpBajo => "Amplificador de bajo: graves firmes y algo de gruñido si subes la ganancia",
            TipoEfecto::Gabinete => "El parlante y el micrófono del amplificador (ponlo después del amplificador)",
            TipoEfecto::Overdrive => "Saturación suave con medios al frente, como el pedal verde clásico",
            TipoEfecto::Fuzz => "Distorsión rasposa y gorda de los años 60 y 70",
            TipoEfecto::Distorsion => "Distorsión de pedal: fuerte y con filtro para oscurecer",
            TipoEfecto::Octavador => "Agrega una octava abajo y otra arriba (mejor con notas sueltas)",
            TipoEfecto::AutoWah => "El wah se mueve solo con la fuerza con que tocas",
            TipoEfecto::AutoPan => "El sonido va de izquierda a derecha al ritmo",
            TipoEfecto::DeEsser => "Baja las «s» y «sh» que suenan muy fuertes en la voz",
            TipoEfecto::Doblador => "Suena como si grabaras la voz dos veces, a los lados",
            TipoEfecto::Shimmer => "Reverb enorme y brillante, con una octava arriba que brilla",
            TipoEfecto::Resorte => "La reverb de resorte de los amplificadores viejos (surf, rock, dub)",
            TipoEfecto::Grave => "Más cuerpo y graves con una sola perilla",
            TipoEfecto::Brillo => "Más brillo y aire con una sola perilla",
            TipoEfecto::Pegada => "Golpes más marcados (batería, bajo, guitarra rítmica)",
            TipoEfecto::Calido => "Saturación de cinta: redondea y calienta el sonido",
            TipoEfecto::Sala => "Una sala natural alrededor del sonido",
            TipoEfecto::Nivelador => "Empareja el volumen: lo bajo sube y lo fuerte baja",
            TipoEfecto::Sucio => "Ensucia el sonido con distorsión",
            TipoEfecto::Eco => "Eco al ritmo de la canción",
            _ => "",
        }
    }
    pub(super) fn perillas_extra(self) -> [&'static str; 4] {
        match self {
            t if t.una_perilla() => ["Cantidad", "", "", ""],
            TipoEfecto::Amplificador | TipoEfecto::AmpBajo => ["Ganancia", "Graves", "Medios", "Agudos"],
            TipoEfecto::Gabinete => ["Parlante", "Brillo", "Distancia", "Graves"],
            TipoEfecto::Overdrive => ["Saturación", "Tono", "Nivel", "Cuerpo"],
            TipoEfecto::Fuzz => ["Fuzz", "Tono", "Nivel", "Rasposo"],
            TipoEfecto::Distorsion => ["Distorsión", "Filtro", "Nivel", "Dureza"],
            TipoEfecto::Octavador => ["Octava abajo", "Octava arriba", "Original", "Tono"],
            TipoEfecto::AutoWah => ["Sensibilidad", "Rango", "Resonancia", "Respuesta"],
            TipoEfecto::AutoPan => ["Ritmo", "Profundidad", "Forma", "Ancho"],
            TipoEfecto::DeEsser => ["Umbral", "Frecuencia", "Cuánto baja", "Escuchar eses"],
            TipoEfecto::Doblador => ["Ancho", "Desafinar", "Retardo", "Variación"],
            TipoEfecto::Shimmer => ["Tamaño", "Cola", "Brillo", "Octava"],
            TipoEfecto::Resorte => ["Tamaño", "Cola", "Rebote", "Tono"],
            _ => ["", "", "", ""],
        }
    }
    pub(super) fn defecto_extra(self) -> ([f32; 4], f32) {
        match self {
            t if t.una_perilla() => ([0.5, 0.0, 0.0, 0.0], 1.0),
            TipoEfecto::Amplificador => ([0.45, 0.5, 0.55, 0.55], 1.0),
            TipoEfecto::AmpBajo => ([0.2, 0.55, 0.5, 0.45], 1.0),
            TipoEfecto::Gabinete => ([0.6, 0.5, 0.2, 0.5], 1.0),
            TipoEfecto::Overdrive => ([0.5, 0.5, 0.5, 0.5], 1.0),
            TipoEfecto::Fuzz => ([0.6, 0.5, 0.45, 0.3], 1.0),
            TipoEfecto::Distorsion => ([0.5, 0.4, 0.45, 0.5], 1.0),
            TipoEfecto::Octavador => ([0.6, 0.0, 0.8, 0.4], 1.0),
            TipoEfecto::AutoWah => ([0.6, 0.6, 0.5, 0.4], 1.0),
            TipoEfecto::AutoPan => ([0.5, 0.7, 0.0, 1.0], 1.0),
            TipoEfecto::DeEsser => ([0.5, 0.5, 0.5, 0.0], 1.0),
            TipoEfecto::Doblador => ([0.8, 0.4, 0.4, 0.5], 0.6),
            TipoEfecto::Shimmer => ([0.7, 0.7, 0.6, 0.5], 0.4),
            TipoEfecto::Resorte => ([0.4, 0.5, 0.6, 0.5], 0.35),
            _ => ([0.5; 4], 1.0),
        }
    }
    pub(super) fn valor_extra(self, k: usize, v: f32) -> String {
        match (self, k) {
            (TipoEfecto::Gabinete, 0) => GABINETES[gabinete(v)].0.to_string(),
            (TipoEfecto::Amplificador | TipoEfecto::AmpBajo, 1..=3) | (TipoEfecto::Gabinete, 1 | 3) => format!("{:+.1} dB", (v - 0.5) * 24.0),
            (TipoEfecto::Overdrive | TipoEfecto::Fuzz | TipoEfecto::Distorsion, 2) => format!("{:+.1} dB", (v - 0.5) * 24.0),
            (TipoEfecto::DeEsser, 0) => format!("{:.0} dB", -50.0 + v * 45.0),
            (TipoEfecto::DeEsser, 1) => format!("{:.1} kHz", 3.0 + v * 7.0),
            (TipoEfecto::DeEsser, 2) => format!("hasta −{:.0} dB", v * 24.0),
            (TipoEfecto::DeEsser, 3) => if v >= 0.5 { "Sí".into() } else { "No".into() },
            (TipoEfecto::AutoPan, 0) => DIVISIONES[div_idx(v)].0.to_string(),
            (TipoEfecto::AutoPan, 2) => if v < 0.5 { "Suave".into() } else { "Cuadrada".into() },
            (TipoEfecto::Doblador, 2) => format!("{:.0} ms", 8.0 + v * 30.0),
            _ => format!("{:.0} %", v * 100.0),
        }
    }
}

/// Recorte asimétrico suave (como una válvula): agrega armónicos pares.
#[inline]
fn valvula(x: f32, sesgo: f32) -> f32 {
    (x + sesgo).tanh() - sesgo.tanh()
}

impl Proceso {
    pub(super) fn procesar_extra(&mut self, l: &mut [f32], r: &mut [f32], e: &EfectoP, pasos_s: f32) {
        let sr = self.sr;
        let p = e.p;
        let tipo = self.tipo;
        let mezcla = if tipo.una_perilla() { 1.0 } else { e.mezcla.clamp(0.0, 1.0) };
        let n = l.len().min(r.len());
        let clave = [p[0], p[1], p[2], p[3], mezcla];
        let nuevo = self.ex.clave != clave;
        if nuevo {
            self.ex.clave = clave;
        }
        let ex = &mut *self.ex;
        match tipo {
            TipoEfecto::Amplificador | TipoEfecto::AmpBajo => {
                let bajo = tipo == TipoEfecto::AmpBajo;
                if nuevo {
                    let (hp, pre, entre, gr, md, ag, fin) = if bajo { (30.0, 500.0, 4000.0, 80.0, 500.0, 2500.0, 5000.0) } else { (90.0, 800.0, 6000.0, 120.0, 650.0, 2800.0, 7500.0) };
                    ex.filtro(0, FType::High, hp, 0.707, 0.0, sr);
                    ex.filtro(1, FType::Peak, pre, 0.8, if bajo { 3.0 } else { 6.0 }, sr);
                    ex.filtro(2, FType::Low, entre, 0.7, 0.0, sr);
                    ex.filtro(3, FType::LowShelf, gr, 0.7, (p[1] - 0.5) * 24.0, sr);
                    ex.filtro(4, FType::Peak, md, 0.7, (p[2] - 0.5) * 24.0, sr);
                    ex.filtro(5, FType::HighShelf, ag, 0.7, (p[3] - 0.5) * 24.0, sr);
                    ex.filtro(6, FType::Low, fin, 0.7, 0.0, sr);
                    ex.filtro(7, FType::High, 25.0, 0.707, 0.0, sr);
                }
                let drive = 1.0 + p[0] * p[0] * if bajo { 40.0 } else { 150.0 };
                let salida = 0.9 / (1.0 + p[0] * 1.5);
                let klp = 1.0 - (-TAU * 180.0 / sr).exp();
                for i in 0..n {
                    for k in 0..2 {
                        let x = if k == 0 { l[i] } else { r[i] };
                        let mut y = ex.bq[0][k].run(x);
                        y = ex.bq[1][k].run(y);
                        y = valvula(y * drive, 0.15);
                        y = ex.bq[2][k].run(y);
                        y = valvula(y * 1.6, 0.05) * 0.8;
                        y = ex.bq[3][k].run(y);
                        y = ex.bq[4][k].run(y);
                        y = ex.bq[5][k].run(y);
                        y = ex.bq[6][k].run(y);
                        y = ex.bq[7][k].run(y) * salida;
                        if bajo {
                            // los graves limpios se mezclan con lo saturado (no se pierde el cuerpo)
                            ex.s[k][0] += (x - ex.s[k][0]) * klp;
                            y += ex.s[k][0] * 0.6;
                        }
                        let o = x * (1.0 - mezcla) + y * mezcla;
                        if k == 0 {
                            l[i] = o;
                        } else {
                            r[i] = o;
                        }
                    }
                }
            }
            TipoEfecto::Gabinete => {
                if nuevo {
                    let (_, hp, res, lp) = GABINETES[gabinete(p[0])];
                    let lp = lp * (1.0 - p[2] * 0.4);
                    ex.filtro(0, FType::High, hp, 0.8, 0.0, sr);
                    ex.filtro(1, FType::Peak, res, 1.2, 3.0 + (p[3] - 0.5) * 12.0, sr);
                    ex.filtro(2, FType::Peak, 2500.0, 1.5, (p[1] - 0.5) * 12.0, sr);
                    ex.filtro(3, FType::Low, lp, 0.9, 0.0, sr);
                    ex.filtro(4, FType::Low, lp * 1.1, 0.7, 0.0, sr);
                    ex.filtro(5, FType::Peak, 420.0, 1.0, -3.0 - p[2] * 2.0, sr);
                }
                for i in 0..n {
                    for k in 0..2 {
                        let x = if k == 0 { l[i] } else { r[i] };
                        let mut y = x;
                        for f in 0..6 {
                            y = ex.bq[f][k].run(y);
                        }
                        let o = x * (1.0 - mezcla) + y * mezcla;
                        if k == 0 {
                            l[i] = o;
                        } else {
                            r[i] = o;
                        }
                    }
                }
            }
            TipoEfecto::Overdrive | TipoEfecto::Fuzz | TipoEfecto::Distorsion | TipoEfecto::Sucio => {
                if nuevo {
                    match tipo {
                        TipoEfecto::Overdrive => {
                            ex.filtro(0, FType::High, 720.0, 0.707, 0.0, sr);
                            ex.filtro(1, FType::Low, 800.0 * 10f32.powf(p[1]), 0.707, 0.0, sr);
                            ex.filtro(2, FType::LowShelf, 200.0, 0.7, (p[3] - 0.5) * 12.0, sr);
                        }
                        TipoEfecto::Fuzz => {
                            ex.filtro(0, FType::Low, 600.0, 0.6, 0.0, sr);
                            ex.filtro(1, FType::High, 1200.0, 0.6, 0.0, sr);
                            ex.filtro(2, FType::High, 30.0, 0.707, 0.0, sr);
                        }
                        TipoEfecto::Distorsion => {
                            ex.filtro(0, FType::High, 60.0, 0.707, 0.0, sr);
                            ex.filtro(1, FType::Low, 9000.0 * 0.055f32.powf(p[1]), 0.8, 0.0, sr);
                            ex.filtro(2, FType::High, 25.0, 0.707, 0.0, sr);
                        }
                        _ => {
                            ex.filtro(0, FType::High, 40.0, 0.707, 0.0, sr);
                            ex.filtro(1, FType::Low, 9000.0 - p[0] * 4000.0, 0.707, 0.0, sr);
                        }
                    }
                }
                for i in 0..n {
                    for k in 0..2 {
                        let x = if k == 0 { l[i] } else { r[i] };
                        let y = match tipo {
                            TipoEfecto::Overdrive => {
                                // solo los medios-agudos se saturan; los graves pasan limpios
                                let g = 1.0 + p[0] * p[0] * 60.0;
                                let h = ex.bq[0][k].run(x);
                                let s = (h * g).tanh() * 0.6;
                                let y = ex.bq[1][k].run(x * 0.8 + s);
                                ex.bq[2][k].run(y) * db((p[2] - 0.5) * 24.0)
                            }
                            TipoEfecto::Fuzz => {
                                let g = 1.0 + p[0] * p[0] * 300.0;
                                let v = ex.bq[2][k].run(x) * g;
                                // recorte asimétrico y duro: más rasposo con «Rasposo»
                                let s = if v > 0.0 { v.tanh() } else { (v * (1.0 - p[3] * 0.7)).tanh() * (1.0 - p[3] * 0.4) };
                                let s = s.clamp(-0.9, 0.9);
                                let a = ex.bq[0][k].run(s);
                                let b = ex.bq[1][k].run(s);
                                (a * (1.0 - p[1]) + b * p[1]) * 0.9 * db((p[2] - 0.5) * 24.0)
                            }
                            TipoEfecto::Distorsion => {
                                let g = 1.0 + p[0] * p[0] * 400.0;
                                let v = ex.bq[0][k].run(x) * g;
                                let techo = 1.0 - p[3] * 0.5;
                                let s = v.tanh() * (1.0 - p[3]) + v.clamp(-techo, techo) * p[3];
                                let s = ex.bq[1][k].run(s);
                                let s = ex.bq[2][k].run(s);
                                s * 0.6 * db((p[2] - 0.5) * 24.0)
                            }
                            _ => {
                                let g = 1.0 + p[0] * 20.0;
                                let h = ex.bq[0][k].run(x);
                                let s = ex.bq[1][k].run((h * g).tanh()) / (1.0 + p[0] * 2.0).sqrt();
                                x * (1.0 - p[0]) + s * p[0]
                            }
                        };
                        let o = x * (1.0 - mezcla) + y * mezcla;
                        if k == 0 {
                            l[i] = o;
                        } else {
                            r[i] = o;
                        }
                    }
                }
            }
            TipoEfecto::Octavador => {
                if nuevo {
                    ex.filtro(0, FType::Low, 900.0, 0.707, 0.0, sr);
                    ex.filtro(1, FType::Low, 200.0 * 10f32.powf(p[3]), 0.707, 0.0, sr);
                    ex.filtro(2, FType::High, 60.0, 0.707, 0.0, sr);
                    ex.filtro(3, FType::Low, 600.0 * 8f32.powf(p[3]), 0.707, 0.0, sr);
                }
                let ke = 1.0 - (-1.0 / (0.01 * sr)).exp();
                for i in 0..n {
                    for k in 0..2 {
                        let x = if k == 0 { l[i] } else { r[i] };
                        let f = ex.bq[0][k].run(x);
                        // la subarmónica cambia de signo cada vez que la onda sube por el cero (cada 2 ciclos = octava abajo)
                        if ex.oct[k][1] <= 0.0 && f > 0.0 {
                            ex.oct[k][0] = -ex.oct[k][0];
                        }
                        ex.oct[k][1] = f;
                        ex.s[k][0] += (f.abs() - ex.s[k][0]) * ke;
                        let sub = ex.bq[1][k].run(ex.oct[k][0] * ex.s[k][0]) * 1.6;
                        // octava arriba: rectificar duplica la frecuencia
                        let h = ex.bq[2][k].run(x.abs());
                        let arriba = ex.bq[3][k].run(h) * 1.4;
                        let y = x * p[2] + sub * p[0] + arriba * p[1];
                        let o = x * (1.0 - mezcla) + y * mezcla;
                        if k == 0 {
                            l[i] = o;
                        } else {
                            r[i] = o;
                        }
                    }
                }
            }
            TipoEfecto::AutoWah => {
                let at = 1.0 - (-1.0 / (0.004 * sr)).exp();
                let re = 1.0 - (-1.0 / ((0.03 + p[3] * 0.4) * sr)).exp();
                let q = 1.0 + p[2] * 8.0;
                let sens = 1.0 + p[0] * 40.0;
                for i in 0..n {
                    let a = (l[i].abs() + r[i].abs()) * 0.5;
                    ex.env[0] += (a - ex.env[0]) * if a > ex.env[0] { at } else { re };
                    if ex.cont % 16 == 0 {
                        let m = (ex.env[0] * sens).min(1.0);
                        let f = 180.0 * 2f32.powf(p[1] * 5.5 * m);
                        for k in 0..2 {
                            let z = ex.bq[0][k];
                            ex.bq[0][k].set(FType::Band, f, q, 0.0, sr);
                            ex.bq[0][k].copy_state(&z);
                        }
                    }
                    ex.cont = ex.cont.wrapping_add(1);
                    // pasa-banda que se mueve, con un poco de la señal original para no perder los graves
                    let yl = ex.bq[0][0].run(l[i]) * (1.5 + q * 0.4) + l[i] * 0.25;
                    let yr = ex.bq[0][1].run(r[i]) * (1.5 + q * 0.4) + r[i] * 0.25;
                    l[i] = l[i] * (1.0 - mezcla) + yl * mezcla;
                    r[i] = r[i] * (1.0 - mezcla) + yr * mezcla;
                }
            }
            TipoEfecto::AutoPan => {
                let pasos = DIVISIONES[div_idx(p[0])].1 * 2.0;
                let inc = pasos_s.max(0.1) / pasos / sr;
                for i in 0..n {
                    self.fase = (self.fase + inc).fract();
                    let s = (self.fase * TAU).sin();
                    let s = if p[2] < 0.5 { s } else { s.signum() * s.abs().powf(0.2) };
                    let pan = (s * p[1]).clamp(-1.0, 1.0);
                    // ganancia de igual potencia
                    let ang = (pan + 1.0) * PI / 4.0;
                    let (gl, gr) = (ang.cos() * 2f32.sqrt(), ang.sin() * 2f32.sqrt());
                    let m = (l[i] + r[i]) * 0.5;
                    let (sl, sr2) = (l[i] * p[3] + m * (1.0 - p[3]), r[i] * p[3] + m * (1.0 - p[3]));
                    l[i] = l[i] * (1.0 - mezcla) + sl * gl * mezcla;
                    r[i] = r[i] * (1.0 - mezcla) + sr2 * gr * mezcla;
                }
            }
            TipoEfecto::DeEsser => {
                if nuevo {
                    ex.filtro(0, FType::High, 3000.0 + p[1] * 7000.0, 0.707, 0.0, sr);
                }
                let umbral = db(-50.0 + p[0] * 45.0);
                let piso = db(-p[2] * 24.0);
                let (at, re) = (1.0 - (-1.0 / (0.0008 * sr)).exp(), 1.0 - (-1.0 / (0.06 * sr)).exp());
                let escuchar = p[3] >= 0.5;
                for i in 0..n {
                    let hl = ex.bq[0][0].run(l[i]);
                    let hr = ex.bq[0][1].run(r[i]);
                    let a = hl.abs().max(hr.abs());
                    ex.env[0] += (a - ex.env[0]) * if a > ex.env[0] { at } else { re };
                    let g = if ex.env[0] > umbral { (umbral / ex.env[0]).powf(0.8).max(piso) } else { 1.0 };
                    let (yl, yr) = if escuchar { (hl * (1.0 - g), hr * (1.0 - g)) } else { (l[i] - hl + hl * g, r[i] - hr + hr * g) };
                    l[i] = l[i] * (1.0 - mezcla) + yl * mezcla;
                    r[i] = r[i] * (1.0 - mezcla) + yr * mezcla;
                }
            }
            TipoEfecto::Doblador => {
                // dos copias con retardo corto que se mueve despacio (desafina un poco) a cada lado
                let base = (0.008 + p[2] * 0.03) * sr;
                let prof = (0.0005 + p[1] * 0.004) * sr;
                let (v1, v2) = ((0.21 + p[3] * 0.5) / sr, (0.33 + p[3] * 0.7) / sr);
                for i in 0..n {
                    let m = (l[i] + r[i]) * 0.5;
                    self.linea.escribir(m, m);
                    ex.fase2[0] = (ex.fase2[0] + v1).fract();
                    ex.fase2[1] = (ex.fase2[1] + v2).fract();
                    let d1 = base + prof * (0.5 + 0.5 * (ex.fase2[0] * TAU).sin());
                    let d2 = base * 1.37 + prof * (0.5 + 0.5 * (ex.fase2[1] * TAU).cos());
                    let a = Linea::leer(&self.linea.l, self.linea.pos, d1);
                    let b = Linea::leer(&self.linea.r, self.linea.pos, d2);
                    let w = p[0];
                    let (cl, cr) = (a * (0.5 + 0.5 * w) + b * (0.5 - 0.5 * w), b * (0.5 + 0.5 * w) + a * (0.5 - 0.5 * w));
                    l[i] = l[i] * (1.0 - mezcla * 0.4) + cl * mezcla * 0.8;
                    r[i] = r[i] * (1.0 - mezcla * 0.4) + cr * mezcla * 0.8;
                }
            }
            TipoEfecto::Shimmer | TipoEfecto::Resorte | TipoEfecto::Sala => {
                let vp = match tipo {
                    TipoEfecto::Shimmer => VerbP { size: 0.6 + p[0] * 0.4, decay: 0.6 + p[1] * 0.4, damp: 0.5 - p[2] * 0.45, predelay_ms: 30.0, width: 1.0, lowcut: 250.0, ret: 1.0 },
                    TipoEfecto::Resorte => VerbP { size: 0.15 + p[0] * 0.35, decay: 0.3 + p[1] * 0.55, damp: 0.35, predelay_ms: 8.0, width: 0.6, lowcut: 300.0, ret: 1.0 },
                    _ => VerbP { size: 0.25, decay: 0.35, damp: 0.4, predelay_ms: 12.0, width: 0.9, lowcut: 150.0, ret: 1.0 },
                };
                if nuevo && tipo == TipoEfecto::Resorte {
                    ex.filtro(0, FType::High, 250.0, 0.7, 0.0, sr);
                    ex.filtro(1, FType::Low, 2000.0 + p[3] * 4500.0, 0.9, 2.0, sr);
                }
                let mezcla = if tipo == TipoEfecto::Sala { p[0] * 0.7 } else { mezcla };
                let oct = p[3];
                let ventana = 0.05 * sr;
                let rebote = 0.55 + p[2] * 0.4;
                let Some(verb) = ex.verb.as_mut() else { return };
                for i in 0..n {
                    let mut m = (l[i] + r[i]) * 0.5;
                    match tipo {
                        TipoEfecto::Shimmer => m += ex.fbk[0],
                        TipoEfecto::Resorte => {
                            // cadena de pasa-todos con realimentación: el «boing» del resorte
                            let d = (0.025 + p[0] * 0.03) * sr;
                            let eco = Linea::leer(&self.linea.l, self.linea.pos, d);
                            let mut y = m + eco * rebote * 0.5;
                            for s in 0..6 {
                                let z = self.ap[0][s];
                                let o = -0.7 * y + z;
                                self.ap[0][s] = y + 0.7 * o;
                                y = o;
                            }
                            self.linea.escribir(y, y);
                            let h = ex.bq[0][0].run(y);
                            m = ex.bq[1][0].run(h) * 0.7 + m * 0.3;
                        }
                        _ => {}
                    }
                    let (a, b) = verb.run(m, &vp);
                    let (a, b) = (a * 2.5, b * 2.5);
                    if tipo == TipoEfecto::Shimmer {
                        // la cola pasa por un desplazador de tono (+12) y vuelve a entrar
                        let s = (a + b) * 0.5;
                        self.linea.escribir(s, s);
                        self.fase = (self.fase + (1.0 - 2.0) / ventana).rem_euclid(1.0);
                        let q = (self.fase + 0.5).fract();
                        let g1 = (PI * self.fase).sin().powi(2);
                        let g2 = (PI * q).sin().powi(2);
                        let w = Linea::leer(&self.linea.l, self.linea.pos, self.fase * ventana + 1.0) * g1 + Linea::leer(&self.linea.l, self.linea.pos, q * ventana + 1.0) * g2;
                        ex.fbk[0] = (w * oct * 0.55).clamp(-2.0, 2.0);
                    }
                    l[i] = l[i] * (1.0 - mezcla * 0.3) + a * mezcla;
                    r[i] = r[i] * (1.0 - mezcla * 0.3) + b * mezcla;
                }
            }
            TipoEfecto::Grave | TipoEfecto::Brillo | TipoEfecto::Calido => {
                let k = p[0];
                if nuevo {
                    match tipo {
                        TipoEfecto::Grave => {
                            ex.filtro(0, FType::LowShelf, 90.0, 0.7, k * 10.0, sr);
                            ex.filtro(1, FType::Low, 120.0, 0.707, 0.0, sr);
                        }
                        TipoEfecto::Brillo => {
                            ex.filtro(0, FType::HighShelf, 5000.0, 0.7, k * 9.0, sr);
                            ex.filtro(1, FType::High, 3000.0, 0.707, 0.0, sr);
                        }
                        _ => {
                            ex.filtro(0, FType::LowShelf, 200.0, 0.7, k * 3.0, sr);
                            ex.filtro(1, FType::Low, 14000.0 - k * 7000.0, 0.707, 0.0, sr);
                        }
                    }
                }
                for i in 0..n {
                    for c in 0..2 {
                        let x = if c == 0 { l[i] } else { r[i] };
                        let y = match tipo {
                            TipoEfecto::Grave => {
                                let sub = (ex.bq[1][c].run(x) * 3.0).tanh() * k * 0.3;
                                ex.bq[0][c].run(x) + sub
                            }
                            TipoEfecto::Brillo => {
                                let h = (ex.bq[1][c].run(x) * 4.0).tanh() * k * 0.15;
                                ex.bq[0][c].run(x) + h
                            }
                            _ => {
                                let g = 1.0 + k * 3.0;
                                let s = valvula(x * g, 0.1) / (1.0 + k * 1.6);
                                let h = ex.bq[0][c].run(s);
                                ex.bq[1][c].run(h)
                            }
                        };
                        if c == 0 {
                            l[i] = y;
                        } else {
                            r[i] = y;
                        }
                    }
                }
            }
            TipoEfecto::Pegada => {
                let k = p[0];
                if nuevo {
                    ex.filtro(0, FType::LowShelf, 100.0, 0.7, k * 3.0, sr);
                }
                let c = |ms: f32| 1.0 - (-1.0 / (ms * 0.001 * sr)).exp();
                let (fa, fr, la, lr) = (c(1.0), c(50.0), c(20.0), c(200.0));
                for i in 0..n {
                    let a = l[i].abs().max(r[i].abs());
                    ex.env[0] += (a - ex.env[0]) * if a > ex.env[0] { fa } else { fr };
                    ex.env[1] += (a - ex.env[1]) * if a > ex.env[1] { la } else { lr };
                    // el golpe es cuando la envolvente rápida le gana a la lenta
                    let t = (ex.env[0] / ex.env[1].max(1e-5) - 1.0).max(0.0);
                    let g = (1.0 + k * 3.0 * t).min(4.0);
                    l[i] = ex.bq[0][0].run(l[i] * g);
                    r[i] = ex.bq[0][1].run(r[i] * g);
                }
            }
            TipoEfecto::Nivelador => {
                let k = p[0];
                let umbral_db = -10.0 - k * 20.0;
                let razon = 2.0 + k * 4.0;
                let comp = -umbral_db * (1.0 - 1.0 / razon) * 0.5;
                let (at, re) = (1.0 - (-1.0 / (0.01 * sr)).exp(), 1.0 - (-1.0 / (0.15 * sr)).exp());
                for i in 0..n {
                    let a = l[i].abs().max(r[i].abs());
                    ex.env[0] += (a - ex.env[0]) * if a > ex.env[0] { at } else { re };
                    let d = 20.0 * ex.env[0].max(1e-6).log10();
                    let red = if d > umbral_db { (d - umbral_db) * (1.0 - 1.0 / razon) } else { 0.0 };
                    let g = db(comp - red);
                    l[i] *= g;
                    r[i] *= g;
                }
            }
            TipoEfecto::Eco => {
                // eco en corchea con puntillo, con repeticiones más oscuras
                let k = p[0];
                let d = (3.0 / pasos_s.max(0.1) * sr).min(self.linea.l.len() as f32 - 4.0);
                let fb = 0.25 + k * 0.25;
                let kl = 1.0 - (-TAU * 4500.0 / sr).exp();
                for i in 0..n {
                    let wl = Linea::leer(&self.linea.l, self.linea.pos, d);
                    let wr = Linea::leer(&self.linea.r, self.linea.pos, d);
                    ex.s[0][0] += (wl - ex.s[0][0]) * kl;
                    ex.s[1][0] += (wr - ex.s[1][0]) * kl;
                    self.linea.escribir(l[i] + ex.s[1][0] * fb, r[i] + ex.s[0][0] * fb);
                    l[i] += ex.s[0][0] * k * 0.6;
                    r[i] += ex.s[1][0] * k * 0.6;
                }
            }
            _ => {}
        }
    }
}

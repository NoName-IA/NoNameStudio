//! Laboratorio de sonido: sintetizador de módulos unidos con cables.
//!
//! Un **parche** es una lista de módulos (osciladores, filtros, envolventes…) y los cables que unen
//! la salida de uno con la entrada de otro. Se guarda en el canal (`Channel::lab`) y cada nota que
//! toca el canal arma su propia voz (`VozLab`) con una copia de los módulos, así las notas suenan
//! independientes (polifonía). Los cables que dan la vuelta (realimentación) leen la muestra anterior.
use crate::dsp::Rng;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// Clases de módulo. Se agregan al final para no cambiar los proyectos guardados.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TipoMod {
    Teclado,
    Oscilador,
    Lfo,
    Envolvente,
    Filtro,
    Amplificador,
    Mezclador,
    Distorsion,
    Eco,
    Salida,
}

/// Una perilla de un módulo.
pub struct Perilla {
    pub nombre: &'static str,
    pub min: f32,
    pub max: f32,
    pub def: f32,
    /// opciones con nombre (la perilla elige entre ellas: 0, 1, 2…)
    pub opciones: &'static [&'static str],
    /// escala logarítmica (tiempos y frecuencias)
    pub log: bool,
    /// valor entero (octavas, semitonos)
    pub entero: bool,
    pub unidad: &'static str,
}

const fn p(nombre: &'static str, min: f32, max: f32, def: f32, unidad: &'static str) -> Perilla {
    Perilla { nombre, min, max, def, opciones: &[], log: false, entero: false, unidad }
}
const fn plog(nombre: &'static str, min: f32, max: f32, def: f32, unidad: &'static str) -> Perilla {
    Perilla { nombre, min, max, def, opciones: &[], log: true, entero: false, unidad }
}
const fn pent(nombre: &'static str, min: f32, max: f32, def: f32) -> Perilla {
    Perilla { nombre, min, max, def, opciones: &[], log: false, entero: true, unidad: "" }
}
const fn popc(nombre: &'static str, opciones: &'static [&'static str], def: f32) -> Perilla {
    Perilla { nombre, min: 0.0, max: (opciones.len() - 1) as f32, def, opciones, log: false, entero: true, unidad: "" }
}

const ONDAS_OSC: &[&str] = &["Seno", "Triángulo", "Sierra", "Cuadrada", "Ruido"];
const ONDAS_LFO: &[&str] = &["Seno", "Triángulo", "Sierra", "Cuadrada", "Azar"];
const TIPOS_FILTRO: &[&str] = &["Paso bajo", "Paso alto", "Paso banda"];
const TIPOS_DIST: &[&str] = &["Suave", "Dura", "Plegado"];

const PER_TECLADO: &[Perilla] = &[];
const PER_OSC: &[Perilla] = &[
    popc("Onda", ONDAS_OSC, 2.0),
    pent("Octava", -3.0, 3.0, 0.0),
    pent("Semitonos", -12.0, 12.0, 0.0),
    p("Fino", -50.0, 50.0, 0.0, "ct"),
    p("Ancho", 0.05, 0.95, 0.5, ""),
    p("Mod", 0.0, 1.0, 0.0, ""),
    p("Nivel", 0.0, 1.0, 0.8, ""),
];
const PER_LFO: &[Perilla] = &[popc("Onda", ONDAS_LFO, 0.0), plog("Velocidad", 0.05, 20.0, 4.0, "Hz"), p("Cantidad", 0.0, 1.0, 0.5, "")];
const PER_ENV: &[Perilla] = &[
    plog("Ataque", 0.001, 5.0, 0.005, "s"),
    plog("Caída", 0.005, 5.0, 0.3, "s"),
    p("Sostén", 0.0, 1.0, 0.7, ""),
    plog("Relajación", 0.005, 8.0, 0.3, "s"),
];
const PER_FILTRO: &[Perilla] = &[
    popc("Tipo", TIPOS_FILTRO, 0.0),
    plog("Corte", 20.0, 18000.0, 2000.0, "Hz"),
    p("Resonancia", 0.0, 1.0, 0.2, ""),
    p("Mod", 0.0, 1.0, 0.0, ""),
    p("Seguir tecla", 0.0, 1.0, 0.0, ""),
];
const PER_AMP: &[Perilla] = &[p("Nivel", 0.0, 2.0, 1.0, "")];
const PER_MEZ: &[Perilla] = &[p("1", 0.0, 1.0, 0.8, ""), p("2", 0.0, 1.0, 0.8, ""), p("3", 0.0, 1.0, 0.8, ""), p("4", 0.0, 1.0, 0.8, "")];
const PER_DIST: &[Perilla] = &[popc("Tipo", TIPOS_DIST, 0.0), plog("Empuje", 1.0, 40.0, 3.0, ""), p("Mezcla", 0.0, 1.0, 1.0, "")];
const PER_ECO: &[Perilla] = &[plog("Tiempo", 0.02, 0.75, 0.3, "s"), p("Repeticiones", 0.0, 0.9, 0.35, ""), p("Mezcla", 0.0, 1.0, 0.3, "")];
const PER_SALIDA: &[Perilla] = &[p("Volumen", 0.0, 1.0, 0.6, "")];

impl TipoMod {
    pub const TODOS: [TipoMod; 10] = [
        TipoMod::Oscilador,
        TipoMod::Lfo,
        TipoMod::Envolvente,
        TipoMod::Filtro,
        TipoMod::Amplificador,
        TipoMod::Mezclador,
        TipoMod::Distorsion,
        TipoMod::Eco,
        TipoMod::Teclado,
        TipoMod::Salida,
    ];
    pub fn nombre(self) -> &'static str {
        match self {
            TipoMod::Teclado => "Teclado",
            TipoMod::Oscilador => "Oscilador",
            TipoMod::Lfo => "LFO",
            TipoMod::Envolvente => "Envolvente",
            TipoMod::Filtro => "Filtro",
            TipoMod::Amplificador => "Amplificador",
            TipoMod::Mezclador => "Mezclador",
            TipoMod::Distorsion => "Distorsión",
            TipoMod::Eco => "Eco",
            TipoMod::Salida => "Salida",
        }
    }
    pub fn ayuda(self) -> &'static str {
        match self {
            TipoMod::Teclado => "La nota que tocas: su altura (para que un filtro la siga), si está apretada y con qué fuerza.",
            TipoMod::Oscilador => "Genera el sonido: seno, triángulo, sierra, cuadrada o ruido. Sigue la nota sola. «Mod tono» cambia su altura (vibrato, FM).",
            TipoMod::Lfo => "Onda lenta para mover otras perillas: vibrato, trémolo, filtro que respira.",
            TipoMod::Envolvente => "Forma de la nota en el tiempo: ataque, caída, sostén y relajación (sale de 0 a 1).",
            TipoMod::Filtro => "Quita graves o agudos. «Mod corte» lo abre y lo cierra con una envolvente o un LFO.",
            TipoMod::Amplificador => "Sube o baja el volumen de lo que entra según «Control» (una envolvente, un LFO…).",
            TipoMod::Mezclador => "Junta hasta cuatro señales en una.",
            TipoMod::Distorsion => "Ensucia el sonido: suave, dura o plegada.",
            TipoMod::Eco => "Repite el sonido como un eco.",
            TipoMod::Salida => "Lo que llega acá es lo que se escucha.",
        }
    }
    pub fn entradas(self) -> &'static [&'static str] {
        match self {
            TipoMod::Teclado | TipoMod::Lfo | TipoMod::Envolvente => &[],
            TipoMod::Oscilador => &["Mod tono", "Nivel"],
            TipoMod::Filtro => &["Audio", "Mod corte"],
            TipoMod::Amplificador => &["Audio", "Control"],
            TipoMod::Mezclador => &["1", "2", "3", "4"],
            TipoMod::Distorsion | TipoMod::Eco | TipoMod::Salida => &["Audio"],
        }
    }
    pub fn salidas(self) -> &'static [&'static str] {
        match self {
            TipoMod::Teclado => &["Tono", "Puerta", "Fuerza"],
            TipoMod::Salida => &[],
            _ => &["Salida"],
        }
    }
    pub fn perillas(self) -> &'static [Perilla] {
        match self {
            TipoMod::Teclado => PER_TECLADO,
            TipoMod::Oscilador => PER_OSC,
            TipoMod::Lfo => PER_LFO,
            TipoMod::Envolvente => PER_ENV,
            TipoMod::Filtro => PER_FILTRO,
            TipoMod::Amplificador => PER_AMP,
            TipoMod::Mezclador => PER_MEZ,
            TipoMod::Distorsion => PER_DIST,
            TipoMod::Eco => PER_ECO,
            TipoMod::Salida => PER_SALIDA,
        }
    }
    /// Valor de una entrada sin cable (el «Nivel» del oscilador y el «Control» del amplificador valen 1).
    fn entrada_libre(self, i: usize) -> f32 {
        match (self, i) {
            (TipoMod::Oscilador, 1) | (TipoMod::Amplificador, 1) => 1.0,
            _ => 0.0,
        }
    }
    /// Color del módulo (fuentes cálidas, procesos fríos).
    pub fn color(self) -> [u8; 3] {
        match self {
            TipoMod::Teclado => [150, 150, 160],
            TipoMod::Oscilador => [240, 96, 84],
            TipoMod::Lfo => [236, 168, 64],
            TipoMod::Envolvente => [226, 206, 84],
            TipoMod::Filtro => [70, 196, 214],
            TipoMod::Amplificador => [96, 200, 130],
            TipoMod::Mezclador => [130, 150, 236],
            TipoMod::Distorsion => [226, 100, 170],
            TipoMod::Eco => [160, 120, 236],
            TipoMod::Salida => [235, 235, 235],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Modulo {
    pub id: u32,
    pub tipo: TipoMod,
    /// lugar en el lienzo
    pub x: f32,
    pub y: f32,
    /// valores de las perillas, en el orden de `TipoMod::perillas`
    pub v: Vec<f32>,
}

impl Modulo {
    pub fn nuevo(id: u32, tipo: TipoMod, x: f32, y: f32) -> Modulo {
        Modulo { id, tipo, x, y, v: tipo.perillas().iter().map(|p| p.def).collect() }
    }
    pub fn val(&self, i: usize) -> f32 {
        self.v.get(i).copied().unwrap_or_else(|| self.tipo.perillas().get(i).map(|p| p.def).unwrap_or(0.0))
    }
}

/// Cable de la salida `de.1` del módulo `de.0` a la entrada `a.1` del módulo `a.0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cable {
    pub de: (u32, u8),
    pub a: (u32, u8),
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Parche {
    pub nombre: String,
    pub modulos: Vec<Modulo>,
    pub cables: Vec<Cable>,
}

/// Nombres de los sonidos de fábrica (en el orden de `Parche::fabrica`).
pub const SONIDOS: [&str; 8] = ["Inicial", "Bajo ácido", "Pad que respira", "Campana FM", "Lead con vibrato", "Pluck", "Bombo sintético", "Viento"];

impl Parche {
    pub fn modulo(&self, id: u32) -> Option<&Modulo> {
        self.modulos.iter().find(|m| m.id == id)
    }
    pub fn modulo_mut(&mut self, id: u32) -> Option<&mut Modulo> {
        self.modulos.iter_mut().find(|m| m.id == id)
    }
    pub fn id_libre(&self) -> u32 {
        self.modulos.iter().map(|m| m.id).max().unwrap_or(0) + 1
    }
    pub fn agregar(&mut self, tipo: TipoMod, x: f32, y: f32) -> u32 {
        let id = self.id_libre();
        self.modulos.push(Modulo::nuevo(id, tipo, x, y));
        id
    }
    pub fn quitar(&mut self, id: u32) {
        self.modulos.retain(|m| m.id != id);
        self.cables.retain(|c| c.de.0 != id && c.a.0 != id);
    }
    /// Une una salida con una entrada (una entrada recibe un solo cable: el nuevo reemplaza al que había).
    pub fn conectar(&mut self, de: (u32, u8), a: (u32, u8)) {
        if de.0 == a.0 && self.modulo(de.0).is_some_and(|m| m.tipo != TipoMod::Eco) {
            // un módulo contra sí mismo solo tiene sentido con un eco; si no, se ignora
            return;
        }
        self.cables.retain(|c| c.a != a);
        self.cables.push(Cable { de, a });
    }
    /// Sonido de fábrica número `i` (ver `SONIDOS`).
    pub fn fabrica(i: usize) -> Parche {
        let mut p = Parche { nombre: SONIDOS.get(i).unwrap_or(&"Inicial").to_string(), ..Default::default() };
        // atajos para armar: módulo con perillas y cable
        fn m(p: &mut Parche, t: TipoMod, x: f32, y: f32, v: &[(usize, f32)]) -> u32 {
            let id = p.agregar(t, x, y);
            let md = p.modulo_mut(id).unwrap();
            for &(k, val) in v {
                md.v[k] = val;
            }
            id
        }
        fn c(p: &mut Parche, de: u32, a: u32, entrada: u8) {
            p.conectar((de, 0), (a, entrada));
        }
        match i {
            1 => {
                let o = m(&mut p, TipoMod::Oscilador, 40.0, 40.0, &[(0, 2.0), (1, -1.0)]);
                let ef = m(&mut p, TipoMod::Envolvente, 40.0, 260.0, &[(0, 0.002), (1, 0.18), (2, 0.0), (3, 0.12)]);
                let f = m(&mut p, TipoMod::Filtro, 300.0, 40.0, &[(1, 260.0), (2, 0.82), (3, 0.55), (4, 0.3)]);
                let ea = m(&mut p, TipoMod::Envolvente, 300.0, 260.0, &[(0, 0.002), (1, 0.4), (2, 0.6), (3, 0.08)]);
                let a = m(&mut p, TipoMod::Amplificador, 560.0, 40.0, &[]);
                let d = m(&mut p, TipoMod::Distorsion, 560.0, 220.0, &[(1, 3.5), (2, 0.7)]);
                let s = m(&mut p, TipoMod::Salida, 800.0, 120.0, &[(0, 0.5)]);
                c(&mut p, o, f, 0);
                c(&mut p, ef, f, 1);
                c(&mut p, f, a, 0);
                c(&mut p, ea, a, 1);
                c(&mut p, a, d, 0);
                c(&mut p, d, s, 0);
            }
            2 => {
                let o1 = m(&mut p, TipoMod::Oscilador, 40.0, 20.0, &[(0, 2.0), (3, -9.0), (6, 0.6)]);
                let o2 = m(&mut p, TipoMod::Oscilador, 40.0, 240.0, &[(0, 2.0), (3, 9.0), (6, 0.6)]);
                let mz = m(&mut p, TipoMod::Mezclador, 290.0, 20.0, &[]);
                let l = m(&mut p, TipoMod::Lfo, 290.0, 250.0, &[(1, 0.25), (2, 0.6)]);
                let f = m(&mut p, TipoMod::Filtro, 520.0, 20.0, &[(1, 900.0), (2, 0.3), (3, 0.35)]);
                let e = m(&mut p, TipoMod::Envolvente, 520.0, 250.0, &[(0, 0.9), (1, 1.0), (2, 0.85), (3, 1.6)]);
                let a = m(&mut p, TipoMod::Amplificador, 760.0, 20.0, &[]);
                let ec = m(&mut p, TipoMod::Eco, 760.0, 200.0, &[(0, 0.38), (1, 0.45), (2, 0.3)]);
                let s = m(&mut p, TipoMod::Salida, 1000.0, 120.0, &[(0, 0.5)]);
                c(&mut p, o1, mz, 0);
                c(&mut p, o2, mz, 1);
                c(&mut p, mz, f, 0);
                c(&mut p, l, f, 1);
                c(&mut p, f, a, 0);
                c(&mut p, e, a, 1);
                c(&mut p, a, ec, 0);
                c(&mut p, ec, s, 0);
            }
            3 => {
                // FM: un seno modula la altura de otro (relación 3,5 → sonido de campana)
                let om = m(&mut p, TipoMod::Oscilador, 40.0, 20.0, &[(0, 0.0), (1, 1.0), (2, 10.0), (6, 1.0)]);
                let em = m(&mut p, TipoMod::Envolvente, 40.0, 250.0, &[(0, 0.001), (1, 1.2), (2, 0.0), (3, 1.0)]);
                let am = m(&mut p, TipoMod::Amplificador, 290.0, 20.0, &[(0, 1.0)]);
                let oc = m(&mut p, TipoMod::Oscilador, 520.0, 20.0, &[(0, 0.0), (5, 0.35)]);
                let ec = m(&mut p, TipoMod::Envolvente, 520.0, 250.0, &[(0, 0.001), (1, 2.6), (2, 0.0), (3, 2.0)]);
                let a = m(&mut p, TipoMod::Amplificador, 760.0, 20.0, &[]);
                let s = m(&mut p, TipoMod::Salida, 990.0, 100.0, &[(0, 0.55)]);
                c(&mut p, om, am, 0);
                c(&mut p, em, am, 1);
                c(&mut p, am, oc, 0);
                c(&mut p, oc, a, 0);
                c(&mut p, ec, a, 1);
                c(&mut p, a, s, 0);
            }
            4 => {
                let l = m(&mut p, TipoMod::Lfo, 40.0, 20.0, &[(1, 5.5), (2, 0.25)]);
                let o = m(&mut p, TipoMod::Oscilador, 280.0, 20.0, &[(0, 3.0), (4, 0.35), (5, 0.05)]);
                let f = m(&mut p, TipoMod::Filtro, 520.0, 20.0, &[(1, 3200.0), (2, 0.25), (4, 0.5)]);
                let e = m(&mut p, TipoMod::Envolvente, 520.0, 250.0, &[(0, 0.01), (1, 0.4), (2, 0.8), (3, 0.25)]);
                let a = m(&mut p, TipoMod::Amplificador, 760.0, 20.0, &[]);
                let ec = m(&mut p, TipoMod::Eco, 760.0, 200.0, &[(0, 0.28), (1, 0.3), (2, 0.22)]);
                let s = m(&mut p, TipoMod::Salida, 1000.0, 100.0, &[(0, 0.45)]);
                c(&mut p, l, o, 0);
                c(&mut p, o, f, 0);
                c(&mut p, f, a, 0);
                c(&mut p, e, a, 1);
                c(&mut p, a, ec, 0);
                c(&mut p, ec, s, 0);
            }
            5 => {
                let o1 = m(&mut p, TipoMod::Oscilador, 40.0, 20.0, &[(0, 2.0), (6, 0.7)]);
                let o2 = m(&mut p, TipoMod::Oscilador, 40.0, 240.0, &[(0, 3.0), (1, 1.0), (6, 0.35)]);
                let mz = m(&mut p, TipoMod::Mezclador, 280.0, 20.0, &[]);
                let ef = m(&mut p, TipoMod::Envolvente, 280.0, 260.0, &[(0, 0.001), (1, 0.22), (2, 0.0), (3, 0.2)]);
                let f = m(&mut p, TipoMod::Filtro, 520.0, 20.0, &[(1, 600.0), (2, 0.35), (3, 0.6), (4, 0.6)]);
                let ea = m(&mut p, TipoMod::Envolvente, 520.0, 260.0, &[(0, 0.001), (1, 0.45), (2, 0.0), (3, 0.3)]);
                let a = m(&mut p, TipoMod::Amplificador, 760.0, 20.0, &[]);
                let s = m(&mut p, TipoMod::Salida, 990.0, 100.0, &[(0, 0.55)]);
                c(&mut p, o1, mz, 0);
                c(&mut p, o2, mz, 1);
                c(&mut p, mz, f, 0);
                c(&mut p, ef, f, 1);
                c(&mut p, f, a, 0);
                c(&mut p, ea, a, 1);
                c(&mut p, a, s, 0);
            }
            6 => {
                // la envolvente rápida baja la altura del seno: el golpe del bombo
                let ep = m(&mut p, TipoMod::Envolvente, 40.0, 20.0, &[(0, 0.001), (1, 0.06), (2, 0.0), (3, 0.05)]);
                let o = m(&mut p, TipoMod::Oscilador, 280.0, 20.0, &[(0, 0.0), (1, -2.0), (5, 0.7), (6, 1.0)]);
                let ea = m(&mut p, TipoMod::Envolvente, 280.0, 260.0, &[(0, 0.001), (1, 0.45), (2, 0.0), (3, 0.25)]);
                let a = m(&mut p, TipoMod::Amplificador, 520.0, 20.0, &[]);
                let d = m(&mut p, TipoMod::Distorsion, 520.0, 220.0, &[(0, 0.0), (1, 2.0), (2, 0.6)]);
                let s = m(&mut p, TipoMod::Salida, 760.0, 100.0, &[(0, 0.7)]);
                c(&mut p, ep, o, 0);
                c(&mut p, o, a, 0);
                c(&mut p, ea, a, 1);
                c(&mut p, a, d, 0);
                c(&mut p, d, s, 0);
            }
            7 => {
                let o = m(&mut p, TipoMod::Oscilador, 40.0, 20.0, &[(0, 4.0), (6, 0.8)]);
                let l = m(&mut p, TipoMod::Lfo, 40.0, 250.0, &[(0, 4.0), (1, 0.6), (2, 0.8)]);
                let f = m(&mut p, TipoMod::Filtro, 290.0, 20.0, &[(0, 2.0), (1, 900.0), (2, 0.85), (3, 0.3), (4, 1.0)]);
                let e = m(&mut p, TipoMod::Envolvente, 290.0, 250.0, &[(0, 0.6), (1, 0.5), (2, 0.9), (3, 1.2)]);
                let a = m(&mut p, TipoMod::Amplificador, 530.0, 20.0, &[]);
                let ec = m(&mut p, TipoMod::Eco, 530.0, 200.0, &[(0, 0.5), (1, 0.5), (2, 0.35)]);
                let s = m(&mut p, TipoMod::Salida, 770.0, 100.0, &[(0, 0.6)]);
                c(&mut p, o, f, 0);
                c(&mut p, l, f, 1);
                c(&mut p, f, a, 0);
                c(&mut p, e, a, 1);
                c(&mut p, a, ec, 0);
                c(&mut p, ec, s, 0);
            }
            _ => {
                let o = m(&mut p, TipoMod::Oscilador, 40.0, 40.0, &[]);
                let f = m(&mut p, TipoMod::Filtro, 290.0, 40.0, &[(1, 2400.0), (2, 0.3)]);
                let e = m(&mut p, TipoMod::Envolvente, 290.0, 270.0, &[]);
                let a = m(&mut p, TipoMod::Amplificador, 530.0, 40.0, &[]);
                let s = m(&mut p, TipoMod::Salida, 770.0, 120.0, &[]);
                c(&mut p, o, f, 0);
                c(&mut p, f, a, 0);
                c(&mut p, e, a, 1);
                c(&mut p, a, s, 0);
            }
        }
        p
    }

    /// Cuánto puede seguir sonando una nota después de soltarla (segundos, con tope).
    pub fn cola(&self) -> f32 {
        let mut c: f32 = 0.01;
        let mut hay_env = false;
        for m in &self.modulos {
            match m.tipo {
                TipoMod::Envolvente => {
                    hay_env = true;
                    c = c.max(m.val(3) * 1.2);
                }
                TipoMod::Eco => {
                    let fb = m.val(1).clamp(0.0, 0.9);
                    // repeticiones hasta bajar a -60 dB
                    let n = if fb > 0.01 { (-6.9 / fb.ln()).min(40.0) } else { 1.0 };
                    c += m.val(0) * n;
                }
                _ => {}
            }
        }
        if !hay_env {
            c = c.max(0.02);
        }
        c.min(12.0)
    }
}

// ---------------------------------------------------------------- voz

const LIBRE: u32 = u32::MAX;

enum Estado {
    Nada,
    Osc { ph: f32, rng: Rng },
    Lfo { ph: f32, val: f32, rng: Rng },
    Env { nivel: f32, suelto_desde: f32 },
    Filtro { ic1: f32, ic2: f32 },
    Eco { buf: Vec<f32>, pos: usize },
}

struct Nodo {
    tipo: TipoMod,
    v: [f32; 8],
    ent: [u32; 4],
    sal: u32,
    est: Estado,
}

/// Una nota del parche sonando.
pub struct VozLab {
    nodos: Vec<Nodo>,
    sal: Vec<f32>,
    /// casilla con lo que llega a la Salida (None = el parche no tiene Salida conectada)
    fin: Option<(u32, f32)>,
    m: f32,
    vel: f32,
    sr: f32,
}

impl VozLab {
    pub fn new(p: &Parche, m: f32, vel: f32, seed: u32, sr: f32) -> VozLab {
        // orden de cálculo: primero los que no dependen de nadie (si hay vueltas, en el orden del parche)
        let n = p.modulos.len();
        let idx = |id: u32| p.modulos.iter().position(|m| m.id == id);
        let mut pend: Vec<usize> = vec![0; n];
        for c in &p.cables {
            if let (Some(_), Some(b)) = (idx(c.de.0), idx(c.a.0)) {
                if c.de.0 != c.a.0 {
                    pend[b] += 1;
                }
            }
        }
        let mut orden = vec![];
        let mut hecho = vec![false; n];
        loop {
            let Some(i) = (0..n).find(|&i| !hecho[i] && pend[i] == 0).or_else(|| (0..n).find(|&i| !hecho[i])) else { break };
            hecho[i] = true;
            orden.push(i);
            for c in p.cables.iter().filter(|c| c.de.0 == p.modulos[i].id && c.a.0 != c.de.0) {
                if let Some(b) = idx(c.a.0) {
                    pend[b] = pend[b].saturating_sub(1);
                }
            }
        }
        // casillas de salida: cada módulo ocupa tantas como salidas tiene
        let mut base = vec![0u32; n];
        let mut total = 0u32;
        for (i, md) in p.modulos.iter().enumerate() {
            base[i] = total;
            total += md.tipo.salidas().len().max(1) as u32;
        }
        let mut rng = Rng(seed | 1);
        let mut nodos = vec![];
        let mut fin = None;
        for &i in &orden {
            let md = &p.modulos[i];
            let mut v = [0.0f32; 8];
            for (k, x) in v.iter_mut().enumerate().take(md.tipo.perillas().len()) {
                *x = md.val(k);
            }
            let mut ent = [LIBRE; 4];
            for c in p.cables.iter().filter(|c| c.a.0 == md.id) {
                if let Some(j) = idx(c.de.0) {
                    let s = (c.de.1 as usize).min(p.modulos[j].tipo.salidas().len().saturating_sub(1));
                    if (c.a.1 as usize) < 4 {
                        ent[c.a.1 as usize] = base[j] + s as u32;
                    }
                }
            }
            let est = match md.tipo {
                TipoMod::Oscilador => Estado::Osc { ph: rng.unit(), rng: Rng(rng.0 ^ 0x9E37_79B9 | 1) },
                TipoMod::Lfo => Estado::Lfo { ph: 0.0, val: 0.0, rng: Rng(rng.0.rotate_left(7) | 1) },
                TipoMod::Envolvente => Estado::Env { nivel: 0.0, suelto_desde: -1.0 },
                TipoMod::Filtro => Estado::Filtro { ic1: 0.0, ic2: 0.0 },
                TipoMod::Eco => Estado::Eco { buf: vec![0.0; (sr * 0.76) as usize + 2], pos: 0 },
                _ => Estado::Nada,
            };
            if md.tipo == TipoMod::Salida && fin.is_none() {
                fin = Some((ent[0], v[0]));
            }
            nodos.push(Nodo { tipo: md.tipo, v, ent, sal: base[i], est });
            rng.next();
        }
        VozLab { nodos, sal: vec![0.0; total as usize], fin, m, vel, sr }
    }

    /// Siguiente muestra. `t` = segundos desde que empezó la nota, `len` = cuándo se suelta.
    #[inline]
    pub fn next(&mut self, t: f32, len: f32) -> f32 {
        let sr = self.sr;
        let dt = 1.0 / sr;
        let apretada = t < len;
        let m = self.m;
        let vel = self.vel;
        for k in 0..self.nodos.len() {
            let (tipo, v, ent, base) = {
                let n = &self.nodos[k];
                (n.tipo, n.v, n.ent, n.sal as usize)
            };
            let e = |i: usize| -> f32 { if ent[i] == LIBRE { tipo.entrada_libre(i) } else { self.sal[ent[i] as usize] } };
            let (e0, e1, e2, e3) = (e(0), e(1), e(2), e(3));
            let n = &mut self.nodos[k];
            let out = match (tipo, &mut n.est) {
                (TipoMod::Teclado, _) => {
                    self.sal[base + 1] = if apretada { 1.0 } else { 0.0 };
                    self.sal[base + 2] = vel;
                    (m - 60.0) / 12.0
                }
                (TipoMod::Oscilador, Estado::Osc { ph, rng }) => {
                    let semis = v[1] * 12.0 + v[2] + v[3] / 100.0 + e0 * v[5] * 48.0;
                    let f = (crate::dsp::mtof(m) * 2f32.powf(semis / 12.0)).clamp(0.1, sr * 0.45);
                    let dph = f * dt;
                    let x = *ph;
                    *ph += dph;
                    if *ph >= 1.0 {
                        *ph -= ph.floor();
                    }
                    let s = match v[0] as i32 {
                        0 => (x * TAU).sin(),
                        1 => 1.0 - 4.0 * (x - 0.5).abs(),
                        2 => 2.0 * x - 1.0 - poly_blep(x, dph),
                        3 => {
                            let w = v[4].clamp(0.05, 0.95);
                            let mut s = if x < w { 1.0 } else { -1.0 };
                            s += poly_blep(x, dph);
                            s -= poly_blep((x - w + 1.0).fract(), dph);
                            s
                        }
                        _ => rng.next(),
                    };
                    s * v[6] * e1
                }
                (TipoMod::Lfo, Estado::Lfo { ph, val, rng }) => {
                    let x = *ph;
                    *ph += v[1] * dt;
                    if *ph >= 1.0 {
                        *ph -= ph.floor();
                        *val = rng.next();
                    }
                    let s = match v[0] as i32 {
                        0 => (x * TAU).sin(),
                        1 => 1.0 - 4.0 * (x - 0.5).abs(),
                        2 => 1.0 - 2.0 * x,
                        3 => {
                            if x < 0.5 {
                                1.0
                            } else {
                                -1.0
                            }
                        }
                        _ => *val,
                    };
                    s * v[2]
                }
                (TipoMod::Envolvente, Estado::Env { nivel, suelto_desde }) => {
                    let (a, d, s, r) = (v[0].max(1e-4), v[1].max(1e-4), v[2].clamp(0.0, 1.0), v[3].max(1e-4));
                    if apretada {
                        if t < a {
                            *nivel += (1.0 - *nivel) * (dt / (a - t + dt)).min(1.0);
                        } else {
                            // caída exponencial hasta el sostén
                            let k = 1.0 - (-dt * 4.6 / d).exp();
                            *nivel += (s - *nivel) * k;
                        }
                    } else {
                        if *suelto_desde < 0.0 {
                            *suelto_desde = t;
                        }
                        let k = 1.0 - (-dt * 6.9 / r).exp();
                        *nivel -= *nivel * k;
                    }
                    *nivel
                }
                (TipoMod::Filtro, Estado::Filtro { ic1, ic2 }) => {
                    let oct = e1 * v[3] * 6.0 + v[4] * (m - 60.0) / 12.0;
                    let fc = (v[1] * 2f32.powf(oct)).clamp(20.0, sr * 0.45);
                    // filtro de estado variable (Simper / Cytomic): estable al moverlo rápido
                    let g = (PI * fc / sr).tan();
                    let kq = 2.0 - 1.96 * v[2].clamp(0.0, 1.0);
                    let a1 = 1.0 / (1.0 + g * (g + kq));
                    let a2 = g * a1;
                    let a3 = g * a2;
                    let v3 = e0 - *ic2;
                    let v1 = a1 * *ic1 + a2 * v3;
                    let v2 = *ic2 + a2 * *ic1 + a3 * v3;
                    *ic1 = 2.0 * v1 - *ic1;
                    *ic2 = 2.0 * v2 - *ic2;
                    if !ic1.is_finite() || !ic2.is_finite() {
                        *ic1 = 0.0;
                        *ic2 = 0.0;
                    }
                    match v[0] as i32 {
                        0 => v2,
                        1 => e0 - kq * v1 - v2,
                        _ => v1,
                    }
                }
                (TipoMod::Amplificador, _) => e0 * e1 * v[0],
                (TipoMod::Mezclador, _) => e0 * v[0] + e1 * v[1] + e2 * v[2] + e3 * v[3],
                (TipoMod::Distorsion, _) => {
                    let x = e0 * v[1];
                    let y = match v[0] as i32 {
                        0 => x.tanh(),
                        1 => x.clamp(-1.0, 1.0),
                        _ => (x * 0.25 * TAU).sin(),
                    };
                    let y = y / v[1].sqrt().max(1.0).min(2.5) * 1.6;
                    e0 + (y - e0) * v[2]
                }
                (TipoMod::Eco, Estado::Eco { buf, pos }) => {
                    let largo = ((v[0] * sr) as usize).clamp(1, buf.len() - 1);
                    let leer = (*pos + buf.len() - largo) % buf.len();
                    let r = buf[leer];
                    buf[*pos] = e0 + r * v[1];
                    *pos = (*pos + 1) % buf.len();
                    e0 + r * v[2]
                }
                (TipoMod::Salida, _) => e0 * v[0],
                _ => 0.0,
            };
            self.sal[base] = out;
        }
        let Some((casilla, vol)) = self.fin else { return 0.0 };
        if casilla == LIBRE {
            return 0.0;
        }
        let s = self.sal[casilla as usize] * vol;
        if s.is_finite() {
            // tope suave: un parche con mucha resonancia no revienta los parlantes
            if s.abs() > 1.0 {
                s.signum() * (1.0 + (s.abs() - 1.0).tanh() * 0.5).min(1.5)
            } else {
                s
            }
        } else {
            for x in self.sal.iter_mut() {
                *x = 0.0;
            }
            0.0
        }
    }
}

/// Corrección de bandas (polyBLEP) para que la sierra y la cuadrada no suenen ásperas en los agudos.
#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        return 0.0;
    }
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// Toca una nota del parche fuera del motor (para dibujar cómo suena en el Laboratorio).
pub fn muestra(p: &Parche, m: f32, segundos: f32, soltar: f32, sr: f32) -> Vec<f32> {
    let mut v = VozLab::new(p, m, 0.9, 12345, sr);
    let n = (segundos * sr) as usize;
    (0..n).map(|i| v.next(i as f32 / sr, soltar)).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_sonidos_de_fabrica_suenan_y_no_revientan() {
        for i in 0..SONIDOS.len() {
            let p = Parche::fabrica(i);
            let s = muestra(&p, 48.0, 1.5, 0.8, 44_100.0);
            let pico = s.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(s.iter().all(|x| x.is_finite()), "{}: valores raros", SONIDOS[i]);
            assert!(pico > 0.02, "{}: no suena (pico {pico})", SONIDOS[i]);
            assert!(pico <= 1.5, "{}: demasiado fuerte (pico {pico})", SONIDOS[i]);
        }
    }

    #[test]
    fn la_realimentacion_no_cuelga() {
        let mut p = Parche::fabrica(0);
        // la salida del amplificador vuelve al oscilador (una vuelta)
        let a = p.modulos.iter().find(|m| m.tipo == TipoMod::Amplificador).unwrap().id;
        let o = p.modulos.iter().find(|m| m.tipo == TipoMod::Oscilador).unwrap().id;
        p.conectar((a, 0), (o, 0));
        let s = muestra(&p, 60.0, 0.5, 0.3, 44_100.0);
        assert!(s.iter().all(|x| x.is_finite()));
    }
}

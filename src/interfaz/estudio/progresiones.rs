//! Generador de progresiones de acordes: elegir los acordes de la escala (o tirar el dado, o sacar
//! los que ya tiene el patrón), escucharlos, elegir un estilo para tocarlos (bloque, golpes,
//! arpegios, pop, balada, dembow…), sumar una línea de bajo y escribir todo en el patrón.
use super::teclas_inteligentes::{escala7, nombre_acorde};
use super::*;

/// Tipos de acorde: nombre y grados de la escala que suma (sobre la tónica del acorde, 0 = tónica).
const TIPOS: [(&str, &[usize]); 5] = [("Tríada", &[0, 2, 4]), ("Séptima", &[0, 2, 4, 6]), ("Sus2", &[0, 1, 4]), ("Sus4", &[0, 3, 4]), ("Add9", &[0, 2, 4, 8])];
const ROMANOS: [&str; 7] = ["I", "II", "III", "IV", "V", "VI", "VII"];
const LARGOS: [(f32, &str); 4] = [(0.5, "½"), (1.0, "1"), (2.0, "2"), (4.0, "4")];

pub(super) const ESTILOS: [(&str, &str); 9] = [
    ("Bloque", "El acorde entero, largo"),
    ("Golpes en negras", "Un golpe de acorde en cada tiempo"),
    ("Golpes en corcheas", "Golpes en corcheas, con acento en los tiempos"),
    ("Arpegio arriba", "Las notas del acorde de grave a agudo, en corcheas"),
    ("Arpegio sube y baja", "Sube y baja por las notas del acorde, en semicorcheas"),
    ("Pop (contratiempo)", "El acorde en el «y» de cada tiempo"),
    ("Balada", "La nota grave en el uno y el resto en arpegio"),
    ("Dembow", "Golpes 3 + 3 + 2, el ritmo del reggaetón"),
    ("Charleston", "Golpe en el uno y en el «y» del dos"),
];
pub(super) const BAJOS: [(&str, &str); 5] = [
    ("Sin bajo", ""),
    ("Notas largas", "La tónica del acorde, una octava abajo, todo el compás"),
    ("Corcheas", "La tónica en corcheas, como un bajo de rock o pop"),
    ("Octavas", "Tónica y su octava alternadas: disco y dance"),
    ("Tónica y quinta", "Tónica en el uno y quinta en el tres"),
];

/// Progresiones listas: nombre y grados (0 = I).
const LISTAS: [(&str, &[u8]); 14] = [
    ("I – V – vi – IV (pop)", &[0, 4, 5, 3]),
    ("vi – IV – I – V (balada)", &[5, 3, 0, 4]),
    ("I – vi – IV – V (años 50)", &[0, 5, 3, 4]),
    ("I – IV – I – V (clásica)", &[0, 3, 0, 4]),
    ("ii – V – I – I (jazz)", &[1, 4, 0, 0]),
    ("I – vi – ii – V (jazz vuelta)", &[0, 5, 1, 4]),
    ("Canon (8 acordes)", &[0, 4, 5, 2, 3, 0, 3, 4]),
    ("i – VI – III – VII (épica)", &[0, 5, 2, 6]),
    ("i – iv – VII – III (trap)", &[0, 3, 6, 2]),
    ("i – VII – VI – VII (reggaetón)", &[0, 6, 5, 6]),
    ("i – VII – VI – v (andaluza)", &[0, 6, 5, 4]),
    ("i – v – iv – i (oscura)", &[0, 4, 3, 0]),
    ("i – VI – iv – v (lo-fi)", &[0, 5, 3, 4]),
    ("I – iii – IV – iv (nostalgia)", &[0, 2, 3, 3]),
];

#[derive(Clone, Copy, PartialEq)]
pub(super) struct AcordeP {
    /// grado de la escala (0 = I … 6 = VII)
    pub grado: u8,
    /// índice en TIPOS
    pub tipo: u8,
    /// largo en compases
    pub compases: f32,
}

pub(super) struct Progresion {
    pub acordes: Vec<AcordeP>,
    pub estilo: usize,
    pub bajo: usize,
    /// cada acorde se acomoda (inversión) para moverse lo menos posible desde el anterior
    pub conducir: bool,
    pub octava: i32,
    /// reemplazar las notas del patrón (si no, se suman)
    pub reemplazar: bool,
    pub semilla: u32,
    /// lo que está sonando al escuchar: (cuándo se prende, cuándo se apaga, nota, prendida)
    sonando: Vec<(f64, f64, u8, bool)>,
    canal_sonando: u32,
    /// acorde que se está escuchando (para pintarlo)
    pub tocando: Option<usize>,
}

impl Default for Progresion {
    fn default() -> Self {
        let a = |g| AcordeP { grado: g, tipo: 0, compases: 1.0 };
        Progresion { acordes: vec![a(0), a(4), a(5), a(3)], estilo: 0, bajo: 0, conducir: true, octava: 0, reemplazar: true, semilla: 7, sonando: vec![], canal_sonando: 0, tocando: None }
    }
}

/// Notas (MIDI) del acorde sobre la octava `base` (MIDI de la tónica de la escala).
fn notas(p: &Project, a: AcordeP, base: i32) -> Vec<i32> {
    let e = escala7(p);
    let g = a.grado as usize;
    let nota = |k: usize| base + p.key as i32 + e[(g + k) % 7] + 12 * ((g + k) / 7) as i32;
    let mut v: Vec<i32> = TIPOS[a.tipo as usize % TIPOS.len()].1.iter().map(|&k| nota(k)).collect();
    v.sort();
    v
}

/// Nombre que se muestra: «Am», «G7», «Csus4», «Fadd9»…
fn nombre(p: &Project, a: AcordeP) -> String {
    match a.tipo {
        0 => nombre_acorde(p, a.grado as usize, false),
        1 => nombre_acorde(p, a.grado as usize, true),
        t => {
            let n = nombre_acorde(p, a.grado as usize, false);
            let raiz = n.trim_end_matches("dim").trim_end_matches("aum").trim_end_matches('m');
            let suf = ["", "", "sus2", "sus4", "add9"][t as usize % 5];
            if t == 4 { format!("{n}{suf}") } else { format!("{raiz}{suf}") }
        }
    }
}

/// Número romano del grado, en minúscula si el acorde es menor o disminuido.
fn romano(p: &Project, g: u8) -> String {
    let e = escala7(p);
    let tercera = (e[(g as usize + 2) % 7] - e[g as usize]).rem_euclid(12);
    let quinta = (e[(g as usize + 4) % 7] - e[g as usize]).rem_euclid(12);
    let r = ROMANOS[g as usize % 7];
    match (tercera, quinta) {
        (3, 6) => format!("{}°", r.to_lowercase()),
        (3, _) => r.to_lowercase(),
        _ => r.to_string(),
    }
}

/// Acomoda `v` (subiendo o bajando notas por octavas) para que quede lo más cerca de `antes`.
fn acercar(v: &[i32], antes: &[i32]) -> Vec<i32> {
    if antes.is_empty() {
        return v.to_vec();
    }
    let centro = antes.iter().sum::<i32>() as f32 / antes.len() as f32;
    let mut mejor = v.to_vec();
    let mut costo = f32::MAX;
    let n = v.len();
    // todas las inversiones, en tres octavas
    for inv in 0..n {
        for oct in -1..=1 {
            let mut c: Vec<i32> = v.iter().enumerate().map(|(i, m)| m + if i < inv { 12 } else { 0 } + 12 * oct).collect();
            c.sort();
            let medio = c.iter().sum::<i32>() as f32 / n as f32;
            // movimiento de cada voz contra la más cercana del acorde anterior, más no alejarse del centro
            let mov: f32 = c.iter().map(|m| antes.iter().map(|a| (m - a).abs()).min().unwrap_or(0) as f32).sum();
            let k = mov + (medio - centro).abs() * 0.5;
            if k < costo {
                costo = k;
                mejor = c;
            }
        }
    }
    mejor
}

/// Probabilidades de ir de un grado a otro (armonía funcional, sirve en mayor y en menor).
fn siguiente(g: u8, azar: f32, menor: bool) -> u8 {
    let opciones: &[(u8, f32)] = match (g, menor) {
        (0, false) => &[(3, 3.0), (4, 3.0), (5, 2.5), (1, 1.5), (2, 0.8)],
        (1, false) => &[(4, 4.0), (6, 0.5), (3, 1.0), (0, 0.5)],
        (2, false) => &[(5, 2.5), (3, 2.5), (1, 0.8)],
        (3, false) => &[(4, 3.0), (0, 2.5), (1, 1.5), (5, 0.8)],
        (4, false) => &[(0, 4.0), (5, 2.5), (3, 1.0)],
        (5, false) => &[(3, 3.0), (1, 2.0), (4, 1.5), (2, 0.8)],
        (_, false) => &[(0, 3.0), (2, 1.0)],
        (0, true) => &[(5, 3.0), (3, 2.5), (6, 2.5), (2, 1.5), (4, 1.2)],
        (1, true) => &[(4, 3.0), (6, 1.0)],
        (2, true) => &[(5, 2.5), (6, 2.0), (3, 1.5)],
        (3, true) => &[(6, 2.5), (4, 2.0), (0, 2.0), (5, 1.0)],
        (4, true) => &[(0, 3.5), (5, 1.5), (3, 1.0)],
        (5, true) => &[(6, 3.0), (2, 2.0), (3, 1.5), (4, 1.0)],
        (_, true) => &[(0, 2.5), (2, 2.5), (5, 1.0)],
    };
    let total: f32 = opciones.iter().map(|o| o.1).sum();
    let mut x = azar * total;
    for &(s, w) in opciones {
        if x < w {
            return s;
        }
        x -= w;
    }
    opciones[0].0
}

fn es_menor(p: &Project) -> bool {
    let e = escala7(p);
    e[2] == 3
}

/// Notas que escribe un acorde de `largo` pasos que empieza en `ini`, según el estilo.
/// `raiz` es la tónica del acorde (debajo del acorde) para los estilos que tocan una nota grave;
/// con `con_bajo`, esa nota grave la pone la línea de bajo.
fn tocar(estilo: usize, v: &[i32], raiz: i32, con_bajo: bool, ini: u32, largo: u32, out: &mut Vec<Note>) {
    let mut poner = |s: u32, l: u32, m: i32, vel: f32| {
        if s < ini + largo && (0..=127).contains(&m) {
            out.push(Note { s, l: l.min(ini + largo - s).max(1), m: m as u8, v: vel, o: 0.0 });
        }
    };
    let n = v.len().max(1);
    match estilo {
        1 => {
            for s in (0..largo).step_by(4) {
                v.iter().for_each(|&m| poner(ini + s, 3, m, if s % 16 == 0 { 0.82 } else { 0.7 }));
            }
        }
        2 => {
            for s in (0..largo).step_by(2) {
                v.iter().for_each(|&m| poner(ini + s, 1, m, if s % 4 == 0 { 0.82 } else { 0.6 }));
            }
        }
        3 => {
            for (k, s) in (0..largo).step_by(2).enumerate() {
                poner(ini + s, 2, v[k % n], if k % 2 == 0 { 0.78 } else { 0.66 });
            }
        }
        4 => {
            // 0 1 2 3 2 1 0 1 …
            let ida: Vec<usize> = (0..n).chain((1..n.saturating_sub(1)).rev()).collect();
            for (k, s) in (0..largo).enumerate() {
                poner(ini + s, 1, v[ida[k % ida.len().max(1)]], if k % 4 == 0 { 0.78 } else { 0.62 });
            }
        }
        5 => {
            for s in (2..largo).step_by(4) {
                v.iter().for_each(|&m| poner(ini + s, 2, m, 0.72));
            }
        }
        6 => {
            if !con_bajo {
                poner(ini, largo, raiz, 0.75);
            }
            let arriba: Vec<i32> = v.iter().skip(1).copied().chain(std::iter::once(v[0] + 12)).collect();
            for (k, s) in (2..largo).step_by(2).enumerate() {
                poner(ini + s, 2, arriba[k % arriba.len()], 0.62);
            }
        }
        7 => {
            for medio in (0..largo).step_by(8) {
                for (d, l) in [(0, 3), (3, 3), (6, 2)] {
                    v.iter().for_each(|&m| poner(ini + medio + d, l - 1, m, if d == 0 { 0.8 } else { 0.68 }));
                }
            }
        }
        8 => {
            for compas in (0..largo).step_by(16) {
                v.iter().for_each(|&m| poner(ini + compas, 3, m, 0.8));
                v.iter().for_each(|&m| poner(ini + compas + 6, 2, m, 0.7));
            }
        }
        _ => v.iter().for_each(|&m| poner(ini, largo, m, 0.75)),
    }
}

fn bajo(tipo: usize, raiz: i32, quinta: i32, ini: u32, largo: u32, out: &mut Vec<Note>) {
    let mut poner = |s: u32, l: u32, m: i32, vel: f32| {
        if s < ini + largo && (0..=127).contains(&m) {
            out.push(Note { s, l: l.min(ini + largo - s).max(1), m: m as u8, v: vel, o: 0.0 });
        }
    };
    match tipo {
        1 => poner(ini, largo, raiz, 0.8),
        2 => (0..largo).step_by(2).for_each(|s| poner(ini + s, 2, raiz, if s % 4 == 0 { 0.82 } else { 0.68 })),
        3 => (0..largo).step_by(2).enumerate().for_each(|(k, s)| poner(ini + s, 2, raiz + if k % 2 == 1 { 12 } else { 0 }, 0.78)),
        4 => (0..largo).step_by(8).enumerate().for_each(|(k, s)| poner(ini + s, 7, if k % 2 == 0 { raiz } else { quinta }, 0.8)),
        _ => {}
    }
}

impl StudioApp {
    /// Las notas de la progresión entera (acordes según el estilo y el bajo), desde el paso 0.
    fn progresion_notas(&self) -> (Vec<Note>, u32) {
        let pr = &self.prog;
        let base = 48 + 12 * pr.octava;
        let mut out = vec![];
        let mut antes: Vec<i32> = vec![];
        let mut paso = 0u32;
        for a in &pr.acordes {
            let largo = ((a.compases * spb() as f32).round() as u32).max(1);
            let mut v = notas(&self.p, *a, base);
            if pr.conducir {
                v = acercar(&v, &antes);
            }
            antes = v.clone();
            // tónica del acorde justo debajo de la nota más grave
            let mut raiz = notas(&self.p, AcordeP { tipo: 0, ..*a }, base)[0];
            let piso = v.iter().copied().min().unwrap_or(raiz);
            while raiz >= piso {
                raiz -= 12;
            }
            while raiz < piso - 12 {
                raiz += 12;
            }
            tocar(pr.estilo, &v, raiz, pr.bajo > 0, paso, largo, &mut out);
            if pr.bajo > 0 {
                let t = notas(&self.p, AcordeP { tipo: 0, ..*a }, base - 12);
                let raiz = if t[0] > base - 12 + 7 { t[0] - 12 } else { t[0] };
                let quinta = raiz + (t[2] - t[0]).rem_euclid(12);
                bajo(pr.bajo, raiz, quinta, paso, largo, &mut out);
            }
            paso += largo;
        }
        (out, paso)
    }

    /// Escribe la progresión en el patrón elegido, en el canal elegido.
    pub(super) fn progresion_escribir(&mut self) {
        let ch = self.sel_ch;
        let pid = self.sel_pat;
        let (notas, total) = self.progresion_notas();
        if notas.is_empty() {
            return;
        }
        self.snap();
        let compases = total.div_ceil(spb()).clamp(1, 16);
        let reemplazar = self.prog.reemplazar;
        if let Some(p) = self.p.pattern_mut(pid) {
            if p.bars < compases {
                p.set_bars(compases);
            }
            let n = p.len_steps();
            let ns = p.notes.entry(ch).or_default();
            if reemplazar {
                ns.clear();
            }
            ns.extend(notas.into_iter().filter(|x| x.s < n));
        }
        self.cambios = true;
        self.send();
        let nombres: Vec<String> = self.prog.acordes.iter().map(|a| nombre(&self.p, *a)).collect();
        self.msg = format!("Progresión escrita en el patrón: {}.", nombres.join(" – "));
    }

    /// Tira el dado: una progresión nueva de 4 acordes que suena bien en la escala del proyecto.
    pub(super) fn progresion_dado(&mut self) {
        let menor = es_menor(&self.p);
        self.prog.semilla = self.prog.semilla.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) ^ now_secs() as u32;
        let mut rng = crate::dsp::Rng(self.prog.semilla | 1);
        let largo = self.prog.acordes.len().clamp(4, 8);
        let mut g = 0u8;
        let mut v = vec![];
        for i in 0..largo {
            if i > 0 {
                g = siguiente(g, rng.unit(), menor);
                // el último acorde lleva de vuelta al primero (V, IV o VII)
                if i == largo - 1 && g == 0 {
                    g = if menor { 6 } else { 4 };
                }
            }
            let tipo = self.prog.acordes.get(i).map(|a| a.tipo).unwrap_or(0);
            let compases = self.prog.acordes.get(i).map(|a| a.compases).unwrap_or(1.0);
            v.push(AcordeP { grado: g, tipo, compases });
        }
        self.prog.acordes = v;
    }

    /// Saca los acordes del patrón (del canal elegido): por compás, el acorde de la escala que mejor
    /// cubre las notas que suenan.
    fn progresion_analizar(&mut self) {
        let ch = self.sel_ch;
        let pat = self.cur_pat();
        let Some(ns) = pat.notes.get(&ch).filter(|n| !n.is_empty()) else {
            self.msg = "El canal elegido no tiene notas en este patrón para analizar.".into();
            return;
        };
        let e = escala7(&self.p);
        let cb = spb();
        let compases = pat.len_steps().div_ceil(cb).max(1);
        let mut v = vec![];
        for b in 0..compases.min(16) {
            let (ini, fin) = (b * cb, (b + 1) * cb);
            let mut peso = [0f32; 12];
            for x in ns.iter().filter(|x| x.s < fin && x.s + x.l > ini) {
                let dentro = (x.s + x.l).min(fin) - x.s.max(ini);
                // las notas graves y las que empiezan el compás pesan más (suelen ser la tónica)
                let extra = if x.s == ini { 1.5 } else { 1.0 } * if x.m < 55 { 1.4 } else { 1.0 };
                peso[(x.m % 12) as usize] += dentro as f32 * extra;
            }
            if peso.iter().all(|w| *w == 0.0) {
                if let Some(u) = v.last().copied() {
                    v.push(u);
                }
                continue;
            }
            let mut mejor = (0u8, f32::MIN);
            for g in 0..7usize {
                let pc = |k: usize| ((self.p.key as i32 + e[(g + k) % 7]) % 12) as usize;
                let s = peso[pc(0)] * 1.3 + peso[pc(2)] + peso[pc(4)] * 0.8 - peso.iter().sum::<f32>() * 0.1;
                if s > mejor.1 {
                    mejor = (g as u8, s);
                }
            }
            v.push(AcordeP { grado: mejor.0, tipo: 0, compases: 1.0 });
        }
        // compases seguidos con el mismo acorde se juntan
        let mut juntos: Vec<AcordeP> = vec![];
        for a in v {
            match juntos.last_mut() {
                Some(u) if u.grado == a.grado && u.compases < 4.0 => u.compases += 1.0,
                _ => juntos.push(a),
            }
        }
        let nombres: Vec<String> = juntos.iter().map(|a| nombre(&self.p, *a)).collect();
        self.msg = format!("Acordes encontrados: {}.", nombres.join(" – "));
        self.prog.acordes = juntos;
    }

    /// Escucha un acorde (o toda la progresión con `todo`), con el estilo y el bajo elegidos.
    fn progresion_escuchar(&mut self, ahora: f64, solo: Option<usize>) {
        self.progresion_callar();
        let (notas, _) = self.progresion_notas();
        let paso_s = self.p.step_secs();
        let (ini, fin) = match solo {
            Some(i) => {
                let antes: f32 = self.prog.acordes[..i].iter().map(|a| a.compases).sum();
                let ini = (antes * spb() as f32).round() as u32;
                (ini, ini + (self.prog.acordes[i].compases * spb() as f32).round() as u32)
            }
            None => (0, u32::MAX),
        };
        self.prog.canal_sonando = self.sel_ch;
        for x in notas.iter().filter(|x| x.s >= ini && x.s < fin) {
            let t = ahora + 0.05 + (x.s - ini) as f64 * paso_s;
            self.prog.sonando.push((t, t + x.l as f64 * paso_s * 0.95, x.m, false));
        }
    }

    fn progresion_callar(&mut self) {
        let ch = self.prog.canal_sonando;
        for (_, _, m, on) in std::mem::take(&mut self.prog.sonando) {
            if on {
                self.cmd(Cmd::NoteOff { ch, m });
            }
        }
        self.prog.tocando = None;
    }

    /// Prende y apaga las notas que se están escuchando (se llama en cada cuadro).
    pub(super) fn progresion_paso(&mut self, ctx: &egui::Context) {
        if self.prog.sonando.is_empty() {
            return;
        }
        let ahora = ctx.input(|i| i.time);
        let ch = self.prog.canal_sonando;
        let v = self.note_vel;
        let mut cmds = vec![];
        for n in self.prog.sonando.iter_mut() {
            if !n.3 && ahora >= n.0 {
                n.3 = true;
                cmds.push(Cmd::NoteOn { ch, m: n.2, v });
            }
            if n.3 && ahora >= n.1 {
                cmds.push(Cmd::NoteOff { ch, m: n.2 });
                n.2 = 255;
            }
        }
        self.prog.sonando.retain(|n| n.2 != 255);
        for c in cmds {
            self.cmd(c);
        }
        ctx.request_repaint();
    }

    pub(super) fn progresiones_window(&mut self, ui: &mut Ui) {
        let ahora = ui.ctx().input(|i| i.time);
        ui.set_min_width(720.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Escala: {}", self.p.key_label())).color(DIM));
            let canal = self.p.channel(self.sel_ch).map(|c| c.name.clone()).unwrap_or_default();
            ui.label(RichText::new(format!("· Canal: {canal} · Patrón: {}", self.cur_pat().name)).color(DIM));
        });
        ui.add_space(6.0);
        // ---- los acordes
        let mut quitar = None;
        let mut escuchar = None;
        let menor = es_menor(&self.p);
        ui.horizontal_wrapped(|ui| {
            let n = self.prog.acordes.len();
            for i in 0..n {
                let a = self.prog.acordes[i];
                let sonando = self.prog.tocando == Some(i);
                Frame::new()
                    .fill(if sonando { Color32::from_rgb(60, 50, 30) } else { Color32::from_gray(30) })
                    .corner_radius(10)
                    .inner_margin(Margin::same(8))
                    .stroke(Stroke::new(1.0, if sonando { Color32::from_rgb(255, 170, 60) } else { Color32::from_gray(55) }))
                    .show(ui, |ui| {
                        ui.set_width(148.0);
                        ui.vertical(|ui| {
                            let r = ui.add(egui::Button::new(RichText::new(nombre(&self.p, a)).size(20.0).strong()).frame(false)).on_hover_text("Escuchar este acorde");
                            if r.clicked() {
                                escuchar = Some(i);
                            }
                            ui.label(RichText::new(romano(&self.p, a.grado)).color(DIM));
                            let mut g = a.grado;
                            egui::ComboBox::from_id_salt(("prog_g", i)).width(130.0).selected_text(format!("Grado {}", romano(&self.p, g))).show_ui(ui, |ui| {
                                for k in 0..7u8 {
                                    let txt = format!("{} · {}", romano(&self.p, k), nombre(&self.p, AcordeP { grado: k, ..a }));
                                    ui.selectable_value(&mut g, k, txt);
                                }
                            });
                            let mut t = a.tipo;
                            egui::ComboBox::from_id_salt(("prog_t", i)).width(130.0).selected_text(TIPOS[t as usize].0).show_ui(ui, |ui| {
                                for (k, (nom, _)) in TIPOS.iter().enumerate() {
                                    ui.selectable_value(&mut t, k as u8, *nom);
                                }
                            });
                            let mut c = a.compases;
                            ui.label(RichText::new("Compases").small().color(DIM));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for (v, txt) in LARGOS {
                                    ui.selectable_value(&mut c, v, txt);
                                }
                            });
                            if n > 1 && ui.small_button("Quitar").clicked() {
                                quitar = Some(i);
                            }
                            self.prog.acordes[i] = AcordeP { grado: g, tipo: t, compases: c };
                        });
                    });
            }
            if n < 8 && ui.button(RichText::new("+").size(22.0)).on_hover_text("Agregar un acorde").clicked() {
                let g = self.prog.acordes.last().map(|a| siguiente(a.grado, 0.3, menor)).unwrap_or(0);
                self.prog.acordes.push(AcordeP { grado: g, tipo: 0, compases: 1.0 });
            }
        });
        if let Some(i) = quitar {
            self.prog.acordes.remove(i);
        }
        if let Some(i) = escuchar {
            self.progresion_escuchar(ahora, Some(i));
            self.prog.tocando = Some(i);
        }
        if self.prog.sonando.is_empty() {
            self.prog.tocando = None;
        }
        ui.add_space(8.0);
        // ---- ideas
        ui.horizontal_wrapped(|ui| {
            if ui.button("Tirar el dado").on_hover_text("Una progresión nueva que suena bien en la escala").clicked() {
                self.progresion_dado();
            }
            if ui.button("Sacar del patrón").on_hover_text("Lee las notas del canal elegido y encuentra sus acordes, compás por compás").clicked() {
                self.progresion_analizar();
            }
            ui.menu_button("Progresiones conocidas", |ui| {
                for (nom, grados) in LISTAS {
                    if ui.button(nom).clicked() {
                        self.prog.acordes = grados.iter().map(|&g| AcordeP { grado: g, tipo: 0, compases: 1.0 }).collect();
                        ui.close();
                    }
                }
            });
            if ui.button("Todo con séptima").clicked() {
                let todos = self.prog.acordes.iter().all(|a| a.tipo == 1);
                self.prog.acordes.iter_mut().for_each(|a| a.tipo = if todos { 0 } else { 1 });
            }
        });
        ui.add_space(8.0);
        // ---- cómo se toca
        egui::Grid::new("prog_estilo").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label("Estilo");
            egui::ComboBox::from_id_salt("prog_estilo_c").width(200.0).selected_text(ESTILOS[self.prog.estilo].0).show_ui(ui, |ui| {
                for (k, (nom, ayuda)) in ESTILOS.iter().enumerate() {
                    ui.selectable_value(&mut self.prog.estilo, k, *nom).on_hover_text(*ayuda);
                }
            });
            ui.end_row();
            ui.label("Línea de bajo");
            egui::ComboBox::from_id_salt("prog_bajo_c").width(200.0).selected_text(BAJOS[self.prog.bajo].0).show_ui(ui, |ui| {
                for (k, (nom, ayuda)) in BAJOS.iter().enumerate() {
                    let r = ui.selectable_value(&mut self.prog.bajo, k, *nom);
                    if !ayuda.is_empty() {
                        r.on_hover_text(*ayuda);
                    }
                }
            });
            ui.end_row();
            ui.label("Octava");
            ui.horizontal(|ui| {
                if ui.small_button("−").clicked() {
                    self.prog.octava = (self.prog.octava - 1).max(-2);
                }
                ui.label(format!("C{}", 3 + self.prog.octava));
                if ui.small_button("+").clicked() {
                    self.prog.octava = (self.prog.octava + 1).min(2);
                }
            });
            ui.end_row();
        });
        ui.checkbox(&mut self.prog.conducir, "Conducción de voces").on_hover_text("Cada acorde se invierte para moverse lo menos posible desde el anterior: suena más unido");
        ui.checkbox(&mut self.prog.reemplazar, "Reemplazar las notas del patrón").on_hover_text("Si está apagado, la progresión se suma a lo que ya hay");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let sonando = !self.prog.sonando.is_empty();
            if ui.button(if sonando { "Parar" } else { "Escuchar todo" }).clicked() {
                if sonando {
                    self.progresion_callar();
                } else {
                    self.progresion_escuchar(ahora, None);
                }
            }
            let total: f32 = self.prog.acordes.iter().map(|a| a.compases).sum();
            if ui.add(egui::Button::new(RichText::new("Escribir en el patrón").strong()).fill(Color32::from_rgb(60, 50, 30))).on_hover_text(format!("{total} compases en el canal elegido")).clicked() {
                self.progresion_callar();
                self.progresion_escribir();
            }
        });
    }
}

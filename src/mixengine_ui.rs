//! MixEngine (F5): mezclar canciones en vivo con dos platos. Arriba, las ondas de los dos platos
//! corriendo una sobre otra; en el medio, plato A · mezclador · plato B (giradiscos, Play / Cue /
//! Sync, velocidad, pads de cues, bucles, saltos y partes, efectos); abajo, las canciones de tus
//! carpetas y la cola de AutoMix. El sonido lo hace `crate::dj` en el hilo de audio.
use super::*;
use crate::dj::{self, DjCmd, Mezcla, Perillas, PICO_S};
use crate::media::{self, Buf};

/// Una canción cargada en un plato.
pub(super) struct Pista {
    pub nombre: String,
    pub ruta: PathBuf,
    pub buf: Arc<Buf>,
    pub an: dj::Analisis,
    pub dur: f64,
}

type Carga = mpsc::Receiver<Result<(Arc<Buf>, dj::Analisis), String>>;

#[derive(Default)]
pub(super) struct PlatoUi {
    pub pista: Option<Pista>,
    cargando: Option<(Carga, String, PathBuf)>,
    k: Perillas,
    k_env: Option<Perillas>,
    /// punto de cue principal y los 8 cues de los pads (segundos)
    cue: f64,
    cues: [Option<f64>; 8],
    /// pads: 0 Cues, 1 Bucles, 2 Saltos, 3 Partes
    modo_pads: u8,
    bucle: Option<(f64, f64)>,
    bucle_beats: f32,
    /// entrada de un bucle manual
    entrada: Option<f64>,
    /// rango del control de velocidad (0.08 = ±8 %)
    rango: f32,
    /// giradiscos: true = scratch al tocarlo; false = empujar el tempo
    vinilo: bool,
    /// separación en partes en curso: (resultado, avance 0..1000)
    separando: Option<(mpsc::Receiver<Arc<Vec<Buf>>>, Arc<AtomicU32>)>,
    partes: bool,
    /// cue mantenido con el plato quieto (suena mientras lo mantienes)
    cue_previo: bool,
    /// el botón CUE estaba apretado en el cuadro anterior (para ver solo el momento de apretarlo)
    cue_abajo: bool,
    /// voz, batería, bajo y lo demás ya separados (para llevarlos al estudio)
    partes_buf: Option<Arc<Vec<Buf>>>,
    reversa: bool,
    /// ángulo anterior de la mano en el giradiscos
    jog_ang: Option<f32>,
    /// la onda se está arrastrando
    onda_arrastre: bool,
    /// pad de roll o de slicer apretado: (pad, slip que había antes)
    roll: Option<(usize, bool)>,
    /// página de los pads de scratch (0 = patrones 1 a 8, 1 = 9 a 16)
    pagina_scratch: u8,
    /// página de los efectos (0 = Eco a Reverb, 1 = Crusher a Ruido)
    pagina_fx: u8,
    /// cuántos tiempos saltan « y » de la fila del bucle
    salto: f64,
    /// la velocidad vuelve sola a 0 %: (cuándo empezó, desde qué velocidad, segundos que tarda)
    pub volver_tempo: Option<(f64, f32, f64)>,
    /// después de una transición o de AutoMix: cuando quede sonando sola, la velocidad vuelve
    /// despacio a la normal de la canción (si no, se quedaba más rápida o más lenta)
    estabilizar: bool,
    /// canción que había antes de cargar otra y dónde iba (para «Deshacer carga»)
    anterior: Option<(PathBuf, f64)>,
    /// al terminar de cargar, ir aquí en vez de al primer golpe
    ir_al_cargar: Option<f64>,
}

#[derive(Default)]
pub(super) struct MixEngine {
    pub abierto: bool,
    pub platos: [PlatoUi; 2],
    mezcla: Mezcla,
    mezcla_env: Option<Mezcla>,
    /// carpeta del navegador (None = la lista de lugares)
    carpeta: Option<PathBuf>,
    lista: Option<(PathBuf, Vec<(String, PathBuf, bool)>)>,
    buscar: String,
    /// pestaña de abajo: 0 Canciones, 1 Cola de AutoMix
    pestana: u8,
    cola: Vec<PathBuf>,
    automix: bool,
    /// segundos del cruce de AutoMix
    automix_s: f32,
    /// crossfader animado por AutoMix: (inicio, desde, hasta, duración)
    cruce_anim: Option<(f64, f32, f32, f32)>,
    /// segundos visibles en las ondas de arriba
    zoom_s: f32,
    niveles: [f32; 2],
    master: [f32; 2],
    grabando: bool,
    /// el teléfono pidió el permiso de los archivos de música
    permiso: bool,
    /// la lista de canciones está abierta (teléfono)
    ver_lista: bool,
    /// lo que ya se sabe de cada canción cargada: BPM, tonalidad y duración (para la lista)
    info: std::collections::HashMap<PathBuf, (f32, String, f64)>,
    /// dónde quedó dibujado cada plato en el último cuadro (el plato y su onda de arriba):
    /// Espacio pausa el plato que tiene el ratón encima y ahí se sueltan las canciones arrastradas
    zonas: [[Option<Rect>; 2]; 2],
    /// dónde quedó la cola de AutoMix (ahí también se sueltan canciones)
    zona_cola: Option<Rect>,
    /// pausaste a mano con AutoMix encendido: no vuelve a arrancar solo hasta que le des play
    automix_pausa: bool,
    /// nombre de lo que tiene cada pad del sampler
    nombres_sample: Vec<String>,
    /// audios que se están abriendo para un pad del sampler: (pad, nombre, resultado)
    cargas_sample: Vec<(usize, String, mpsc::Receiver<Result<Buf, String>>)>,
    /// pad del sampler que tiene encima una canción arrastrada (en este cuadro)
    sobre_sample: Option<usize>,
    /// canciones que ya sonaron en esta sesión (en la lista salen marcadas)
    tocadas: std::collections::HashSet<PathBuf>,
    /// tu canción del estudio preparándose para un plato: (plato, avance 0..1000)
    pub preparando: Option<(usize, Arc<AtomicU32>)>,
    /// escucha previa de la lista: la canción que suena (o se está abriendo) y su duración
    previa: Option<(PathBuf, f64)>,
    previa_carga: Option<(PathBuf, mpsc::Receiver<Result<Buf, String>>)>,
    /// el motor ya avisó que la escucha previa está sonando
    previa_vista: bool,
    /// cargar en un plato que está sonando: se pregunta antes (plato, canción); mientras tanto
    /// el plato sigue sonando
    pub confirmar: Option<(usize, PathBuf)>,
    /// transición automática en curso
    transicion: Option<Transicion>,
    /// estilo de la transición (índice de `ESTILOS`) y su largo en tiempos
    pub trans_estilo: u8,
    pub trans_largo: f32,
}

/// Estilos de transición: (nombre, explicación).
pub(super) const ESTILOS: [(&str, &str); 4] = [
    ("Suave", "Entra la otra canción sin graves, a la mitad se cambian los graves de una a la otra y el crossfader pasa despacio. La mezcla de siempre."),
    ("Filtro", "La canción que sale se va quedando sin graves con el filtro mientras la nueva se abre desde lo oscuro."),
    ("Eco", "La nueva entra sin graves y, al final, la que sale se va con un eco al ritmo mientras la nueva se queda sola."),
    ("Corte", "Al empezar el compás entra la nueva de golpe y la que sale se apaga con un eco. Para cambios con energía."),
];

/// Una transición automática de un plato al otro, contada en tiempos de la canción que sale.
#[derive(Clone)]
pub(super) struct Transicion {
    desde: usize,
    hacia: usize,
    estilo: u8,
    /// tiempos que dura (los cuenta la canción que sale)
    largo: f64,
    /// tiempo de la canción que sale en que empieza (siempre al empezar un compás)
    inicio: f64,
    /// perillas de los dos platos antes de empezar (para dejarlas como estaban)
    k0: [Perillas; 2],
    /// cuándo terminó (se espera a que se apague el eco antes de dejar todo como estaba)
    fin: Option<f64>,
    /// dónde dejó el crossfader en el último cuadro (si lo mueves a mano, se cancela)
    cruce_puesto: f32,
}

/// Lado del crossfader de cada plato (A = -1, B = 1).
fn lado_de(p: usize) -> f32 {
    if p == 0 { -1.0 } else { 1.0 }
}

fn suave(x: f64) -> f32 {
    let x = x.clamp(0.0, 1.0);
    (x * x * (3.0 - 2.0 * x)) as f32
}

/// Vuelve a poner ecualizador, filtro y efectos como estaban.
fn restaurar(k: &mut Perillas, k0: &Perillas) {
    k.eq = k0.eq;
    k.corte = k0.corte;
    k.filtro = k0.filtro;
    k.fx = k0.fx;
    k.fx_cant = k0.fx_cant;
}

/// Ruta de mentira con la que se reconoce «tu canción» del estudio cargada en un plato.
pub(super) const RUTA_MI_CANCION: &str = "<tu canción del estudio>";

/// Canción que se va arrastrando desde la lista hacia un plato.
#[derive(Clone)]
pub(super) struct CancionArrastrada {
    pub ruta: PathBuf,
    pub nombre: String,
}

/// rangos del control de velocidad (±8, ±16, ±25, ±50 y ±100 %)
const RANGOS: [f32; 5] = [0.08, 0.16, 0.25, 0.5, 1.0];

#[path = "mixengine_vista.rs"]
mod vista;


impl StudioApp {
    /// F5 o la pestaña: entra o sale de MixEngine.
    pub(super) fn alternar_mix(&mut self) {
        self.mix.abierto = !self.mix.abierto;
        if self.mix.abierto {
            if self.mix.zoom_s == 0.0 {
                self.mix.zoom_s = 8.0;
                self.mix.automix_s = 10.0;
                self.mix.nombres_sample = dj::SAMPLES.iter().map(|s| s.to_string()).collect();
                self.mix.trans_largo = 16.0;
                for d in &mut self.mix.platos {
                    d.bucle_beats = 4.0;
                    d.rango = 0.16;
                    d.vinilo = true;
                }
            }
            // se mandan las perillas de nuevo (el motor pudo haberse reiniciado)
            for d in &mut self.mix.platos {
                d.k_env = None;
            }
            self.mix.mezcla_env = None;
            self.msg = "MixEngine: carga canciones en los platos A y B (abajo) · F5 vuelve al estudio.".into();
        } else {
            // al volver al estudio se calla la escucha previa
            self.mix_previa_parar();
            if !self.mix.platos.iter().enumerate().any(|(i, _)| dj::estado().sonando[i].load(Ordering::Relaxed)) {
                dj::enviar(DjCmd::Dormir);
            }
        }
    }

    /// Cargar a pedido tuyo: si el plato está sonando, primero pregunta si sustituir la canción.
    pub(super) fn mix_pedir_cargar(&mut self, p: usize, ruta: PathBuf) {
        if self.mix_sonando(p) {
            self.mix.confirmar = Some((p, ruta));
        } else if ruta == Path::new(RUTA_MI_CANCION) {
            self.mix_preparar_mi_cancion(p);
        } else {
            self.mix_cargar(p, ruta);
        }
    }

    /// Respuesta al aviso de sustituir: sí carga la canción nueva (el plato suena hasta que esté lista).
    pub(super) fn mix_responder_sustituir(&mut self, si: bool) {
        let Some((p, ruta)) = self.mix.confirmar.take() else { return };
        if !si {
            return;
        }
        if ruta == Path::new(RUTA_MI_CANCION) {
            self.mix_preparar_mi_cancion(p);
        } else {
            self.mix_cargar(p, ruta);
        }
    }

    fn mix_cargar(&mut self, p: usize, ruta: PathBuf) {
        if let Some(t) = &self.mix.platos[p].pista {
            self.mix.platos[p].anterior = Some((t.ruta.clone(), self.mix_pos(p)));
        }
        let (tx, rx) = mpsc::channel();
        let r = ruta.clone();
        std::thread::spawn(move || {
            let res = media::decode(&r).map(|b| {
                let an = dj::analizar(&b);
                (Arc::new(b), an)
            });
            let _ = tx.send(res);
        });
        let nombre = ruta.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.msg = format!("Cargando «{nombre}» en el plato {}…", if p == 0 { "A" } else { "B" });
        self.mix.platos[p].cargando = Some((rx, nombre, ruta));
    }

    fn mix_ir(&self, p: usize, s: f64) {
        dj::enviar(DjCmd::Ir { p, s });
    }

    fn mix_pos(&self, p: usize) -> f64 {
        dj::estado().pos(p)
    }

    fn mix_sonando(&self, p: usize) -> bool {
        dj::estado().sonando[p].load(Ordering::Relaxed)
    }

    /// Duración de un tiempo (en segundos de la canción).
    fn mix_beat(&self, p: usize) -> f64 {
        let bpm = self.mix.platos[p].pista.as_ref().map(|t| t.an.bpm).unwrap_or(120.0);
        60.0 / bpm.max(40.0) as f64
    }

    /// Punto más cercano de la rejilla de tiempos.
    fn mix_al_tiempo(&self, p: usize, s: f64) -> f64 {
        let Some(t) = &self.mix.platos[p].pista else { return s };
        let b = self.mix_beat(p);
        let k = ((s - t.an.primer_beat) / b).round();
        (t.an.primer_beat + k * b).max(0.0)
    }

    /// Sync: el plato toma el tempo del otro y cae en el mismo lugar del compás.
    fn mix_sync(&mut self, p: usize) {
        let o = 1 - p;
        let (Some(a), Some(b)) = (&self.mix.platos[p].pista, &self.mix.platos[o].pista) else {
            self.msg = "Sync: carga una canción en los dos platos.".into();
            return;
        };
        let bpm_o = b.an.bpm * self.mix.platos[o].k.tempo;
        // si el tempo está al doble o a la mitad, se toma el más cercano
        let mut obj = bpm_o;
        for m in [0.5, 2.0] {
            if (bpm_o * m - a.an.bpm).abs() < (obj - a.an.bpm).abs() {
                obj = bpm_o * m;
            }
        }
        let tempo = (obj / a.an.bpm).clamp(0.5, 2.0);
        self.mix.platos[p].volver_tempo = None;
        let (pb_a, pb_b) = (a.an.primer_beat, b.an.primer_beat);
        let (beat_a, beat_b) = (60.0 / a.an.bpm as f64, 60.0 / b.an.bpm as f64);
        self.mix.platos[p].k.tempo = tempo;
        let rango_necesario = (tempo - 1.0).abs();
        if rango_necesario > self.mix.platos[p].rango {
            self.mix.platos[p].rango = RANGOS.into_iter().find(|r| *r >= rango_necesario).unwrap_or(1.0);
        }
        // fase: misma fracción de tiempo que el otro plato
        let pos_o = self.mix_pos(o);
        let fase_o = ((pos_o - pb_b) / beat_b).rem_euclid(1.0);
        let pos = self.mix_pos(p);
        let k = ((pos - pb_a) / beat_a).floor();
        let nueva = pb_a + (k + fase_o) * beat_a;
        self.mix_ir(p, nueva.max(0.0));
        self.msg = format!("Sync: plato {} a {:.1} BPM, en fase.", if p == 0 { "A" } else { "B" }, obj);
    }

    fn mix_tocar(&mut self, p: usize) {
        if self.mix.platos[p].pista.is_none() {
            return;
        }
        let on = !self.mix_sonando(p);
        // con AutoMix encendido, pausar a mano lo deja quieto hasta que vuelvas a darle play
        self.mix.automix_pausa = !on && self.mix.automix;
        dj::enviar(DjCmd::Tocar { p, on });
    }

    /// Pad de cue (o la tecla de su número): vacío = marca el cue aquí; con cue = salta ahí y suena.
    pub(super) fn mix_cue_pad(&mut self, p: usize, i: usize) {
        if self.mix.platos[p].pista.is_none() {
            return;
        }
        match self.mix.platos[p].cues[i] {
            Some(s) => {
                // pausado solo salta: para que suene hay que darle play (o espacio en su plato)
                self.mix_ir(p, s);
            }
            None => {
                let pos = self.mix_pos(p);
                let c = self.mix_al_tiempo(p, pos);
                self.mix.platos[p].cues[i] = Some(if (c - pos).abs() < 0.06 { c } else { pos });
            }
        }
    }

    /// Bucle automático de `beats` tiempos desde el tiempo más cercano (otra vez = quitarlo).
    fn mix_bucle(&mut self, p: usize, beats: f32) {
        let d = &self.mix.platos[p];
        if d.bucle.is_some() && (d.bucle_beats - beats).abs() < 1e-3 {
            self.mix.platos[p].bucle = None;
            dj::enviar(DjCmd::Bucle { p, b: None });
            return;
        }
        let pos = self.mix_pos(p);
        let b = self.mix_beat(p);
        let a = {
            let t = self.mix_al_tiempo(p, pos);
            if t > pos + 0.02 { t - b } else { t }
        };
        let z = a + b * beats as f64;
        let d = &mut self.mix.platos[p];
        d.bucle_beats = beats;
        d.bucle = Some((a, z));
        dj::enviar(DjCmd::Bucle { p, b: Some((a, z)) });
    }

    /// Cambia el largo del bucle puesto (mitad o doble) sin moverle el inicio.
    fn mix_bucle_largo(&mut self, p: usize, factor: f32) {
        let nb = (self.mix.platos[p].bucle_beats * factor).clamp(1.0 / 32.0, 64.0);
        self.mix.platos[p].bucle_beats = nb;
        if let Some((a, _)) = self.mix.platos[p].bucle {
            let z = a + self.mix_beat(p) * nb as f64;
            self.mix.platos[p].bucle = Some((a, z));
            dj::enviar(DjCmd::Bucle { p, b: Some((a, z)) });
        }
    }

    pub(super) fn mix_saltar(&mut self, p: usize, beats: f64) {
        let pos = self.mix_pos(p);
        let s = (pos + beats * self.mix_beat(p)).max(0.0);
        // el bucle salta junto con la canción
        if let Some((a, z)) = self.mix.platos[p].bucle {
            let d = s - pos;
            self.mix.platos[p].bucle = Some((a + d, z + d));
            dj::enviar(DjCmd::Bucle { p, b: Some((a + d, z + d)) });
        }
        self.mix_ir(p, s);
    }

    /// Pone un audio en un pad del sampler (se abre aparte y llega al motor cuando está listo).
    pub(super) fn mix_asignar_sample(&mut self, n: usize, ruta: PathBuf, nombre: String) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(media::decode(&ruta));
        });
        self.msg = format!("Cargando «{nombre}» en el pad {} del sampler…", n + 1);
        self.mix.cargas_sample.push((n, nombre, rx));
    }

    /// Deshacer carga: vuelve a poner la canción que había antes, donde iba.
    pub(super) fn mix_deshacer_carga(&mut self, p: usize) {
        let Some((ruta, pos)) = self.mix.platos[p].anterior.take() else { return };
        if ruta == Path::new(RUTA_MI_CANCION) {
            self.mix_mi_cancion(p);
            return;
        }
        self.mix_cargar(p, ruta);
        self.mix.platos[p].ir_al_cargar = Some(pos);
    }

    /// Expulsar: el plato queda vacío.
    pub(super) fn mix_expulsar(&mut self, p: usize) {
        if let Some(t) = self.mix.platos[p].pista.take() {
            self.mix.platos[p].anterior = Some((t.ruta, self.mix_pos(p)));
        }
        self.mix.platos[p].bucle = None;
        self.mix.platos[p].roll = None;
        dj::enviar(DjCmd::Tocar { p, on: false });
        dj::enviar(DjCmd::Cargar { p, buf: None });
    }

    /// Clonar: este plato toma la canción del otro, en el mismo lugar, con la misma velocidad y
    /// sonando si el otro suena (para dobles o para sacarle a la canción un truco encima).
    pub(super) fn mix_clonar(&mut self, p: usize) {
        let o = 1 - p;
        let Some(t) = &self.mix.platos[o].pista else { return };
        let pista = Pista { nombre: t.nombre.clone(), ruta: t.ruta.clone(), buf: t.buf.clone(), an: t.an.clone(), dur: t.dur };
        let (pos, sonando) = (self.mix_pos(o), self.mix_sonando(o));
        if let Some(t) = &self.mix.platos[p].pista {
            self.mix.platos[p].anterior = Some((t.ruta.clone(), self.mix_pos(p)));
        }
        let ko = self.mix.platos[o].k;
        let cues = self.mix.platos[o].cues;
        let d = &mut self.mix.platos[p];
        d.cargando = None;
        d.k.bpm = ko.bpm;
        d.k.primer_beat = ko.primer_beat;
        d.k.tempo = ko.tempo;
        d.k.semitonos = ko.semitonos;
        d.k.mudo = [false; 4];
        d.volver_tempo = None;
        d.estabilizar = false;
        d.cue = pista.an.primer_beat;
        d.cues = cues;
        d.bucle = None;
        d.roll = None;
        d.partes = false;
        d.partes_buf = None;
        d.separando = None;
        let buf = pista.buf.clone();
        self.msg = format!("Plato {} clonado del plato {}", if p == 0 { "A" } else { "B" }, if o == 0 { "A" } else { "B" });
        self.mix.platos[p].pista = Some(pista);
        let k = self.mix.platos[p].k;
        dj::enviar(DjCmd::Cargar { p, buf: Some(buf) });
        dj::enviar(DjCmd::Perillas { p, k });
        self.mix.platos[p].k_env = Some(k);
        dj::enviar(DjCmd::Ir { p, s: pos });
        dj::enviar(DjCmd::Tocar { p, on: sonando });
    }

    /// Tono igual: sube o baja los semitonos de este plato para que quede en la misma tonalidad
    /// (o su relativa) que el otro, por el número de la rueda de tonos.
    pub(super) fn mix_tono_igual(&mut self, p: usize) {
        let numero = |s: &str| -> Option<i32> { s.rsplit(' ').next()?.trim_end_matches(['A', 'B']).parse().ok() };
        let o = 1 - p;
        let (Some(a), Some(b)) = (&self.mix.platos[p].pista, &self.mix.platos[o].pista) else { return };
        let (Some(na), Some(nb)) = (numero(&a.an.tono), numero(&b.an.tono)) else {
            self.msg = "No se conoce la tonalidad de una de las canciones.".into();
            return;
        };
        // un paso en la rueda = 7 semitonos; el otro plato también puede estar corrido
        let otro = nb + 7 * self.mix.platos[o].k.semitonos as i32;
        let mut s = (7 * (otro - na)).rem_euclid(12);
        if s > 6 {
            s -= 12;
        }
        self.mix.platos[p].k.semitonos = s as f32;
        self.msg = format!("Plato {}: tono {:+} para quedar igual que el otro", if p == 0 { "A" } else { "B" }, s);
    }

    /// Slicer: los 8 tiempos donde va la canción quedan en los 8 pads; mantener uno repite ese
    /// tiempo y al soltarlo la canción sigue donde habría ido.
    pub(super) fn mix_slice(&mut self, p: usize, i: usize) {
        let Some(t) = &self.mix.platos[p].pista else { return };
        let primer = t.an.primer_beat;
        let b = self.mix_beat(p);
        let pos = self.mix_pos(p);
        let inicio = primer + ((pos - primer) / (8.0 * b)).floor() * 8.0 * b;
        let a = (inicio + i as f64 * b).max(0.0);
        let slip_antes = self.mix.platos[p].k.slip;
        self.mix.platos[p].k.slip = true;
        let k = self.mix.platos[p].k;
        dj::enviar(DjCmd::Perillas { p, k });
        self.mix.platos[p].k_env = Some(k);
        self.mix.platos[p].bucle = Some((a, a + b));
        dj::enviar(DjCmd::Bucle { p, b: Some((a, a + b)) });
        self.mix_ir(p, a);
        self.mix.platos[p].roll = Some((i, slip_antes));
    }

    /// ¿Hay una transición en curso? (avance 0..1, o None si espera el compás)
    pub(super) fn mix_transicion_estado(&self) -> Option<Option<f32>> {
        let tr = self.mix.transicion.as_ref()?;
        if tr.fin.is_some() {
            return Some(Some(1.0));
        }
        let b = self.mix_tiempo(tr.desde);
        Some((b >= tr.inicio).then(|| ((b - tr.inicio) / tr.largo.max(1e-3)).clamp(0.0, 1.0) as f32))
    }

    /// Tiempo (en tiempos desde el primer golpe) por donde va un plato.
    fn mix_tiempo(&self, p: usize) -> f64 {
        let Some(t) = &self.mix.platos[p].pista else { return 0.0 };
        (self.mix_pos(p) - t.an.primer_beat) / self.mix_beat(p)
    }

    /// Botón «Transición»: pasa de la canción que suena a la del otro plato como lo haría un DJ.
    /// La nueva se pone al mismo tempo, entra justo al empezar un compás y el cambio lo hacen solos
    /// el crossfader, los graves, el filtro y el eco según el estilo. Otra vez = cancelar.
    pub(super) fn mix_transicion(&mut self) {
        if let Some(tr) = self.mix.transicion.take() {
            if tr.fin.is_none() {
                // cancelar: todo como estaba (el crossfader queda donde está)
                for p in 0..2 {
                    restaurar(&mut self.mix.platos[p].k, &tr.k0[p]);
                }
                self.mix.platos[tr.hacia].estabilizar = false;
                self.msg = "Transición cancelada.".into();
                return;
            }
            // la anterior ya había terminado (solo se apagaba su eco): se cierra y empieza otra
            restaurar(&mut self.mix.platos[tr.desde].k, &tr.k0[tr.desde]);
            self.mix.cruce_anim = None;
            self.mix.mezcla.cruce = lado_de(tr.hacia);
        }
        let sonando: Vec<bool> = (0..2).map(|p| self.mix_sonando(p)).collect();
        // sale la que suena (si suenan las dos, la que manda en el crossfader)
        let desde = match (sonando[0], sonando[1]) {
            (true, false) => 0,
            (false, true) => 1,
            (true, true) => if self.mix.mezcla.cruce <= 0.0 { 0 } else { 1 },
            _ => {
                self.msg = "Transición: pon a sonar una canción y carga otra en el otro plato.".into();
                return;
            }
        };
        let hacia = 1 - desde;
        if self.mix.platos[hacia].pista.is_none() || self.mix.platos[hacia].cargando.is_some() {
            self.msg = format!("Transición: carga una canción en el plato {}.", if hacia == 0 { "A" } else { "B" });
            return;
        }
        self.mix.cruce_anim = None;
        self.mix_soltar_roll(desde);
        self.mix_soltar_roll(hacia);
        // la nueva al tempo de la que suena
        self.mix_sync(hacia);
        // empieza en el próximo compás de la que sale (con un poquito de margen)
        let b_out = self.mix_tiempo(desde);
        let beat_out = self.mix_beat(desde);
        let tempo_out = self.mix.platos[desde].k.tempo.max(0.05) as f64;
        let mut inicio = (b_out / 4.0).ceil() * 4.0;
        if (inicio - b_out) * beat_out / tempo_out < 0.25 {
            inicio += 4.0;
        }
        if !sonando[hacia] {
            // la nueva arranca antes, sin que se oiga, para que su cue caiga justo en ese compás
            let espera = (inicio - b_out) * beat_out / tempo_out;
            let tempo_in = self.mix.platos[hacia].k.tempo.max(0.05) as f64;
            let beat_in = self.mix_beat(hacia);
            let cue = self.mix.platos[hacia].cue;
            let mut desde_s = cue - espera * tempo_in;
            while desde_s < 0.0 {
                desde_s += 4.0 * beat_in;
            }
            self.mix_ir(hacia, desde_s);
            dj::enviar(DjCmd::Tocar { p: hacia, on: true });
        }
        let lado = |p: usize| if p == 0 { -1.0 } else { 1.0 };
        self.mix.mezcla.cruce = lado(desde);
        let k0 = [self.mix.platos[0].k, self.mix.platos[1].k];
        let estilo = self.mix.trans_estilo.min(ESTILOS.len() as u8 - 1);
        let mut largo = match estilo {
            2 => (self.mix.trans_largo as f64).min(16.0),
            3 => 1.0,
            _ => self.mix.trans_largo as f64,
        };
        // si a la canción que sale no le alcanza, la transición se acorta para terminar antes del final
        if let Some(t) = &self.mix.platos[desde].pista {
            let quedan = (t.dur - t.an.primer_beat) / beat_out - inicio - 1.0;
            if quedan < largo {
                largo = (quedan / 4.0).floor().max(0.0) * 4.0;
                largo = largo.max(1.0f64.min(quedan.max(0.0)));
            }
        }
        // la nueva entra sin graves (en «Corte» entra entera)
        if estilo != 3 {
            self.mix.platos[hacia].k.eq[0] = -26.0;
        }
        if estilo == 1 {
            self.mix.platos[hacia].k.filtro = -0.8;
        }
        self.mix.automix_pausa = false;
        self.mix.platos[hacia].estabilizar = true;
        self.mix.platos[hacia].volver_tempo = None;
        self.mix.transicion = Some(Transicion { desde, hacia, estilo, largo, inicio, k0, fin: None, cruce_puesto: self.mix.mezcla.cruce });
        self.msg = format!("Transición «{}» al plato {}: empieza en el próximo compás.", ESTILOS[estilo as usize].0, if hacia == 0 { "A" } else { "B" });
    }

    /// Cada cuadro: mueve crossfader, graves, filtro y eco según por dónde va la canción que sale.
    fn mix_transicion_paso(&mut self, ctx: &egui::Context) {
        let Some(tr) = self.mix.transicion.clone() else { return };
        ctx.request_repaint();
        let ahora = ctx.input(|i| i.time);
        let (a, b) = (tr.desde, tr.hacia);
        if let Some(t_fin) = tr.fin {
            // eco y corte: el crossfader quedó al medio para que se oiga la cola del eco; después pasa
            if tr.estilo >= 2 && ahora - t_fin > 2.5 && self.mix.cruce_anim.is_none() && (self.mix.mezcla.cruce - lado_de(b)).abs() > 0.01 {
                self.mix.cruce_anim = Some((ahora, self.mix.mezcla.cruce, lado_de(b), 1.0));
            }
            // la que salió ya calló (o se apagó su eco): queda como estaba antes
            if ahora - t_fin > 4.0 {
                restaurar(&mut self.mix.platos[a].k, &tr.k0[a]);
                self.mix.transicion = None;
            }
            return;
        }
        // si se paró alguno de los dos a mano, se cancela
        if !self.mix_sonando(b) || self.mix.platos[b].pista.is_none() {
            self.mix_transicion();
            return;
        }
        // si mueves el crossfader a mano, mandas tú: se cancela y queda todo como estaba
        if (self.mix.mezcla.cruce - tr.cruce_puesto).abs() > 0.03 {
            let cruce = self.mix.mezcla.cruce;
            self.mix_transicion();
            self.mix.mezcla.cruce = cruce;
            self.msg = "Transición cancelada: moviste el crossfader.".into();
            return;
        }
        let b_out = self.mix_tiempo(a);
        if b_out < tr.inicio && self.mix_sonando(a) {
            return;
        }
        let t = if tr.largo <= 0.0 { 1.0 } else { (b_out - tr.inicio) / tr.largo };
        let t = if self.mix_sonando(a) { t } else { 1.0 };
        let lado = lado_de;
        let cruce = |u: f32| lado(a) + (lado(b) - lado(a)) * u;
        let (k0a, k0b) = (tr.k0[a], tr.k0[b]);
        match tr.estilo {
            // suave: crossfader despacio y a la mitad se cambian los graves
            0 => {
                self.mix.mezcla.cruce = cruce(suave(t));
                let mitad = t >= 0.5;
                self.mix.platos[b].k.eq[0] = if mitad { k0b.eq[0] } else { -26.0 };
                self.mix.platos[a].k.eq[0] = if mitad { -26.0 } else { k0a.eq[0] };
                self.mix.platos[a].k.eq[2] = k0a.eq[2] - 8.0 * suave(t);
            }
            // filtro: la que sale se queda sin graves de a poco; la nueva se abre desde lo oscuro
            1 => {
                self.mix.mezcla.cruce = cruce(suave(t));
                self.mix.platos[a].k.filtro = 0.9 * (t.clamp(0.0, 1.0) as f32).powf(1.4);
                self.mix.platos[b].k.filtro = -0.8 * (1.0 - suave(t / 0.6));
                let mitad = t >= 0.5;
                self.mix.platos[b].k.eq[0] = if mitad { k0b.eq[0] } else { -26.0 };
                self.mix.platos[a].k.eq[0] = if mitad { -26.0 } else { k0a.eq[0] };
            }
            // eco: la nueva entra sin graves; al final, eco en la que sale y crossfader de golpe
            2 => {
                if t < 0.75 {
                    self.mix.mezcla.cruce = cruce(0.5 * suave(t / 0.75));
                } else {
                    self.mix.platos[a].k.fx[0] = true;
                    self.mix.platos[a].k.fx_cant[0] = 0.75;
                    self.mix.platos[a].k.eq[0] = -26.0;
                    self.mix.platos[b].k.eq[0] = k0b.eq[0];
                    self.mix.mezcla.cruce = cruce(0.5);
                }
            }
            // corte: entra de golpe; la que sale suena un tiempo más con eco (sin graves) y se calla
            _ => {
                self.mix.platos[a].k.fx[0] = true;
                self.mix.platos[a].k.fx_cant[0] = 0.75;
                self.mix.platos[a].k.eq[0] = -26.0;
                self.mix.mezcla.cruce = cruce(0.5);
            }
        }
        if t >= 1.0 {
            // terminó: la nueva queda sola y como estaba; la que salió se para (su eco sigue sonando)
            // (con eco el crossfader queda al medio un rato para que se oiga la cola)
            if tr.estilo < 2 {
                self.mix.mezcla.cruce = lado(b);
            }
            restaurar(&mut self.mix.platos[b].k, &k0b);
            if self.mix_sonando(a) {
                dj::enviar(DjCmd::Tocar { p: a, on: false });
            }
            if let Some(x) = self.mix.transicion.as_mut() {
                x.fin = Some(ahora);
            }
            self.msg = format!("Transición lista: suena el plato {}.", if b == 0 { "A" } else { "B" });
        }
        let cruce = self.mix.mezcla.cruce;
        if let Some(x) = self.mix.transicion.as_mut() {
            x.cruce_puesto = cruce;
        }
    }

    /// Disquito de la lista: si esa canción está en escucha previa, se calla y vuelve al principio;
    /// si no, empieza a sonar desde el principio (y calla la que estuviera sonando).
    pub(super) fn mix_previa(&mut self, ruta: &Path) {
        let esta = self.mix.previa.as_ref().is_some_and(|(r, _)| r == ruta) || self.mix.previa_carga.as_ref().is_some_and(|(r, _)| r == ruta);
        self.mix_previa_parar();
        if esta {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let r = ruta.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(media::decode(&r));
        });
        self.mix.previa_carga = Some((ruta.to_path_buf(), rx));
    }

    pub(super) fn mix_previa_parar(&mut self) {
        self.mix.previa_vista = false;
        if self.mix.previa.take().is_some() {
            dj::enviar(DjCmd::Previa(None));
        }
        self.mix.previa_carga = None;
    }

    /// Escucha previa: (ruta, avance 0..1 o None si todavía se está abriendo).
    pub(super) fn mix_previa_estado(&self) -> Option<(&Path, Option<f32>)> {
        if let Some((r, _)) = &self.mix.previa_carga {
            return Some((r, None));
        }
        let (r, dur) = self.mix.previa.as_ref()?;
        let s = dj::estado().previa().unwrap_or(0.0);
        Some((r, Some((s / dur.max(0.01)).clamp(0.0, 1.0) as f32)))
    }

    /// Roll: mientras mantienes el pad, repite un trozo cortito (de 1/32 a 4 tiempos) que empieza
    /// en el trozo de ese largo donde va la canción; al soltar, la canción sigue donde habría ido
    /// (como si no lo hubieras tocado). No toca el largo del bucle de la fila del bucle.
    pub(super) fn mix_roll(&mut self, p: usize, pad: usize, beats: f32) {
        let Some(t) = &self.mix.platos[p].pista else { return };
        let primer = t.an.primer_beat;
        let largo = self.mix_beat(p) * beats as f64;
        let pos = self.mix_pos(p);
        let a = (primer + ((pos - primer) / largo).floor() * largo).max(0.0);
        let slip_antes = self.mix.platos[p].k.slip;
        // el slip tiene que llegar al motor antes que el bucle
        self.mix.platos[p].k.slip = true;
        let k = self.mix.platos[p].k;
        dj::enviar(DjCmd::Perillas { p, k });
        self.mix.platos[p].k_env = Some(k);
        self.mix.platos[p].bucle = Some((a, a + largo));
        dj::enviar(DjCmd::Bucle { p, b: Some((a, a + largo)) });
        self.mix.platos[p].roll = Some((pad, slip_antes));
    }

    /// Stop (botón cuadrado): para el plato y lo deja al principio de la canción.
    pub(super) fn mix_stop(&mut self, p: usize) {
        if self.mix.platos[p].pista.is_none() {
            return;
        }
        self.mix_soltar_roll(p);
        dj::enviar(DjCmd::Tocar { p, on: false });
        self.mix.automix_pausa = self.mix.automix;
        self.mix_ir(p, 0.0);
    }

    /// Suelta el pad de roll o de slicer que esté apretado: quita su bucle y deja el slip como estaba.
    pub(super) fn mix_soltar_roll(&mut self, p: usize) {
        if let Some((_, slip)) = self.mix.platos[p].roll.take() {
            self.mix.platos[p].bucle = None;
            dj::enviar(DjCmd::Bucle { p, b: None });
            self.mix.platos[p].k.slip = slip;
        }
    }

    /// Tu canción del estudio en un plato: se arma la canción entera (como al exportar) y se carga
    /// con el tempo del proyecto, para compararla con una canción de referencia o mezclarla.
    pub(super) fn mix_mi_cancion(&mut self, p: usize) {
        self.mix_pedir_cargar(p, PathBuf::from(RUTA_MI_CANCION));
    }

    fn mix_preparar_mi_cancion(&mut self, p: usize) {
        if let Some(t) = &self.mix.platos[p].pista {
            self.mix.platos[p].anterior = Some((t.ruta.clone(), self.mix_pos(p)));
        }
        self.plugins_store_state();
        let mut bank = self.bank();
        media::ensure(&self.p, &self.plat.data_dir, &mut bank.files);
        let mut setup = self.export_setup();
        let proj = self.p.clone();
        let bpm = self.p.bpm;
        let av = Arc::new(AtomicU32::new(0));
        let av2 = av.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let cancel = AtomicBool::new(false);
            let data = crate::engine::render_song_with(&proj, &bank, 44_100.0, &av2, &cancel, &mut setup);
            let res = if data.iter().all(|x| x.abs() < 1e-5) {
                Err("tu canción está en silencio (¿la Playlist está vacía?)".to_string())
            } else {
                let b = Buf { ch: 2, sr: 44_100.0, data };
                let mut an = dj::analizar(&b);
                // el tempo y el primer tiempo se saben exactos: los del proyecto
                an.bpm = bpm;
                an.primer_beat = 0.0;
                Ok((Arc::new(b), an))
            };
            let _ = tx.send(res);
        });
        let nombre = if self.p.name.trim().is_empty() { "Tu canción".to_string() } else { self.p.name.clone() };
        self.msg = format!("Preparando «{nombre}» para el plato {}…", if p == 0 { "A" } else { "B" });
        self.mix.platos[p].cargando = Some((rx, nombre, PathBuf::from(RUTA_MI_CANCION)));
        self.mix.preparando = Some((p, av));
    }

    /// Lleva al estudio lo que hay en un plato: el bucle puesto (o la canción entera), toda o solo
    /// una parte (0 voz, 1 batería, 2 bajo, 3 lo demás). `sampler` = a un NN Sampler nuevo en el
    /// Channel Rack; si no, a una pista nueva de la Playlist, ajustado al tempo del proyecto.
    pub(super) fn mix_al_estudio(&mut self, p: usize, parte: Option<usize>, sampler: bool) {
        let Some(t) = &self.mix.platos[p].pista else { return };
        let fuente: &Buf = match parte {
            None => &t.buf,
            Some(i) => match self.mix.platos[p].partes_buf.as_ref().and_then(|v| v.get(i)) {
                Some(b) => b,
                None => return,
            },
        };
        let bucle = self.mix.platos[p].bucle.filter(|_| self.mix.platos[p].roll.is_none());
        let (a, z) = bucle.unwrap_or((0.0, fuente.secs() as f64));
        let (fa, fz) = ((a * fuente.sr as f64) as usize, ((z * fuente.sr as f64) as usize).min(fuente.frames()));
        if fz <= fa + 16 {
            return;
        }
        let ch = fuente.ch;
        let buf = Buf { ch, sr: fuente.sr, data: fuente.data[fa * ch..fz * ch].to_vec() };
        let que = parte.map(|i| dj::PARTES[i]).unwrap_or("");
        let base = if que.is_empty() { t.nombre.clone() } else { format!("{} ({que})", t.nombre) };
        let base: String = base.chars().take(40).collect();
        let base = if bucle.is_some() { format!("{base} - bucle") } else { base };
        let semitonos = self.mix.platos[p].k.semitonos;
        let bpm = t.an.bpm;
        if sampler {
            self.mix_a_sampler(buf, &base);
        } else if let Some(tr) = self.mix_a_playlist(buf, &base, bpm, semitonos) {
            self.msg = format!("«{base}» está en la pista {} de la Playlist, ajustado a {:.0} BPM.", tr + 1, self.p.bpm);
        }
    }

    /// Guarda un audio en la carpeta del proyecto y lo pone en una pista libre de la Playlist (desde
    /// el principio), en un canal de audio nuevo. `bpm` > 0 lo estira al tempo del proyecto.
    /// Devuelve la pista.
    pub(super) fn mix_a_playlist(&mut self, b: Buf, base: &str, bpm: f32, semitonos: f32) -> Option<u32> {
        if self.p.channels.len() >= crate::engine::MAX_CH {
            self.msg = "No caben más canales en el proyecto.".into();
            return None;
        }
        let name = self.mix_guardar(&b, base)?;
        let secs = b.secs();
        self.registrar_arc(&name, Arc::new(b));
        self.snap();
        let ch = self.p.new_id();
        let mut c = Channel::new(ch, Inst::Audio);
        c.name = base.chars().take(22).collect();
        c.vol = 0.8;
        self.p.channels.push(c);
        let largo = if bpm > 0.0 { secs * bpm / self.p.bpm } else { secs };
        let mut len = ((largo as f64 / self.p.step_secs()).round() as u32).max(1);
        if bpm > 0.0 && len % 4 != 0 && len > 4 {
            len = len.div_ceil(4) * 4;
        }
        let track = self.free_track(0, len);
        self.ensure_tracks(track + 1);
        self.p.tracks[track as usize] = base.chars().take(22).collect();
        let id = self.p.new_id();
        self.p.audio_clips.push(AudioClip { id, ch, track, start: 0, len, off: 0.0, takes: vec![name], active: 0, gain: 1.0, pitch: semitonos, bpm, fade_in: 0.0, fade_out: 0.0, reverse: false });
        self.cambios = true;
        self.send();
        Some(track)
    }

    /// Guarda un audio en la carpeta del proyecto y lo pone en un NN Sampler nuevo.
    fn mix_a_sampler(&mut self, b: Buf, base: &str) {
        if self.p.channels.len() >= crate::engine::MAX_CH {
            self.msg = "No caben más canales en el proyecto.".into();
            return;
        }
        let Some(name) = self.mix_guardar(&b, base) else { return };
        let largo = b.secs();
        let b = Arc::new(b);
        let cortes = if largo > 1.2 { media::onsets(&b, 0.5, 16) } else { vec![] };
        self.registrar_arc(&name, b);
        self.snap();
        let id = self.p.new_id();
        let mut c = Channel::new(id, Inst::Sampler);
        c.name = base.chars().take(22).collect();
        c.smp.file = name;
        c.smp.oneshot = true;
        c.smp.slices = cortes;
        c.vol = 0.8;
        self.p.channels.push(c);
        self.sel_ch = id;
        self.cambios = true;
        self.send();
        self.msg = format!("«{base}» está en un NN Sampler nuevo del Channel Rack ({largo:.1} s).");
    }

    /// Escribe el audio como WAV en la carpeta de audio del proyecto; devuelve su nombre.
    fn mix_guardar(&mut self, b: &Buf, base: &str) -> Option<String> {
        let dir = self.plat.data_dir.join("audio");
        let _ = std::fs::create_dir_all(&dir);
        let name = super::herramientas_ui::nombre_libre(&dir, &crate::export::safe_name(base));
        match media::write_wav(&dir.join(&name), b) {
            Ok(()) => Some(name),
            Err(e) => {
                self.msg = format!("No se pudo guardar el audio: {e}");
                None
            }
        }
    }

    /// Tiempo (0 a 7) de los 8 del slicer donde va la canción.
    pub(super) fn mix_slice_actual(&self, p: usize) -> Option<usize> {
        let t = self.mix.platos[p].pista.as_ref()?;
        let b = self.mix_beat(p);
        Some((((self.mix_pos(p) - t.an.primer_beat) / b).floor().rem_euclid(8.0)) as usize)
    }

    /// Trabajo de cada cuadro: cargas, separaciones, AutoMix, perillas y grabación.
    pub(super) fn mix_paso(&mut self, ctx: &egui::Context) {
        // audios para el sampler
        let mut i = 0;
        while i < self.mix.cargas_sample.len() {
            match self.mix.cargas_sample[i].2.try_recv() {
                Ok(res) => {
                    let (n, nombre, _) = self.mix.cargas_sample.remove(i);
                    match res {
                        Ok(b) => {
                            dj::enviar(DjCmd::AsignarSample { n, buf: Arc::new(b) });
                            if let Some(s) = self.mix.nombres_sample.get_mut(n) {
                                *s = nombre.clone();
                            }
                            self.msg = format!("«{nombre}» quedó en el pad {} del sampler.", n + 1);
                        }
                        Err(e) => self.msg = format!("No se pudo abrir «{nombre}»: {e}"),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    i += 1;
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                Err(_) => {
                    self.mix.cargas_sample.remove(i);
                }
            }
        }
        // escucha previa abierta: empieza a sonar
        if let Some(res) = self.mix.previa_carga.as_ref().and_then(|(_, rx)| rx.try_recv().ok()) {
            let (ruta, _) = self.mix.previa_carga.take().unwrap();
            match res {
                Ok(b) => {
                    let dur = b.secs() as f64;
                    dj::enviar(DjCmd::Previa(Some(Arc::new(b))));
                    self.mix.previa = Some((ruta, dur));
                }
                Err(e) => self.msg = format!("No se pudo escuchar: {e}"),
            }
        }
        if self.mix.previa_carga.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        if self.mix.previa.is_some() {
            // terminó sola (el motor tarda un bloque en arrancarla: se da por terminada solo
            // después de haberla visto sonar)
            match dj::estado().previa() {
                Some(_) => self.mix.previa_vista = true,
                None if self.mix.previa_vista => {
                    self.mix.previa = None;
                    self.mix.previa_vista = false;
                }
                None => {}
            }
            ctx.request_repaint();
        }
        // cargas terminadas
        for p in 0..2 {
            let listo = self.mix.platos[p].cargando.as_ref().and_then(|(rx, _, _)| rx.try_recv().ok());
            if let Some(res) = listo {
                let (_, nombre, ruta) = self.mix.platos[p].cargando.take().unwrap();
                match res {
                    Ok((buf, an)) => {
                        let dur = buf.secs() as f64;
                        dj::enviar(DjCmd::Cargar { p, buf: Some(buf.clone()) });
                        let d = &mut self.mix.platos[p];
                        d.k.bpm = an.bpm;
                        d.k.primer_beat = an.primer_beat as f32;
                        d.k.tempo = 1.0;
                        d.volver_tempo = None;
                        d.estabilizar = false;
                        d.k.mudo = [false; 4];
                        d.cue = an.primer_beat;
                        d.cues = [None; 8];
                        d.bucle = None;
                        d.partes = false;
                        d.partes_buf = None;
                        d.separando = None;
                        self.msg = format!("«{nombre}» en el plato {} · {:.1} BPM · {}", if p == 0 { "A" } else { "B" }, an.bpm, an.tono);
                        let cue = self.mix.platos[p].ir_al_cargar.take().unwrap_or(an.primer_beat);
                        self.mix.info.insert(ruta.clone(), (an.bpm, an.tono.clone(), dur));
                        let d = &mut self.mix.platos[p];
                        d.pista = Some(Pista { nombre, ruta, buf, an, dur });
                        dj::enviar(DjCmd::Ir { p, s: cue });
                    }
                    Err(e) => self.msg = format!("No se pudo abrir «{nombre}»: {e}"),
                }
            }
            if self.mix.platos[p].cargando.is_some() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            // partes separadas
            let partes = self.mix.platos[p].separando.as_ref().and_then(|(rx, _)| rx.try_recv().ok());
            if let Some(v) = partes {
                self.mix.platos[p].separando = None;
                self.mix.platos[p].partes = true;
                self.mix.platos[p].modo_pads = 3;
                self.mix.platos[p].partes_buf = Some(v.clone());
                dj::enviar(DjCmd::Partes { p, partes: Some(v) });
                self.msg = "Partes listas: en los pads silencia o deja sola la voz, la batería, el bajo o lo demás.".into();
            }
            if self.mix.platos[p].separando.is_some() {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
        // canciones que ya sonaron
        for p in 0..2 {
            if self.mix_sonando(p) {
                if let Some(t) = &self.mix.platos[p].pista {
                    if !self.mix.tocadas.contains(&t.ruta) {
                        self.mix.tocadas.insert(t.ruta.clone());
                    }
                }
            }
        }
        // crossfader animado (AutoMix)
        if let Some((t0, a, b, dur)) = self.mix.cruce_anim {
            let t = ((ctx.input(|i| i.time) - t0) as f32 / dur.max(0.1)).clamp(0.0, 1.0);
            let k = t * t * (3.0 - 2.0 * t);
            self.mix.mezcla.cruce = a + (b - a) * k;
            if t >= 1.0 {
                self.mix.cruce_anim = None;
            }
            ctx.request_repaint();
        }
        self.mix_automix(ctx);
        self.mix_transicion_paso(ctx);
        // velocidad que vuelve sola a 0 % (como soltar despacio el control)
        let ahora = ctx.input(|i| i.time);
        let mezclando = self.mix.transicion.as_ref().is_some_and(|t| t.fin.is_none()) || self.mix.cruce_anim.is_some();
        for p in 0..2 {
            let sola = self.mix_sonando(p) && !self.mix_sonando(1 - p);
            let d = &mut self.mix.platos[p];
            if d.estabilizar && sola && !mezclando {
                d.estabilizar = false;
                if (d.k.tempo - 1.0).abs() > 1e-4 && d.volver_tempo.is_none() {
                    // lento, para que no se note: unos 6 a 12 segundos
                    let dur = (6.0 + (d.k.tempo - 1.0).abs() as f64 * 60.0).min(12.0);
                    d.volver_tempo = Some((ahora, d.k.tempo, dur));
                }
            }
        }
        for d in &mut self.mix.platos {
            if let Some((t0, desde, dur)) = d.volver_tempo {
                let t = ((ahora - t0) / dur).clamp(0.0, 1.0) as f32;
                let k = t * t * (3.0 - 2.0 * t);
                d.k.tempo = desde + (1.0 - desde) * k;
                if t >= 1.0 {
                    d.k.tempo = 1.0;
                    d.volver_tempo = None;
                }
                ctx.request_repaint();
            }
        }
        // perillas y mezcla al motor solo cuando cambian
        for p in 0..2 {
            let k = self.mix.platos[p].k;
            if self.mix.platos[p].k_env != Some(k) {
                dj::enviar(DjCmd::Perillas { p, k });
                self.mix.platos[p].k_env = Some(k);
            }
        }
        if self.mix.mezcla_env != Some(self.mix.mezcla) {
            dj::enviar(DjCmd::Mezcla(self.mix.mezcla));
            self.mix.mezcla_env = Some(self.mix.mezcla);
        }
        // niveles con caída suave
        let st = dj::estado();
        for p in 0..2 {
            self.mix.niveles[p] = st.nivel(p).max(self.mix.niveles[p] * 0.86);
        }
        let m = st.master();
        for c in 0..2 {
            self.mix.master[c] = m[c].max(self.mix.master[c] * 0.86);
        }
        // grabación terminada: se guarda en un WAV
        if let Some((data, sr)) = st.grabado.lock().ok().and_then(|mut g| g.take()) {
            let fecha = chrono_simple();
            let ruta = self.plat.export_dir.join(format!("MixEngine {fecha}.wav"));
            let buf = Buf { ch: 2, sr: sr as f32, data };
            let r2 = ruta.clone();
            let copia = buf.data.clone();
            std::thread::spawn(move || {
                let _ = media::write_wav(&r2, &Buf { ch: 2, sr: sr as f32, data: copia });
            });
            // también cae en la Playlist, en una pista nueva (Ctrl+Z la quita)
            match self.mix_a_playlist(buf, "Mezcla MixEngine", 0.0, 0.0) {
                Some(t) => self.msg = format!("Mezcla grabada: está en la pista {} de la Playlist y en {}", t + 1, ruta.display()),
                None => self.msg = format!("Mezcla grabada en {}", ruta.display()),
            }
        }
        // tu canción del estudio lista para un plato
        if let Some((_, av)) = &self.mix.preparando {
            if (0..2).all(|p| self.mix.platos[p].cargando.is_none()) {
                self.mix.preparando = None;
            } else {
                let _ = av;
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
        if (0..2).any(|p| self.mix_sonando(p)) || self.mix.grabando || self.mix.niveles.iter().any(|n| *n > 0.002) {
            ctx.request_repaint();
        }
    }

    /// AutoMix: con la cola llena, el plato libre carga la siguiente canción y, cuando a la que
    /// suena le quedan los segundos del cruce, entra la otra en sync y el crossfader pasa solo.
    fn mix_automix(&mut self, ctx: &egui::Context) {
        // con una transición en curso, AutoMix espera a que termine
        if !self.mix.automix || self.mix.transicion.is_some() {
            return;
        }
        let sonando: Vec<bool> = (0..2).map(|p| self.mix_sonando(p)).collect();
        // ninguno suena: arranca el que tenga canción (o carga la primera de la cola)
        if !sonando[0] && !sonando[1] && self.mix.cruce_anim.is_none() && !self.mix.automix_pausa {
            if let Some(p) = (0..2).find(|&p| self.mix.platos[p].pista.is_some() && self.mix_pos(p) + 1.0 < self.mix.platos[p].pista.as_ref().map(|t| t.dur).unwrap_or(0.0)) {
                dj::enviar(DjCmd::Tocar { p, on: true });
                self.mix.mezcla.cruce = if p == 0 { -1.0 } else { 1.0 };
            } else if !self.mix.cola.is_empty() && self.mix.platos.iter().all(|d| d.cargando.is_none()) {
                let r = self.mix.cola.remove(0);
                self.mix_cargar(0, r);
            }
            return;
        }
        if self.mix.automix_pausa {
            return;
        }
        let Some(a) = (0..2).find(|&p| sonando[p]) else { return };
        let b = 1 - a;
        // el plato libre se prepara con la siguiente de la cola
        if !sonando[b] && self.mix.platos[b].cargando.is_none() {
            let terminada = self.mix.platos[b].pista.as_ref().is_none_or(|t| self.mix_pos(b) > t.dur - 1.0);
            if terminada && !self.mix.cola.is_empty() {
                let r = self.mix.cola.remove(0);
                self.mix_cargar(b, r);
                return;
            }
        }
        let Some(ta) = &self.mix.platos[a].pista else { return };
        let queda = (ta.dur - self.mix_pos(a)) / self.mix.platos[a].k.tempo as f64;
        let cruce = self.mix.automix_s as f64;
        if queda <= cruce && !sonando[b] && self.mix.platos[b].pista.is_some() && self.mix.platos[b].cargando.is_none() && self.mix.cruce_anim.is_none() {
            self.mix_sync(b);
            self.mix.platos[b].estabilizar = true;
            dj::enviar(DjCmd::Tocar { p: b, on: true });
            let hasta = if b == 0 { -1.0 } else { 1.0 };
            self.mix.cruce_anim = Some((ctx.input(|i| i.time), self.mix.mezcla.cruce, hasta, queda.max(1.0) as f32));
            self.msg = format!("AutoMix: entra «{}».", self.mix.platos[b].pista.as_ref().map(|t| t.nombre.clone()).unwrap_or_default());
        }
    }

    /// Teclas de MixEngine (con la ventana abierta reemplazan a las del estudio).
    pub(super) fn mix_teclas(&mut self, ctx: &egui::Context) {
        // escribiendo en el buscador (o un número) las teclas son del texto; con el aviso de
        // sustituir abierto, las teclas son del aviso
        if ctx.text_edit_focused() || self.mix.confirmar.is_some() {
            return;
        }
        // Espacio: play / pausa solo del plato que tiene el ratón encima, en cualquier parte de su
        // espacio; fuera de los platos no hace nada (ni aprieta el último botón tocado)
        let espacio = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Space));
        if let Some(m) = ctx.pointer_hover_pos() {
            if let Some(p) = (0..2).find(|&p| self.mix.zonas[p].iter().flatten().any(|r| r.contains(m))) {
                if espacio {
                    self.mix_tocar(p);
                }
                // 1…8: los cues de ese plato (vacío = lo marca, con cue = salta ahí)
                let numeros = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8];
                for (i, k) in numeros.into_iter().enumerate() {
                    if ctx.input_mut(|inp| inp.consume_key(egui::Modifiers::NONE, k)) {
                        self.mix_cue_pad(p, i);
                    }
                }
            }
        }
        let k = |key: Key| ctx.input(|i| i.key_pressed(key) && !i.modifiers.command);
        if k(Key::Q) {
            self.mix_tocar(0);
        }
        if k(Key::I) {
            self.mix_tocar(1);
        }
        if k(Key::W) {
            self.mix_cue_rapido(0);
        }
        if k(Key::O) {
            self.mix_cue_rapido(1);
        }
        if k(Key::E) {
            self.mix_sync(0);
        }
        if k(Key::P) {
            self.mix_sync(1);
        }
        if k(Key::T) {
            self.mix_transicion();
        }
        let dx = ctx.input(|i| (i.key_down(Key::ArrowRight) as i32 - i.key_down(Key::ArrowLeft) as i32) as f32);
        if dx != 0.0 {
            self.mix.cruce_anim = None;
            self.mix.mezcla.cruce = (self.mix.mezcla.cruce + dx * 0.03).clamp(-1.0, 1.0);
            ctx.request_repaint();
        }
    }

    /// Cue con un toque (teclado): sonando = vuelve al cue y para; quieto = marca el cue aquí.
    fn mix_cue_rapido(&mut self, p: usize) {
        if self.mix.platos[p].pista.is_none() {
            return;
        }
        if self.mix_sonando(p) {
            dj::enviar(DjCmd::Tocar { p, on: false });
            self.mix.automix_pausa = self.mix.automix;
            let c = self.mix.platos[p].cue;
            self.mix_ir(p, c);
        } else {
            let pos = self.mix_pos(p);
            self.mix.platos[p].cue = self.mix_al_tiempo(p, pos);
            let c = self.mix.platos[p].cue;
            self.mix_ir(p, c);
        }
    }

    // ============================ interfaz ============================

    /// Prueba: NN_MIX=1 abre MixEngine al arrancar; NN_MIX=ruta1;ruta2 además carga esas canciones en
    /// los platos A y B y pone a sonar la A.
    pub(super) fn mix_prueba(&mut self) {
        static HECHO: std::sync::Once = std::sync::Once::new();
        HECHO.call_once(|| {
            let Ok(v) = std::env::var("NN_MIX") else { return };
            if !self.mix.abierto {
                self.alternar_mix();
            }
            for (p, r) in v.split(';').filter(|r| r.len() > 2).take(2).enumerate() {
                self.mix_cargar(p, PathBuf::from(r));
                if p == 0 {
                    self.mix.automix = false;
                    self.mix_auto_tocar = true;
                }
            }
        });
        if self.mix_auto_tocar && self.mix.platos[0].pista.is_some() {
            self.mix_auto_tocar = false;
            dj::enviar(DjCmd::Tocar { p: 0, on: true });
            self.mix.mezcla.cruce = -1.0;
        }
    }

    fn mix_separar(&mut self, p: usize) {
        let Some(t) = &self.mix.platos[p].pista else { return };
        let buf = t.buf.clone();
        let av = Arc::new(AtomicU32::new(0));
        let av2 = av.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut cb = |f: f32| av2.store((f * 1000.0) as u32, Ordering::Relaxed);
            let v = crate::analisis::separar(&buf, crate::analisis::Separar::Cuatro, &mut cb);
            let _ = tx.send(Arc::new(v));
        });
        self.mix.platos[p].separando = Some((rx, av));
        self.msg = "Separando la canción en partes… puedes seguir mezclando mientras tanto.".into();
    }

}

/// Nombre de la canción sin emojis ni símbolos que la fuente de la app no trae (salían como cuadritos).
fn nombre_limpio(n: &str) -> String {
    let t: String = n.chars().map(|c| if c.is_alphanumeric() || " -_.,()&'!¡¿?#+[]".contains(c) { c } else { ' ' }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Fecha y hora para el nombre del archivo grabado (sin depender de otra biblioteca).
fn chrono_simple() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // días desde 1970 a año/mes/día (calendario civil)
    let dias = (s / 86400) as i64;
    let (z, seg) = (dias + 719468, s % 86400);
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y}-{m:02}-{d:02} {:02}.{:02}.{:02}", seg / 3600, seg % 3600 / 60, seg % 60)
}
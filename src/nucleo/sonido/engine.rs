//! Motor de audio: secuenciador + mezcla. El mismo motor sirve para tocar en vivo y para exportar.
//! Procesa por bloques: voces → canales (EQ, NN Dynamics con sidechain, plugins) → buses → master.
use crate::dsp::*;
use crate::fx::{Comp, Eq6, Limiter, Space, Verb};
use crate::loudness::Lufs;
use crate::media::{proc_key, Buf, Files};
use crate::project::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

pub const MAX_CH: usize = 64;
pub const BLOCK: usize = 256;
/// muestras de anticipación al programar pasos
const LOOKAHEAD: f64 = 256.0;

/// Lo que entra por el micrófono, para escucharse mientras se graba.
pub struct Monitor {
    /// muestras que llegan del micrófono ya recortadas (al máximo): el micrófono entra demasiado fuerte
    pub recortes: AtomicU32,
    pub cola: std::sync::Mutex<std::collections::VecDeque<f32>>,
    pub sr: AtomicU32,
    pub on: AtomicBool,
    /// volumen (f32 en bits)
    pub gain: AtomicU32,
    /// autotune en vivo: encendido, velocidad de corrección (f32 en bits), tónica y escala de NN Tune
    pub tune_on: AtomicBool,
    pub tune_speed: AtomicU32,
    pub tune_key: AtomicU32,
    pub tune_scale: AtomicU32,
    pub tune_mask: AtomicU32,
    pub tune_estilo: AtomicU32,
    /// seguir los acordes de la canción (si hay un acorde de 3 notas o más)
    pub seguir: AtomicBool,
    /// algoritmo de NN Tune y volumen de la armonía (f32 en bits)
    pub tune_alg: AtomicU32,
    pub tune_mezcla: AtomicU32,
    /// paneo (-1…1) y reverberación (0…1) de la voz que te escuchas (f32 en bits)
    pub pan: AtomicU32,
    pub reverb: AtomicU32,
    /// acorde que suena ahora (máscara de 12 bits)
    pub acorde: AtomicU32,
    /// nota cantada (f32 en bits; 0 = nada) y nota corregida (+1; 0 = ninguna)
    pub cantada: AtomicU32,
    pub objetivo: AtomicU32,
    /// quitar ruido del micrófono (solo PC; prendido y tipo se fijan al abrir el micrófono),
    /// motor para cantar (si no, el de hablar) e intensidad 0..1 (f32 en bits)
    pub ruido_on: AtomicBool,
    pub ruido_canto: AtomicBool,
    pub ruido_int: AtomicU32,
    /// canal de guitarra o bajo que se toca en vivo (0 = voz): lo que entra pasa por los efectos
    /// de ese canal (amplificador, pedales) en vez del nivelador y el autotune de la voz
    pub instrumento: AtomicU32,
}

/// Estado compartido con la interfaz (solo atómicos, sin bloqueos).
pub struct Status {
    pub playing: AtomicBool,
    pub pos_steps: AtomicU64,
    pub meters: Vec<AtomicU32>,
    pub master: [AtomicU32; 2],
    /// reducción de ganancia (dB) del compresor y del limitador del master
    pub gr: [AtomicU32; 2],
    /// nivel de entrada del micrófono mientras se graba
    pub input: AtomicU32,
    /// sonoridad: momentánea, corto plazo e integrada (LUFS) y pico (lineal)
    pub lufs: [AtomicU32; 3],
    pub tpeak: AtomicU32,
    /// carga del hilo de audio (0..1)
    pub load: AtomicU32,
    /// últimas muestras del master (mono) para el analizador de espectro
    pub scope: std::sync::Mutex<Vec<f32>>,
    /// últimas muestras estéreo del master (L, R intercaladas) para el osciloscopio y el vectorscopio
    pub estereo: std::sync::Mutex<Vec<f32>>,
    pub monitor: Monitor,
    /// metrónomo: volumen (f32 en bits), sonido (0 clásico, 1 madera, 2 electrónico, 3 suave),
    /// acento en el primer tiempo y subdivisión (0 negras, 1 corcheas)
    pub metro_vol: AtomicU32,
    pub metro_sonido: AtomicU32,
    pub metro_acento: AtomicBool,
    pub metro_sub: AtomicU32,
    /// el audio o el micrófono se cortaron (cambio de dispositivo, la app volvió del fondo): hay que reconectar
    pub audio_caido: AtomicBool,
    pub mic_caido: AtomicBool,
}
impl Default for Status {
    fn default() -> Self {
        Status::new()
    }
}
impl Status {
    pub fn new() -> Status {
        let z = || AtomicU32::new(0);
        Status {
            playing: AtomicBool::new(false),
            pos_steps: AtomicU64::new(0f64.to_bits()),
            meters: (0..MAX_CH).map(|_| z()).collect(),
            master: [z(), z()],
            gr: [z(), z()],
            input: z(),
            lufs: [AtomicU32::new((-70f32).to_bits()), AtomicU32::new((-70f32).to_bits()), AtomicU32::new((-70f32).to_bits())],
            tpeak: z(),
            load: z(),
            scope: std::sync::Mutex::new(vec![0.0; 2048]),
            estereo: std::sync::Mutex::new(vec![0.0; 2048]),
            metro_vol: AtomicU32::new(0.8f32.to_bits()),
            metro_sonido: AtomicU32::new(0),
            metro_acento: AtomicBool::new(true),
            metro_sub: AtomicU32::new(0),
            audio_caido: AtomicBool::new(false),
            mic_caido: AtomicBool::new(false),
            monitor: Monitor {
                recortes: AtomicU32::new(0),
                cola: std::sync::Mutex::new(std::collections::VecDeque::with_capacity(48_000)),
                sr: AtomicU32::new(48_000),
                on: AtomicBool::new(false),
                gain: AtomicU32::new(0.8f32.to_bits()),
                tune_on: AtomicBool::new(false),
                tune_speed: AtomicU32::new(0.3f32.to_bits()),
                tune_key: AtomicU32::new(0),
                tune_scale: AtomicU32::new(0),
                tune_mask: AtomicU32::new(0),
                tune_estilo: AtomicU32::new(0),
                seguir: AtomicBool::new(false),
                tune_alg: AtomicU32::new(0),
                tune_mezcla: AtomicU32::new(1.0f32.to_bits()),
                pan: AtomicU32::new(0),
                reverb: AtomicU32::new(0),
                acorde: AtomicU32::new(0),
                cantada: AtomicU32::new(0),
                objetivo: AtomicU32::new(0),
                ruido_on: AtomicBool::new(false),
                ruido_canto: AtomicBool::new(true),
                ruido_int: AtomicU32::new(0.7f32.to_bits()),
                instrumento: AtomicU32::new(0),
            },
        }
    }
    pub fn pos(&self) -> f64 {
        f64::from_bits(self.pos_steps.load(Ordering::Relaxed))
    }
    pub fn meter(&self, i: usize) -> f32 {
        self.meters.get(i).map(|a| f32::from_bits(a.swap(0, Ordering::Relaxed))).unwrap_or(0.0)
    }
    pub fn master(&self) -> [f32; 2] {
        [f32::from_bits(self.master[0].swap(0, Ordering::Relaxed)), f32::from_bits(self.master[1].swap(0, Ordering::Relaxed))]
    }
    pub fn lufs(&self) -> [f32; 3] {
        [0, 1, 2].map(|i| f32::from_bits(self.lufs[i].load(Ordering::Relaxed)))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Pattern(u32),
    Song,
}

/// Evento de nota para un plugin (desplazamiento en muestras dentro del bloque).
#[derive(Clone, Copy, Debug)]
pub struct Ev {
    pub at: u32,
    pub on: bool,
    pub note: u8,
    pub vel: f32,
}

/// Procesador externo (plugin) que vive en el hilo de audio.
pub trait Proc: Send {
    fn uid(&self) -> u32;
    /// Efecto: procesa en el lugar. Instrumento: escribe su salida (los buffers llegan en cero).
    fn process(&mut self, l: &mut [f32], r: &mut [f32], ev: &[Ev]);
    /// Automatización de un parámetro (valor normalizado 0..1).
    fn set_param(&mut self, _id: u32, _v: f64) {}
    /// Se llama en el hilo de audio antes de retirar el procesador.
    fn stop(&mut self) {}
}

pub enum Cmd {
    Project(Box<Project>),
    Play { mode: Mode, from_step: u32 },
    /// precuenta: tantos pasos de metrónomo antes de que arranque la canción
    Precuenta(u32),
    Stop,
    SetMode(Mode),
    Metronome(bool),
    /// un golpe de metrónomo para escuchar el sonido elegido
    ClicPrueba,
    /// escuchar sin el masterizado (para comparar)
    SinMaster(bool),
    Preview { ch: u32, m: u8, v: f32 },
    /// teclado MIDI: nota sostenida hasta NoteOff
    NoteOn { ch: u32, m: u8, v: f32 },
    /// nota tocada en vivo desde el piano de la app, con su volumen (1 = normal, hasta 2)
    NoteOnVol { ch: u32, m: u8, v: f32, g: f32 },
    NoteOff { ch: u32, m: u8 },
    /// piano de verdad para tocar en vivo (programa General MIDI de NN Banco), aparte de los canales.
    /// `sala`: con sala de conciertos (el «Gran concierto»); `corto`: se suelta solo (clic en una tecla)
    PianoReal { on: bool, m: u8, v: f32, g: f32, prog: u16, sala: bool, corto: bool },
    /// Toma de audio procesada para (patrón, canal); None la borra.
    Sample { pat: u32, ch: u32, data: Option<(Arc<Vec<f32>>, f32)> },
    /// Archivo de audio (o variante procesada) disponible para samplers y clips.
    File { key: String, buf: Option<Arc<Buf>> },
    /// Escucha previa del navegador (None la detiene).
    PreviewFile(Option<Arc<Buf>>),
    /// Plugins de efecto de un canal (0 = master), en cualquier orden (se ordenan por uid).
    Inserts { ch: u32, procs: Vec<Box<dyn Proc>> },
    /// Instrumento externo de un canal.
    Instrument { ch: u32, proc: Option<Box<dyn Proc>> },
}

pub type Samples = HashMap<(u32, u32), (Arc<Vec<f32>>, f32)>;

/// Todo el audio que necesita el motor además del proyecto.
#[derive(Clone, Default)]
pub struct Bank {
    pub takes: Samples,
    pub files: Files,
}

struct Click {
    delay: u32,
    t: f32,
    f: f32,
    a: f32,
    /// caída del golpe (segundos) y si suena como madera (con un poco de ruido)
    dec: f32,
    ruido: f32,
}

#[derive(Clone, Copy)]
struct Trig {
    /// ganancia y paneo de la pista de la playlist
    tg: f32,
    tp: f32,
    ci: usize,
    m: f32,
    v: f32,
    len: f32,
    delay: u32,
    seed: u32,
}

pub struct Engine {
    pub sr: f32,
    pub proj: Project,
    mode: Mode,
    playing: bool,
    /// muestras desde que empezó la reproducción
    pos: f64,
    /// paso donde empezó y próximo paso a programar (contado desde el inicio)
    start: u64,
    k: u64,
    song_done_at: Option<f64>,
    voices: Vec<Voice>,
    strips: Vec<Strip>,
    chl: Vec<Vec<f32>>,
    chr: Vec<Vec<f32>>,
    quiet: Vec<u32>,
    /// estado de los efectos NN de cada canal (por id; 0 = master)
    efectos: std::collections::HashMap<u32, Vec<crate::efectos::Proceso>>,
    tl: Vec<f32>,
    tr: Vec<f32>,
    mixl: Vec<f32>,
    mixr: Vec<f32>,
    brev: Vec<f32>,
    bdly: Vec<f32>,
    bspc: Vec<f32>,
    peaks: Vec<f32>,
    prev_g: Vec<[f32; 5]>,
    prev_master: f32,
    verb: Verb,
    space: Space,
    delay: Delay,
    meq: Eq6,
    mcomp: Comp,
    limiter: Limiter,
    samples: Samples,
    files: Files,
    vinyl: Vinyl,
    /// nivel actual del vinilo (sube al reproducir y se apaga suave al detener)
    vinyl_g: f32,
    metro: bool,
    clicks: Vec<Click>,
    preview_n: u32,
    status: Arc<Status>,
    pub offline: bool,
    /// stems: sin la cadena del master (EQ, compresor, plugins, limitador, vinilo)
    pub bypass_master: bool,
    lufs: Lufs,
    lufs_blocks: usize,
    inserts: HashMap<u32, Vec<Box<dyn Proc>>>,
    insts: HashMap<u32, Box<dyn Proc>>,
    /// instrumentos de NN Banco por canal
    bancos: HashMap<u32, crate::banco::Banco>,
    /// piano para tocar en vivo con su sonido propio (opción «Sonido» del piano)
    piano: Option<crate::banco::Banco>,
    piano_ev: Vec<Ev>,
    piano_prog: u16,
    piano_g: f32,
    /// «Gran concierto»: el piano pasa por una sala de conciertos ancha
    piano_sala: bool,
    piano_fx: Vec<(crate::efectos::EfectoP, crate::efectos::Proceso)>,
    /// notas tocadas con un clic que se sueltan solas: (cuándo, nota)
    piano_suelta: Vec<(u64, u8)>,
    pev: Vec<(u32, u64, Ev)>,
    evbuf: Vec<Ev>,
    clock: u64,
    trash: Option<Sender<Box<dyn Proc>>>,
    prev_voice: Option<Voice>,
    trigs: Vec<Trig>,
    auto_now: Vec<(AutoTarget, f32, u64)>,
    mon_buf: Vec<f32>,
    mon_last: f32,
    mon_frac: f64,
    /// cuadros que pide la tarjeta de sonido en cada llamada (el colchón de la escucha debe cubrirlos)
    mon_cb: usize,
    mon_listo: bool,
    mon_tune: crate::fx::TuneLive,
    mon_tune_on: bool,
    /// nivelador de la voz (envolvente y ganancia) y reverberación de la escucha
    mon_env: f32,
    mon_agc: f32,
    /// pico reciente de la voz y ganancia del limitador de la escucha
    mon_pico: f32,
    mon_lim: f32,
    mon_verb: crate::fx::Verb,
    /// efectos del canal de guitarra o bajo que se toca en vivo y bloques de trabajo
    mon_fx: Vec<crate::efectos::Proceso>,
    mon_fx_ch: u32,
    mon_l: Vec<f32>,
    mon_r: Vec<f32>,
    /// última nota tocada en cada canal (para el glide del sintetizador)
    ultima_nota: Vec<f32>,
    /// pads con capas en ronda: cuál toca en el próximo golpe
    ronda: Vec<usize>,
    /// muestras de precuenta que faltan y muestras ya contadas
    precuenta: u64,
    precuenta_pos: u64,
    /// llamadas seguidas en silencio total estando detenido (con muchas, el motor descansa)
    reposo: u32,
}

impl Engine {
    pub fn new(sr: f32, proj: Project, status: Arc<Status>) -> Engine {
        let buf = || vec![0f32; BLOCK];
        let mut e = Engine {
            sr,
            proj,
            mode: Mode::Song,
            playing: false,
            pos: 0.0,
            start: 0,
            k: 0,
            song_done_at: None,
            voices: Vec::with_capacity(1024),
            strips: vec![],
            chl: (0..MAX_CH).map(|_| buf()).collect(),
            chr: (0..MAX_CH).map(|_| buf()).collect(),
            quiet: vec![u32::MAX; MAX_CH],
            efectos: std::collections::HashMap::new(),
            tl: buf(),
            tr: buf(),
            mixl: buf(),
            mixr: buf(),
            brev: buf(),
            bdly: buf(),
            bspc: buf(),
            peaks: vec![0.0; MAX_CH],
            prev_g: vec![[0.0; 5]; MAX_CH],
            prev_master: -1.0,
            verb: Verb::new(sr),
            space: Space::new(sr),
            delay: Delay::new(sr),
            meq: Eq6::default(),
            mcomp: Comp::default(),
            limiter: Limiter::default(),
            samples: HashMap::new(),
            files: HashMap::new(),
            vinyl: Vinyl::new(sr),
            vinyl_g: 0.0,
            metro: false,
            clicks: Vec::with_capacity(16),
            preview_n: 0,
            status,
            offline: false,
            bypass_master: false,
            lufs: Lufs::new(sr),
            lufs_blocks: 0,
            inserts: HashMap::new(),
            insts: HashMap::new(),
            bancos: HashMap::new(),
            piano: None,
            piano_ev: Vec::new(),
            piano_prog: 0,
            piano_g: 1.0,
            piano_sala: false,
            piano_fx: Vec::new(),
            piano_suelta: Vec::new(),
            pev: Vec::with_capacity(512),
            evbuf: Vec::with_capacity(256),
            clock: 0,
            trash: None,
            prev_voice: None,
            trigs: Vec::with_capacity(256),
            auto_now: Vec::with_capacity(64),
            mon_buf: Vec::with_capacity(4096),
            mon_last: 0.0,
            mon_frac: 0.0,
            mon_cb: BLOCK,
            mon_listo: false,
            mon_tune: crate::fx::TuneLive::new(sr),
            mon_tune_on: false,
            mon_env: 0.0,
            mon_agc: 1.0,
            mon_pico: 0.0,
            mon_lim: 1.0,
            mon_verb: crate::fx::Verb::new(sr),
            mon_fx: Vec::new(),
            mon_fx_ch: 0,
            mon_l: Vec::with_capacity(4096),
            mon_r: Vec::with_capacity(4096),
            reposo: 0,
            precuenta: 0,
            precuenta_pos: 0,
            ultima_nota: vec![0.0; MAX_CH],
            ronda: vec![0; MAX_CH],
        };
        e.sync_strips();
        e
    }

    pub fn set_bank(&mut self, b: &Bank) {
        self.samples = b.takes.clone();
        self.files = b.files.clone();
    }
    /// Los plugins retirados se devuelven por aquí para destruirlos fuera del hilo de audio.
    pub fn set_trash(&mut self, tx: Sender<Box<dyn Proc>>) {
        self.trash = Some(tx);
    }
    pub fn set_inserts(&mut self, ch: u32, procs: Vec<Box<dyn Proc>>) {
        if let Some(old) = self.inserts.insert(ch, procs) {
            self.discard(old);
        }
    }
    pub fn set_instrument(&mut self, ch: u32, proc: Option<Box<dyn Proc>>) {
        let old = match proc {
            Some(p) => self.insts.insert(ch, p),
            None => self.insts.remove(&ch),
        };
        if let Some(o) = old {
            self.discard(vec![o]);
        }
    }
    fn discard(&mut self, v: Vec<Box<dyn Proc>>) {
        for mut p in v {
            p.stop();
            match &self.trash {
                Some(tx) => {
                    let _ = tx.send(p);
                }
                None => drop(p),
            }
        }
    }

    fn sps(&self) -> f64 {
        self.proj.step_secs() * self.sr as f64
    }

    fn sync_strips(&mut self) {
        let ids: Vec<u32> = self.proj.channels.iter().map(|c| c.id).collect();
        if self.strips.iter().map(|s| s.id).ne(ids.iter().copied()) {
            let mut old = std::mem::take(&mut self.strips);
            let old_g = self.prev_g.clone();
            let mut newg = vec![[0.0; 5]; MAX_CH];
            self.strips = ids
                .iter()
                .enumerate()
                .map(|(ni, &id)| match old.iter().position(|s| s.id == id) {
                    Some(i) => {
                        if i < MAX_CH && ni < MAX_CH {
                            newg[ni] = old_g[i];
                        }
                        old.swap_remove(i)
                    }
                    None => Strip::new(id),
                })
                .collect();
            self.prev_g = newg;
            // los índices de canal cambiaron: las voces activas ya no apuntan bien
            self.voices.clear();
            // plugins de canales que ya no existen
            let gone: Vec<u32> = self.inserts.keys().copied().filter(|k| *k != 0 && !ids.contains(k)).collect();
            for g in gone {
                if let Some(v) = self.inserts.remove(&g) {
                    self.discard(v);
                }
            }
            let gone: Vec<u32> = self.insts.keys().copied().filter(|k| !ids.contains(k)).collect();
            for g in gone {
                if let Some(v) = self.insts.remove(&g) {
                    self.discard(vec![v]);
                }
            }
        }
    }

    pub fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Project(p) => {
                let old_sps = self.sps();
                self.proj = *p;
                // fuera los instrumentos de NN Banco de canales que ya no lo usan
                let proj = &self.proj;
                self.bancos.retain(|id, _| proj.channel(*id).is_some_and(|c| c.inst == Inst::Banco));
                let new_sps = self.sps();
                if (old_sps - new_sps).abs() > 1e-9 {
                    let steps = self.pos / old_sps;
                    self.pos = steps * new_sps;
                }
                self.sync_strips();
                self.refrescar_clips();
            }
            Cmd::Play { mode, from_step } => self.start(mode, from_step),
            Cmd::ClicPrueba => self.clic(0, 0),
            Cmd::SinMaster(b) => self.bypass_master = b,
            Cmd::Precuenta(pasos) => {
                self.precuenta = (pasos as f64 * self.sps()) as u64;
                self.precuenta_pos = 0;
            }
            Cmd::Stop => {
                self.precuenta = 0;
                self.status.monitor.acorde.store(0, Ordering::Relaxed);
                self.playing = false;
                self.status.playing.store(false, Ordering::Relaxed);
                self.voices.retain(|v| v.held || !matches!(v.kind, Inst::Rhodes | Inst::Pad | Inst::Bass));
                for v in self.voices.iter_mut() {
                    if !v.held && matches!(v.kind, Inst::Audio | Inst::Vocal | Inst::Sampler) {
                        v.kill();
                    }
                }
                // plugins: se descartan las notas pendientes y se sueltan las que suenan
                let now = self.clock;
                self.pev.retain(|e| !e.2.on);
                for e in self.pev.iter_mut() {
                    e.1 = now;
                }
                for b in self.bancos.values_mut() {
                    b.soltar();
                }
            }
            Cmd::SetMode(m) => self.mode = m,
            Cmd::Sample { pat, ch, data } => match data {
                Some(d) => {
                    self.samples.insert((pat, ch), d);
                }
                None => {
                    self.samples.remove(&(pat, ch));
                }
            },
            Cmd::File { key, buf } => {
                match buf {
                    Some(b) => {
                        self.files.insert(key, b);
                    }
                    None => {
                        self.files.remove(&key);
                    }
                }
                // si llegó el audio ya procesado (tono, tempo) de un clip que suena, se cambia al momento
                self.refrescar_clips();
            }
            Cmd::PreviewFile(b) => {
                self.prev_voice = b.map(|b| {
                    let n = b.frames() as f64;
                    let st = SmpState { rate: b.sr as f64 / self.sr as f64, buf: b, pos: 0.0, lo: 0.0, hi: n, gain: 0.8, att: 0.0, rel: 0.01, fade_in: 0.0, fade_out: 0.0, t0: 0.0, dur: 0.0 };
                    Voice::file(0, Inst::Audio, 0, 1.0, st, 600.0, 600.0, self.sr)
                });
            }
            Cmd::Metronome(b) => self.metro = b,
            Cmd::Preview { ch, m, v } => self.live(ch, m, v, false),
            Cmd::NoteOn { ch, m, v } => self.live(ch, m, v, true),
            Cmd::NoteOnVol { ch, m, v, g } => {
                let antes = self.voices.len();
                self.live(ch, m, v, true);
                let n = self.voices.len();
                for x in self.voices[antes.min(n)..].iter_mut() {
                    x.gain = g;
                }
            }
            Cmd::PianoReal { on, m, v, g, prog, sala, corto } => {
                if on {
                    self.piano_prog = prog;
                    self.piano_g = g;
                    self.piano_sala = sala;
                    if corto {
                        self.piano_suelta.retain(|x| x.1 != m);
                        self.piano_suelta.push((self.clock + (self.sr * 0.6) as u64, m));
                    }
                }
                self.piano_ev.push(Ev { at: 0, on, note: m, vel: v });
            }
            Cmd::NoteOff { ch, m } => {
                if let Some(ci) = self.proj.channels.iter().position(|c| c.id == ch) {
                    for v in self.voices.iter_mut().filter(|v| v.ch == ci && v.held && v.note == m) {
                        v.release();
                    }
                    if matches!(self.proj.channels[ci].inst, Inst::Plugin | Inst::Banco) {
                        let at = self.clock;
                        self.pev.push((ch, at, Ev { at: 0, on: false, note: m, vel: 0.0 }));
                    }
                }
            }
            Cmd::Inserts { ch, procs } => self.set_inserts(ch, procs),
            Cmd::Instrument { ch, proc } => self.set_instrument(ch, proc),
        }
    }

    /// Nota tocada desde la interfaz o un teclado MIDI.
    fn live(&mut self, ch: u32, m: u8, v: f32, held: bool) {
        let Some(ci) = self.proj.channels.iter().position(|c| c.id == ch) else { return };
        self.preview_n = self.preview_n.wrapping_add(1);
        let seed = hash(self.preview_n, 99);
        let len = if held { 600.0 } else { 0.45 };
        if self.voices.len() >= 900 {
            return;
        }
        // pad con un audio que suena entero (one-shot): volver a tocarlo corta el que ya sonaba,
        // como en una MPC (si no, los dos se encimaban)
        let c = &self.proj.channels[ci];
        if c.inst == Inst::Sampler && c.smp.oneshot && !c.smp.slice {
            for x in self.voices.iter_mut().filter(|x| x.ch == ci && x.is_file() && !x.held && x.clip.is_none()) {
                x.kill();
            }
        }
        let before = self.voices.len();
        self.dispatch(Trig { tg: 1.0, tp: 0.0, ci, m: m as f32, v, len, delay: 0, seed });
        if held {
            for x in self.voices[before..].iter_mut() {
                x.held = true;
                x.note = m;
            }
        }
    }

    pub fn start(&mut self, mode: Mode, from_step: u32) {
        self.mode = mode;
        self.playing = true;
        self.start = from_step as u64;
        self.k = 0;
        self.pos = 0.0;
        self.song_done_at = None;
        self.lufs.reset();
        self.lufs_blocks = 0;
        for v in self.voices.iter_mut() {
            if v.is_file() && !v.held {
                v.kill();
            }
        }
        self.status.playing.store(true, Ordering::Relaxed);
    }

    pub fn finished(&self) -> bool {
        !self.playing && self.voices.is_empty()
    }

    fn looping(&self) -> Option<(u64, u64)> {
        if self.mode != Mode::Song || self.offline {
            return None;
        }
        self.proj.loop_steps().map(|(a, b)| (a as u64, b as u64)).filter(|&(_, b)| self.start < b)
    }

    /// Paso de la canción para el paso k desde el inicio (con el bucle aplicado).
    fn song_step(&self, k: u64) -> u64 {
        let s = self.start + k;
        match self.looping() {
            Some((a, b)) if s >= b => a + (s - b) % (b - a),
            _ => s,
        }
    }
    /// Posición actual (pasos, fraccionaria) para la interfaz y la automatización.
    fn song_pos(&self) -> f64 {
        let s = self.start as f64 + self.pos / self.sps();
        match self.looping() {
            Some((a, b)) if s >= b as f64 => a as f64 + (s - b as f64).rem_euclid((b - a) as f64),
            _ => s,
        }
    }

    fn swing(&self, l: u32, sps: f64) -> f64 {
        let sw = self.proj.swing as f64;
        if self.proj.swing8 {
            if l % 4 == 2 { sps * sw * 1.33 } else { 0.0 }
        } else if l % 2 == 1 {
            sps * sw
        } else {
            0.0
        }
    }

    fn trigger_step(&mut self, k: u64, base_delay: f64) {
        let sps = self.sps();
        let sr = self.sr;
        let s = self.song_step(k);
        let wrapped = k > 0 && self.song_step(k - 1) + 1 != s;
        let jump = k == 0 || wrapped;
        if wrapped {
            for v in self.voices.iter_mut() {
                if v.kind == Inst::Audio && !v.held {
                    v.kill();
                }
            }
        }
        let any_solo = self.proj.any_solo();
        let mut events: [(usize, u32, f32, f32); 32] = [(0, 0, 1.0, 0.0); 32];
        let mut ne = 0;
        match self.mode {
            Mode::Pattern(id) => {
                if let Some(pi) = self.proj.patterns.iter().position(|p| p.id == id) {
                    let len = self.proj.patterns[pi].len_steps() as u64;
                    events[0] = (pi, (s % len) as u32, 1.0, 0.0);
                    ne = 1;
                }
            }
            Mode::Song => {
                for cl in &self.proj.playlist {
                    if let Some(pi) = self.proj.patterns.iter().position(|p| p.id == cl.pat) {
                        let s0 = cl.inicio() as u64;
                        let len = self.proj.patterns[pi].len_steps() as u64;
                        if s >= s0 && s < s0 + len && ne < events.len() {
                            if let Some((g, pn)) = self.proj.pista_suena(cl.track as usize) {
                                events[ne] = (pi, (s - s0) as u32, g, pn);
                                ne += 1;
                            }
                        }
                    }
                }
            }
        }
        let pat_id = match self.mode {
            Mode::Pattern(id) => Some(id),
            Mode::Song => None,
        };
        let acorde = self.proj.acorde_en(pat_id, s);
        self.status.monitor.acorde.store(acorde as u32, Ordering::Relaxed);
        let mut trigs = std::mem::take(&mut self.trigs);
        trigs.clear();
        for &(pi, l, tg, tp) in &events[..ne] {
            let t0 = trigs.len();
            let sw = self.swing(l, sps);
            let pat = &self.proj.patterns[pi];
            for (ci, c) in self.proj.channels.iter().enumerate() {
                if c.mute || (any_solo && !c.solo) {
                    // un canal que no suena igual dispara el sidechain de los que sí suenan
                    let feeds = self.proj.channels.iter().any(|o| o.comp.on && o.comp.sc == c.id && !(o.mute || (any_solo && !o.solo)));
                    if !feeds {
                        continue;
                    }
                }
                let seed = hash(s as u32, c.id.wrapping_mul(7919));
                if c.inst == Inst::Vocal {
                    if l == 0 {
                        if let Some((data, dsr)) = self.samples.get(&(pat.id, c.id)) {
                            let max_len = (pat.len_steps() as f64 * sps / sr as f64) as f32;
                            self.voices.push(Voice::sample(ci, (base_delay + sw) as u32, data.clone(), *dsr, max_len, sr));
                        }
                    }
                    continue;
                }
                if c.inst.uses_steps() {
                    if let Some(&vel) = pat.steps.get(&c.id).and_then(|a| a.get(l as usize)) {
                        if vel > 0.0 {
                            let r = (seed >> 8) as f32 / (1u32 << 24) as f32;
                            let human = if c.inst.is_drum() { (r - 0.5) as f64 * 0.006 * sr as f64 } else { 0.0 };
                            let d = (base_delay + sw + human).max(0.0) as u32;
                            let v = if c.inst.is_drum() { vel * (0.92 + r * 0.16) } else { vel };
                            let m = if c.inst == Inst::Sampler { c.smp.root as f32 } else { 60.0 };
                            trigs.push(Trig { tg: 1.0, tp: 0.0, ci, m, v, len: sps as f32 / sr, delay: d, seed });
                        }
                    }
                }
                if !c.inst.melodic() {
                    continue;
                }
                let Some(ns) = pat.notes.get(&c.id) else { continue };
                if c.arp.on {
                    // arpegiador: recorre las notas que están sonando en este paso
                    let rate = c.arp.rate.max(1);
                    if l % rate != 0 {
                        continue;
                    }
                    let mut held: [(u8, f32, u32); 24] = [(0, 0.0, 0); 24];
                    let mut kk = 0;
                    for x in ns.iter().filter(|x| x.s <= l && l < x.s + x.l) {
                        if kk < held.len() {
                            held[kk] = (x.m, x.v, x.s);
                            kk += 1;
                        }
                    }
                    if kk == 0 {
                        continue;
                    }
                    held[..kk].sort_by_key(|x| x.0);
                    let first = held[..kk].iter().map(|x| x.2).min().unwrap_or(0);
                    let oct = c.arp.oct.clamp(1, 4) as usize;
                    let n = kk * oct;
                    let idx = ((l - first) / rate) as usize;
                    let note_at = |i: usize| -> (f32, f32) {
                        let h = held[i % kk];
                        (h.0 as f32 + 12.0 * (i / kk) as f32, h.1)
                    };
                    let glen = (rate as f32 * c.arp.gate.clamp(0.05, 1.0)) * sps as f32 / sr;
                    let d = (base_delay + sw).max(0.0) as u32;
                    if c.arp.mode == 4 {
                        for i in 0..kk {
                            let (m, v) = note_at(i);
                            trigs.push(Trig { tg: 1.0, tp: 0.0, ci, m, v, len: glen, delay: d + (i as f64 * c.strum as f64 * sr as f64) as u32, seed: hash(seed, i as u32) });
                        }
                    } else {
                        let i = match c.arp.mode {
                            1 => n - 1 - idx % n,
                            2 => {
                                let p = (2 * n).saturating_sub(2).max(1);
                                let j = idx % p;
                                if j < n { j } else { p - j }
                            }
                            3 => (hash(idx as u32, c.id) as usize) % n,
                            _ => idx % n,
                        };
                        let (m, v) = note_at(i);
                        trigs.push(Trig { tg: 1.0, tp: 0.0, ci, m, v, len: glen, delay: d, seed });
                    }
                    continue;
                }
                let mut on: [(u8, u32, f32, f32); 24] = [(0, 0, 0.0, 0.0); 24];
                let mut kk = 0;
                for x in ns.iter().filter(|x| x.s == l) {
                    if kk < on.len() {
                        on[kk] = (x.m, x.l, x.v, x.o);
                        kk += 1;
                    }
                }
                on[..kk].sort_by_key(|x| x.0);
                for (i, &(m, len, v, o)) in on[..kk].iter().enumerate() {
                    let d = (base_delay + sw + o.clamp(0.0, 0.99) as f64 * sps + i as f64 * c.strum as f64 * sr as f64).max(0.0) as u32;
                    let len_s = len as f32 * sps as f32 / sr;
                    trigs.push(Trig { tg: 1.0, tp: 0.0, ci, m: m as f32, v, len: len_s, delay: d, seed: hash(seed, i as u32) });
                }
            }
            // volumen y paneo de la pista de la playlist
            for t in &mut trigs[t0..] {
                t.v *= tg;
                t.tp = tp;
            }
        }
        for t in trigs.iter() {
            let n0 = self.voices.len();
            self.dispatch(*t);
            if t.tp != 0.0 {
                for v in &mut self.voices[n0..] {
                    v.pan = t.tp;
                }
            }
        }
        self.trigs = trigs;
        // clips de audio de la playlist
        if self.mode == Mode::Song {
            let n = self.proj.audio_clips.len();
            for i in 0..n {
                let cl = &self.proj.audio_clips[i];
                let (cs, ce) = (cl.start as u64, (cl.start + cl.len) as u64);
                let inside = s >= cs && s < ce;
                if !inside || !(s == cs || jump) {
                    continue;
                }
                let Some(ci) = self.proj.channels.iter().position(|c| c.id == cl.ch) else { continue };
                let c = &self.proj.channels[ci];
                if c.mute || (any_solo && !c.solo) {
                    continue;
                }
                let Some((tg, tp)) = self.proj.pista_suena(cl.track as usize) else { continue };
                if let Some(mut v) = self.clip_voice(ci, i, (s - cs) as f64, base_delay as u32, tg) {
                    v.pan = tp;
                    v.clip = Some((self.proj.audio_clips[i].id, self.firma_clip(i)));
                    self.voices.push(v);
                }
            }
        }
        if self.metro && !self.offline {
            self.clic(base_delay as u32, s);
        }
        if self.voices.len() > 900 {
            let extra = self.voices.len() - 900;
            self.voices.drain(..extra);
        }
    }

    /// Golpe del metrónomo en el paso `s` (respeta sonido, volumen, acento y subdivisión).
    fn clic(&mut self, delay: u32, s: u64) {
        let st = &self.status;
        let tiempo = spt() as u64;
        let sub = if st.metro_sub.load(Ordering::Relaxed) == 1 { 2 } else { tiempo };
        if s % sub != 0 {
            return;
        }
        let vol = f32::from_bits(st.metro_vol.load(Ordering::Relaxed)).clamp(0.0, 1.5);
        let fuerte = s % spb() as u64 == 0 && st.metro_acento.load(Ordering::Relaxed);
        let debil = s % tiempo != 0; // corcheas entre tiempos: más suaves
        // (agudo del acento, agudo normal, caída, ruido) de cada sonido
        let (fa, fn_, dec, ruido) = match st.metro_sonido.load(Ordering::Relaxed) {
            1 => (2400.0, 1700.0, 0.006, 0.5),
            2 => (1200.0, 880.0, 0.02, 0.0),
            3 => (990.0, 740.0, 0.03, 0.0),
            _ => (1600.0, 1050.0, 0.012, 0.0),
        };
        let a = if fuerte { 0.35 } else if debil { 0.12 } else { 0.2 };
        self.clicks.push(Click { delay, t: 0.0, f: if fuerte { fa } else { fn_ }, a: a * vol, dec, ruido });
    }

    /// Crea la voz (o el evento de plugin) de una nota.
    fn dispatch(&mut self, t: Trig) {
        let sr = self.sr;
        let c = &self.proj.channels[t.ci];
        match c.inst {
            Inst::Kick | Inst::Snare | Inst::Clap | Inst::Rim | Inst::Hat | Inst::OHat | Inst::Tom | Inst::Conga | Inst::Cowbell | Inst::Clave | Inst::Snap | Inst::Shaker | Inst::Ride | Inst::Crash => {
                self.voices.push(Voice::new(t.ci, c.inst, t.delay, t.v, 60.0, 0.0, c.tune, c.decay, t.seed, sr));
            }
            Inst::Rhodes | Inst::Pad | Inst::Bass | Inst::Bell => {
                self.voices.push(Voice::new(t.ci, c.inst, t.delay, t.v, t.m + c.tune, t.len, c.tune, c.decay, t.seed, sr));
            }
            Inst::Synth => {
                let m = t.m + c.tune;
                let desde = self.ultima_nota.get(t.ci).copied().filter(|x| *x > 0.0);
                self.voices.push(Voice::synth(t.ci, t.delay, t.v, m, t.len, c.synth, t.seed, sr, desde));
                if let Some(u) = self.ultima_nota.get_mut(t.ci) {
                    *u = m;
                }
            }
            Inst::Lab => {
                let m = t.m + c.tune;
                let v = Voice::lab(t.ci, t.delay, t.v, m, t.len, &c.lab, t.seed, sr);
                self.voices.push(v);
            }
            Inst::Sampler => {
                // capas del pad: el sample principal (None) y las extras, según el modo
                let sp = &self.proj.channels[t.ci].smp;
                let elegidas: Vec<Option<usize>> = if sp.capas.is_empty() || sp.slice {
                    vec![None]
                } else {
                    let todas: Vec<(Option<usize>, f32, f32)> =
                        std::iter::once((None, sp.vel_min, sp.vel_max)).chain(sp.capas.iter().enumerate().map(|(i, c)| (Some(i), c.vel_min, c.vel_max))).collect();
                    let tecla = t.m.round().clamp(0.0, 127.0) as u8;
                    match sp.capas_modo {
                        3 => std::iter::once((None, sp.tecla_min, sp.tecla_max))
                            .chain(sp.capas.iter().enumerate().map(|(i, c)| (Some(i), c.tecla_min, c.tecla_max)))
                            .filter(|z| tecla >= z.1 && tecla <= z.2)
                            .map(|z| z.0)
                            .collect(),
                        1 => todas.iter().map(|c| c.0).collect(),
                        2 => {
                            let r = self.ronda.get_mut(t.ci).map(|r| {
                                *r = r.wrapping_add(1);
                                *r
                            });
                            vec![todas[r.unwrap_or(0) % todas.len()].0]
                        }
                        _ => todas.iter().filter(|c| t.v >= c.1 - 1e-4 && t.v <= c.2 + 1e-4).map(|c| c.0).collect(),
                    }
                };
                for capa in elegidas {
                    if let Some(v) = self.sampler_voice(t.ci, t.m, t.v, t.len, t.delay, capa) {
                        self.voices.push(v);
                    }
                }
            }
            Inst::Plugin | Inst::Banco => {
                let id = c.id;
                let m = (t.m + c.tune).round().clamp(0.0, 127.0) as u8;
                let at = self.clock + t.delay as u64;
                self.pev.push((id, at, Ev { at: 0, on: true, note: m, vel: t.v }));
                if t.len < 500.0 {
                    self.pev.push((id, at + (t.len * sr).max(1.0) as u64, Ev { at: 0, on: false, note: m, vel: 0.0 }));
                }
            }
            Inst::Vocal | Inst::Audio => {}
        }
    }

    /// Voz del sampler: el sample principal (`capa` = None) o una de sus capas.
    fn sampler_voice(&self, ci: usize, m: f32, vel: f32, len: f32, delay: u32, capa: Option<usize>) -> Option<Voice> {
        let c = &self.proj.channels[ci];
        let sp = &c.smp;
        // en «zonas por tecla» cada capa se transpone desde su propia raíz
        let (archivo, capa_g, capa_t) = match capa.and_then(|i| sp.capas.get(i)) {
            Some(k) if sp.capas_modo == 3 => (&k.file, k.gain, k.tune + sp.root as f32 - k.raiz as f32),
            Some(k) => (&k.file, k.gain, k.tune),
            None => (&sp.file, 1.0, 0.0),
        };
        if archivo.is_empty() {
            return None;
        }
        let ratio = sp.ratio(self.proj.bpm);
        let key = proc_key(archivo, ratio, sp.pitch, false);
        let (buf, r) = match self.files.get(&key) {
            Some(b) if capa.is_none() => (b.clone(), ratio),
            _ => (self.files.get(archivo)?.clone(), 1.0),
        };
        let n = buf.frames() as f64;
        let base_rate = buf.sr as f64 / self.sr as f64;
        let (lo, hi, rate) = if sp.slice && !sp.slices.is_empty() {
            let i = m.round() as i32 - sp.root as i32;
            if i < 0 || i as usize >= sp.slices.len() {
                return None;
            }
            let i = i as usize;
            let a = (sp.slices[i] * r) as f64 * buf.sr as f64;
            let b = sp.slices.get(i + 1).map(|x| (*x * r) as f64 * buf.sr as f64).unwrap_or(n);
            (a.clamp(0.0, n), b.clamp(0.0, n), base_rate * 2f64.powf(c.tune as f64 / 12.0))
        } else {
            let a = (sp.start.clamp(0.0, 1.0) as f64 * n).floor();
            let b = (sp.end.clamp(0.0, 1.0) as f64 * n).max(a + 1.0);
            (a, b, base_rate * 2f64.powf((m - sp.root as f32 + c.tune + capa_t) as f64 / 12.0))
        };
        if hi - lo < 2.0 {
            return None;
        }
        let (pos, rate) = if sp.reverse { (hi - 1.0, -rate) } else { (lo, rate) };
        let st = SmpState { buf, pos, rate, lo, hi, gain: sp.gain * capa_g, att: sp.attack, rel: sp.release.max(0.003), fade_in: 0.0, fade_out: 0.0, t0: 0.0, dur: 0.0 };
        let note_len = if sp.oneshot && len < 500.0 { 1e6 } else { len };
        let mut v = Voice::file(ci, Inst::Sampler, delay, vel, st, note_len, 120.0, self.sr);
        v.note = m.round().clamp(0.0, 127.0) as u8;
        Some(v)
    }

    /// Firma de lo que obliga a volver a arrancar la voz de un clip: archivo, tono, tempo, al revés,
    /// desplazamiento, lugar, canal y si ya está su versión procesada.
    fn firma_clip(&self, idx: usize) -> u64 {
        use std::hash::{Hash, Hasher};
        let cl = &self.proj.audio_clips[idx];
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let file = cl.file();
        let ratio = cl.ratio(self.proj.bpm);
        let key = proc_key(file, ratio, cl.pitch, cl.reverse);
        file.hash(&mut h);
        self.files.contains_key(&key).hash(&mut h);
        self.files.contains_key(file).hash(&mut h);
        key.hash(&mut h);
        cl.off.to_bits().hash(&mut h);
        (cl.start, cl.len, cl.ch).hash(&mut h);
        h.finish()
    }

    /// Aplica en vivo los cambios de los clips de audio mientras suena la canción: volumen, paneo y
    /// fundidos se cambian en la voz que ya suena; si cambió el tono, el tempo, la toma, el lugar o
    /// llegó el audio procesado, la voz se vuelve a arrancar en el punto donde va. Así lo que tocas en
    /// una voz o pista se oye al instante, sin esperar a que el clip vuelva a empezar.
    fn refrescar_clips(&mut self) {
        if !self.playing || self.offline || self.mode != Mode::Song || self.precuenta > 0 || self.pos < 0.0 {
            return;
        }
        let pos = self.song_pos();
        let any_solo = self.proj.channels.iter().any(|c| c.solo);
        // qué clip debería sonar ahora y con qué volumen
        let mut deben: Vec<(usize, usize, f32, f32)> = vec![];
        for (i, cl) in self.proj.audio_clips.iter().enumerate() {
            let (cs, ce) = (cl.start as f64, (cl.start + cl.len) as f64);
            if pos < cs || pos >= ce {
                continue;
            }
            let Some(ci) = self.proj.channels.iter().position(|c| c.id == cl.ch) else { continue };
            let c = &self.proj.channels[ci];
            if c.mute || (any_solo && !c.solo) {
                continue;
            }
            let Some((tg, tp)) = self.proj.pista_suena(cl.track as usize) else { continue };
            deben.push((i, ci, tg, tp));
        }
        let mut vivos: Vec<u32> = vec![];
        for v in self.voices.iter_mut() {
            let Some((id, firma)) = v.clip else { continue };
            if v.done {
                continue;
            }
            let Some(&(i, _, tg, tp)) = deben.iter().find(|d| self.proj.audio_clips[d.0].id == id) else {
                // ya no debe sonar (borrado, movido, silenciado); las que todavía esperan su turno se dejan
                if v.delay == 0 {
                    v.kill();
                    v.clip = None;
                }
                continue;
            };
            let _ = firma;
            let cl = &self.proj.audio_clips[i];
            v.ajustar_clip(cl.gain, tg, cl.fade_in, cl.fade_out);
            v.pan = tp;
            vivos.push(id);
        }
        // firmas: las voces con otra firma se reinician
        let firmas: Vec<(u32, u64)> = deben.iter().map(|d| (self.proj.audio_clips[d.0].id, self.firma_clip(d.0))).collect();
        for v in self.voices.iter_mut() {
            let Some((id, firma)) = v.clip else { continue };
            if v.done {
                continue;
            }
            if let Some(&(_, f)) = firmas.iter().find(|x| x.0 == id) {
                if f != firma {
                    v.kill();
                    v.clip = None;
                    vivos.retain(|x| *x != id);
                }
            }
        }
        let sps = self.sps();
        for (k, &(i, ci, tg, tp)) in deben.iter().enumerate() {
            let id = firmas[k].0;
            if vivos.contains(&id) {
                continue;
            }
            let off = pos - self.proj.audio_clips[i].start as f64;
            let _ = sps;
            if let Some(mut v) = self.clip_voice(ci, i, off, 0, tg) {
                v.pan = tp;
                v.clip = Some((id, firmas[k].1));
                self.voices.push(v);
            }
        }
    }

    /// Voz de un clip de audio empezando `off_steps` pasos dentro del clip.
    fn clip_voice(&self, ci: usize, idx: usize, off_steps: f64, delay: u32, vol: f32) -> Option<Voice> {
        let cl = &self.proj.audio_clips[idx];
        let file = cl.file();
        let ratio = cl.ratio(self.proj.bpm);
        let key = proc_key(file, ratio, cl.pitch, cl.reverse);
        let (buf, r) = match self.files.get(&key) {
            Some(b) => (b.clone(), ratio),
            None => (self.files.get(file)?.clone(), 1.0),
        };
        let sps = self.sps();
        let clip_t = (off_steps * sps) as f32 / self.sr;
        let dur = (cl.len as f64 * sps) as f32 / self.sr;
        let src_t = cl.off * r + clip_t;
        let n = buf.frames() as f64;
        let pos = src_t as f64 * buf.sr as f64;
        if pos >= n {
            return None;
        }
        let rest = dur - clip_t;
        let st = SmpState { rate: buf.sr as f64 / self.sr as f64, buf, pos, lo: 0.0, hi: n, gain: cl.gain, att: 0.0, rel: 0.004, fade_in: cl.fade_in, fade_out: cl.fade_out, t0: clip_t, dur };
        Some(Voice::file(ci, Inst::Audio, delay, vol, st, rest, rest, self.sr))
    }

    /// Suma la voz del micrófono a la salida. Mantiene un pequeño colchón de audio y ajusta la
    /// velocidad de lectura (±0,5 %) para que los relojes del micrófono y la salida no se separen.
    fn mix_monitor(&mut self, out: &mut [f32]) {
        let m = &self.status.monitor;
        if self.offline || !m.on.load(Ordering::Relaxed) {
            self.mon_frac = 0.0;
            self.mon_listo = false;
            return;
        }
        let frames = out.len() / 2;
        let sr_in = m.sr.load(Ordering::Relaxed).max(1) as f64;
        // 15 ms de colchón más lo que se lleva de una vez cada llamada de la tarjeta (con bloques
        // grandes, 1024 o 2048, se consumen varios bloques seguidos y un colchón fijo se vacía)
        let objetivo = sr_in * 0.015 + self.mon_cb.saturating_sub(BLOCK) as f64 * sr_in / self.sr as f64;
        let gain = f32::from_bits(m.gain.load(Ordering::Relaxed));
        let Ok(mut q) = m.cola.try_lock() else { return };
        let hay = q.len() as f64;
        if !self.mon_listo {
            if hay < objetivo {
                return;
            }
            self.mon_listo = true;
        }
        // demasiado atraso acumulado: se recorta hasta el colchón
        while q.len() as f64 > objetivo * 4.0 {
            q.pop_front();
        }
        let hay = q.len() as f64;
        let ajuste = ((hay - objetivo) / objetivo).clamp(-1.0, 1.0) * 0.005;
        let ratio = sr_in / self.sr as f64 * (1.0 + ajuste);
        let fin = self.mon_frac + frames as f64 * ratio;
        let take = fin.floor() as usize;
        if q.len() < take {
            // se quedó sin audio: se apaga suave y se vuelve a llenar el colchón
            let last = self.mon_last;
            for f in 0..frames {
                let v = last * (1.0 - (f + 1) as f32 / frames as f32) * gain;
                out[f * 2] += v;
                out[f * 2 + 1] += v;
            }
            self.mon_last = 0.0;
            self.mon_frac = 0.0;
            self.mon_listo = false;
            return;
        }
        self.mon_buf.clear();
        self.mon_buf.push(self.mon_last);
        self.mon_buf.extend(q.drain(..take));
        drop(q);
        let inst = m.instrumento.load(Ordering::Relaxed);
        if inst != 0 {
            self.mix_instrumento(out, inst, frames, ratio, take, gain);
            self.mon_last = self.mon_buf[take];
            self.mon_frac = fin - take as f64;
            return;
        }
        let tune_on = m.tune_on.load(Ordering::Relaxed);
        let acorde = m.acorde.load(Ordering::Relaxed) as u16;
        let mascara = if m.seguir.load(Ordering::Relaxed) && acorde.count_ones() >= 3 { acorde as u32 } else { m.tune_mask.load(Ordering::Relaxed) };
        if tune_on && !self.mon_tune_on {
            self.mon_tune.reset();
        }
        self.mon_tune_on = tune_on;
        let tp = TuneP {
            on: true,
            key: m.tune_key.load(Ordering::Relaxed) as u8,
            scale: m.tune_scale.load(Ordering::Relaxed) as u8,
            speed: f32::from_bits(m.tune_speed.load(Ordering::Relaxed)),
            mix: 1.0,
            gain: 1.0,
            mask: mascara as u16,
            estilo: m.tune_estilo.load(Ordering::Relaxed) as u8,
            algoritmo: m.tune_alg.load(Ordering::Relaxed) as u8,
            mezcla: f32::from_bits(m.tune_mezcla.load(Ordering::Relaxed)),
        };
        let sr = self.sr;
        let at_env = 1.0 - (-1.0 / (0.004 * sr)).exp();
        let rel_env = 1.0 - (-1.0 / (0.25 * sr)).exp();
        let at_agc = 1.0 - (-1.0 / (0.01 * sr)).exp();
        let rel_agc = 1.0 - (-1.0 / (0.4 * sr)).exp();
        let rel_pico = 1.0 - (-1.0 / (0.15 * sr)).exp();
        let rel_lim = 1.0 - (-1.0 / (0.08 * sr)).exp();
        let mut recortes = 0u32;
        let pan = f32::from_bits(m.pan.load(Ordering::Relaxed)).clamp(-1.0, 1.0);
        let ang = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        let (pl, pr) = (ang.cos() * std::f32::consts::SQRT_2, ang.sin() * std::f32::consts::SQRT_2);
        let verb_ret = f32::from_bits(m.reverb.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        let vp = crate::project::VerbP { size: 0.55, decay: 0.5, damp: 0.35, predelay_ms: 25.0, width: 1.0, lowcut: 250.0, ret: verb_ret * 0.9 };
        for f in 0..frames {
            let p = self.mon_frac + f as f64 * ratio;
            let i = p as usize;
            let fr = (p - i as f64) as f32;
            let a = self.mon_buf[i.min(take)];
            let b = self.mon_buf[(i + 1).min(take)];
            let mut v = a + (b - a) * fr;
            if tune_on {
                v = self.mon_tune.process(v, &tp);
            } else {
                self.mon_tune.escuchar(v, &tp);
            }
            // nivelador: sube la voz bajita (hasta 4 veces) y baja la fuerte; no sube el ruido del micrófono
            // y nunca deja que los picos pasen del 75 % (así no satura un micrófono externo que ya llega fuerte)
            let a = v.abs();
            if a >= 0.98 {
                recortes += 1;
            }
            self.mon_env += (a - self.mon_env) * if a > self.mon_env { at_env } else { rel_env };
            self.mon_pico = if a > self.mon_pico { a } else { self.mon_pico + (a - self.mon_pico) * rel_pico };
            let tope = 0.75 / self.mon_pico.max(1e-4);
            let deseo = if self.mon_env > 0.012 { (0.42 / self.mon_env).min(tope).clamp(0.25, 4.0) } else { tope.min(1.0) };
            self.mon_agc += (deseo - self.mon_agc) * if deseo < self.mon_agc { at_agc } else { rel_agc };
            let v = v * self.mon_agc * gain;
            let (rl, rr) = if verb_ret > 0.001 { self.mon_verb.run(v, &vp) } else { (0.0, 0.0) };
            // limitador limpio: baja el volumen al instante en vez de deformar la onda
            let (l, r) = (v * pl + rl, v * pr + rr);
            let pico = l.abs().max(r.abs()) * self.mon_lim;
            if pico > 0.95 {
                self.mon_lim *= 0.95 / pico;
            } else {
                self.mon_lim += (1.0 - self.mon_lim) * rel_lim;
            }
            out[f * 2] += l * self.mon_lim;
            out[f * 2 + 1] += r * self.mon_lim;
        }
        self.mon_last = self.mon_buf[take];
        self.mon_frac = fin - take as f64;
        if recortes > 0 {
            m.recortes.fetch_add(recortes, Ordering::Relaxed);
        }
        m.cantada.store(self.mon_tune.cantada.to_bits(), Ordering::Relaxed);
        m.objetivo.store((self.mon_tune.objetivo + 1).max(0) as u32, Ordering::Relaxed);
    }

    /// Guitarra o bajo en vivo: la entrada pasa por los efectos del canal (amplificador, gabinete,
    /// pedales), sin nivelador ni autotune; un limitador limpio cuida que no sature.
    fn mix_instrumento(&mut self, out: &mut [f32], inst: u32, frames: usize, ratio: f64, take: usize, gain: f32) {
        self.mon_l.clear();
        self.mon_r.clear();
        for f in 0..frames {
            let p = self.mon_frac + f as f64 * ratio;
            let i = p as usize;
            let fr = (p - i as f64) as f32;
            let a = self.mon_buf[i.min(take)];
            let b = self.mon_buf[(i + 1).min(take)];
            let v = (a + (b - a) * fr) * gain;
            self.mon_l.push(v);
            self.mon_r.push(v);
        }
        if self.mon_fx_ch != inst {
            self.mon_fx.clear();
            self.mon_fx_ch = inst;
        }
        let pasos_s = self.proj.bpm.max(20.0) / 60.0 * 4.0;
        if let Some(c) = self.proj.channels.iter().find(|c| c.id == inst) {
            crate::efectos::sincronizar(&mut self.mon_fx, &c.efectos, self.sr);
            for (p, e) in self.mon_fx.iter_mut().zip(&c.efectos) {
                if e.on {
                    p.procesar(&mut self.mon_l, &mut self.mon_r, e, pasos_s);
                }
            }
        }
        let rel_lim = 1.0 - (-1.0 / (0.08 * self.sr)).exp();
        for f in 0..frames {
            let (l, r) = (self.mon_l[f], self.mon_r[f]);
            let pico = l.abs().max(r.abs()) * self.mon_lim;
            if pico > 0.95 {
                self.mon_lim *= 0.95 / pico;
            } else {
                self.mon_lim += (1.0 - self.mon_lim) * rel_lim;
            }
            out[f * 2] += l * self.mon_lim;
            out[f * 2 + 1] += r * self.mon_lim;
        }
    }

    /// Valores de automatización en la posición actual (solo en modo canción).
    fn update_auto(&mut self) {
        self.auto_now.clear();
        if !self.playing || self.mode != Mode::Song || self.proj.autos.is_empty() {
            return;
        }
        let pos = self.song_pos();
        for a in &self.proj.autos {
            let (s0, s1) = (a.start as f64, (a.start + a.len) as f64);
            if pos < s0 {
                continue;
            }
            let (v, rank) = if pos < s1 {
                (a.at(((pos - s0) / (s1 - s0).max(1.0)) as f32), u64::MAX / 2 + a.start as u64)
            } else {
                (a.at(1.0), s1 as u64)
            };
            match self.auto_now.iter_mut().find(|x| x.0 == a.target) {
                Some(x) => {
                    if rank >= x.2 {
                        x.1 = v;
                        x.2 = rank;
                    }
                }
                None => self.auto_now.push((a.target, v, rank)),
            }
        }
        // parámetros de plugins
        for &(t, v, _) in &self.auto_now {
            if let AutoTarget::Param(ch, uid, pid) = t {
                if let Some(p) = self.insts.get_mut(&ch).filter(|p| p.uid() == uid) {
                    p.set_param(pid, v as f64);
                }
                if let Some(list) = self.inserts.get_mut(&ch) {
                    for p in list.iter_mut().filter(|p| p.uid() == uid) {
                        p.set_param(pid, v as f64);
                    }
                }
            }
        }
    }
    fn auto(&self, t: AutoTarget) -> Option<f32> {
        self.auto_now.iter().find(|x| x.0 == t).map(|x| t.value(x.1))
    }

    /// Llena `out` (estéreo intercalado) con `frames` cuadros.
    pub fn render(&mut self, out: &mut [f32]) {
        let t0 = if self.offline { None } else { Some(std::time::Instant::now()) };
        let total = out.len() / 2;
        self.mon_cb = total.max(BLOCK);
        // detenido y sin nada que suene (ni colas de reverb): el motor descansa y entrega silencio
        let quieto = !self.offline
            && !self.playing
            && self.voices.is_empty()
            && self.prev_voice.is_none()
            && self.clicks.is_empty()
            && self.piano_ev.is_empty()
            && self.piano_suelta.is_empty()
            && self.insts.is_empty()
            && self.inserts.values().all(|v| v.is_empty())
            && self.proj.master_inserts.is_empty()
            && !self.status.monitor.on.load(Ordering::Relaxed);
        if !quieto {
            self.reposo = 0;
        } else if self.reposo > 40 {
            out.fill(0.0);
            self.status.load.store(0f32.to_bits(), Ordering::Relaxed);
            return;
        }
        let mut done = 0;
        while done < total {
            let n = (total - done).min(BLOCK);
            self.render_block(&mut out[done * 2..(done + n) * 2]);
            done += n;
        }
        if self.offline {
            return;
        }
        if quieto {
            let pico = out.iter().fold(0f32, |m, v| m.max(v.abs()));
            self.reposo = if pico < 1e-5 { self.reposo + 1 } else { 0 };
        }
        // estado para la interfaz
        let st = &self.status;
        if let Some(t0) = t0 {
            let budget = total as f32 / self.sr;
            let l = (t0.elapsed().as_secs_f32() / budget.max(1e-6)).min(2.0);
            let prev = f32::from_bits(st.load.load(Ordering::Relaxed));
            st.load.store((l.max(prev * 0.95)).to_bits(), Ordering::Relaxed);
        }
        let sp = if self.playing { self.song_pos() } else { 0.0 };
        st.pos_steps.store(sp.to_bits(), Ordering::Relaxed);
        let nch = self.proj.channels.len().min(MAX_CH);
        for i in 0..nch {
            let p = self.peaks[i];
            let prev = f32::from_bits(st.meters[i].load(Ordering::Relaxed));
            st.meters[i].store(prev.max(p).to_bits(), Ordering::Relaxed);
            self.peaks[i] = 0.0;
        }
        if let Ok(mut sc) = st.scope.try_lock() {
            let n = sc.len();
            let f = total.min(n);
            sc.copy_within(f.., 0);
            for i in 0..f {
                let j = total - f + i;
                sc[n - f + i] = (out[j * 2] + out[j * 2 + 1]) * 0.5;
            }
        }
        if let Ok(mut sc) = st.estereo.try_lock() {
            let n = sc.len();
            let f = (total * 2).min(n);
            sc.copy_within(f.., 0);
            sc[n - f..].copy_from_slice(&out[total * 2 - f..total * 2]);
        }
    }

    fn render_block(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        let sps = self.sps();
        let sr = self.sr;
        // precuenta: suena el metrónomo y la canción todavía no avanza
        if self.precuenta > 0 && self.playing {
            let sps = self.sps();
            let fin = self.precuenta_pos + frames as u64;
            let mut paso = ((self.precuenta_pos as f64) / sps).ceil() as u64;
            while (paso as f64 * sps) < fin as f64 && (paso as f64 * sps) < self.precuenta as f64 {
                let delay = (paso as f64 * sps) as u64 - self.precuenta_pos;
                self.clic(delay as u32, paso);
                paso += 1;
            }
            if fin >= self.precuenta {
                // la canción arranca justo en la muestra donde termina la cuenta
                self.pos = -((self.precuenta - self.precuenta_pos) as f64);
                self.precuenta = 0;
            } else {
                self.precuenta_pos = fin;
            }
        }
        let en_precuenta = self.precuenta > 0;
        // los efectos al compás (cortes al ritmo) leen en qué paso de la canción empieza este bloque
        crate::efectos::poner_posicion((self.playing && !en_precuenta && self.pos >= 0.0).then(|| self.song_pos()));
        if self.playing && self.precuenta == 0 {
            // se programa un poco por adelantado para que la humanización pueda adelantar golpes
            let end = self.pos + frames as f64 + LOOKAHEAD;
            let song_steps = (self.proj.song_bars() * spb()) as u64;
            let looping = self.looping().is_some();
            loop {
                let st = self.k as f64 * sps;
                if st >= end {
                    break;
                }
                if self.mode == Mode::Song && !looping && self.start + self.k >= song_steps {
                    if self.song_done_at.is_none() {
                        self.song_done_at = Some(st);
                    }
                    break;
                }
                let base = (st - self.pos).max(0.0);
                let k = self.k;
                self.trigger_step(k, base);
                self.k += 1;
            }
            if let Some(done) = self.song_done_at {
                // deja sonar las colas antes de parar
                if self.pos > done + 2.5 * sr as f64 {
                    self.playing = false;
                    self.status.playing.store(false, Ordering::Relaxed);
                }
            }
        }
        self.update_auto();

        let nch = self.proj.channels.len().min(MAX_CH);
        for i in 0..nch {
            self.chl[i][..frames].fill(0.0);
            self.chr[i][..frames].fill(0.0);
        }
        for b in [&mut self.mixl, &mut self.mixr, &mut self.brev, &mut self.bdly, &mut self.bspc] {
            b[..frames].fill(0.0);
        }
        // voces → canales
        for v in self.voices.iter_mut() {
            if v.ch >= nch {
                v.done = true;
                continue;
            }
            let (l, r) = (&mut self.chl[v.ch], &mut self.chr[v.ch]);
            // paneo de la pista (balance: al centro no cambia nada)
            let (gl, gr) = ((1.0 - v.pan).min(1.0), (1.0 + v.pan).min(1.0));
            for f in 0..frames {
                if v.done {
                    break;
                }
                let (a, b) = v.next2(sr);
                l[f] += a * gl * v.gain;
                r[f] += b * gr * v.gain;
            }
        }
        self.voices.retain(|v| !v.done);
        // instrumentos externos
        if !self.insts.is_empty() {
            let end = self.clock + frames as u64;
            for i in 0..nch {
                let id = self.proj.channels[i].id;
                let Some(p) = self.insts.get_mut(&id) else { continue };
                self.evbuf.clear();
                let clock = self.clock;
                let evbuf = &mut self.evbuf;
                self.pev.retain(|e| {
                    if e.0 == id && e.1 < end {
                        let mut ev = e.2;
                        ev.at = e.1.saturating_sub(clock) as u32;
                        evbuf.push(ev);
                        false
                    } else {
                        true
                    }
                });
                self.evbuf.sort_by_key(|e| (e.at, e.on));
                p.process(&mut self.chl[i][..frames], &mut self.chr[i][..frames], &self.evbuf);
            }
        }
        // NN Banco
        for i in 0..nch {
            let c = &self.proj.channels[i];
            if c.inst != Inst::Banco {
                continue;
            }
            let (id, prog) = (c.id, c.gm);
            if !self.bancos.contains_key(&id) {
                // el banco se lee en otro hilo (al exportar se espera a que esté)
                if crate::banco::lista().is_none() {
                    if self.offline {
                        crate::banco::fuente();
                    } else {
                        crate::banco::cargar_de_fondo();
                    }
                }
                match crate::banco::Banco::new(sr, prog) {
                    Some(b) => {
                        self.bancos.insert(id, b);
                    }
                    None => continue,
                }
            }
            let Some(b) = self.bancos.get_mut(&id) else { continue };
            b.programa(prog);
            self.evbuf.clear();
            let (clock, end) = (self.clock, self.clock + frames as u64);
            let evbuf = &mut self.evbuf;
            self.pev.retain(|e| {
                if e.0 == id && e.1 < end {
                    let mut ev = e.2;
                    ev.at = e.1.saturating_sub(clock) as u32;
                    evbuf.push(ev);
                    false
                } else {
                    true
                }
            });
            self.evbuf.sort_by_key(|e| (e.at, e.on));
            b.process(&mut self.chl[i][..frames], &mut self.chr[i][..frames], &self.evbuf);
        }
        // eventos de plugins cuyo canal ya no tiene instrumento
        if self.pev.len() > 400 {
            let insts = &self.insts;
            let bancos = &self.bancos;
            self.pev.retain(|e| insts.contains_key(&e.0) || bancos.contains_key(&e.0));
        }

        // canales: EQ rápida, filtro, NN EQ, NN Dynamics (sidechain), plugins, fader → buses
        let any_solo = self.proj.any_solo();
        let mut any_space = false;
        for i in 0..nch {
            let c = &self.proj.channels[i];
            let id = c.id;
            let (mut vol, mut pan, mut cut, mut rev, mut dly, mut spc) = (c.vol, c.pan, c.cut, c.rev, c.dly, c.space);
            if !self.auto_now.is_empty() {
                vol = self.auto(AutoTarget::Vol(id)).unwrap_or(vol);
                pan = self.auto(AutoTarget::Pan(id)).unwrap_or(pan);
                cut = self.auto(AutoTarget::Cut(id)).unwrap_or(cut);
                rev = self.auto(AutoTarget::Rev(id)).unwrap_or(rev);
                dly = self.auto(AutoTarget::Dly(id)).unwrap_or(dly);
                spc = self.auto(AutoTarget::Space(id)).unwrap_or(spc);
            }
            let audible = !(c.mute || (any_solo && !c.solo));
            let vol = if audible { vol } else { 0.0 };
            let (gl, gr) = pan_gains(pan);
            let target = [gl * vol, gr * vol, rev * vol, dly * vol, spc * vol];
            if spc > 0.0 {
                any_space = true;
            }
            // con efectos que dejan cola (ecos) el canal no se salta aunque la entrada esté en silencio
            let con_cola = c.efectos.iter().any(|e| e.on && crate::efectos::Proceso::tiene_cola(e.tipo));
            let has_ins = (self.inserts.get(&id).is_some_and(|v| !v.is_empty()) && c.inserts.iter().any(|s| s.on)) || con_cola;
            let silent = self.chl[i][..frames].iter().all(|x| *x == 0.0) && self.chr[i][..frames].iter().all(|x| *x == 0.0);
            if silent {
                self.quiet[i] = self.quiet[i].saturating_add(frames as u32);
            } else {
                self.quiet[i] = 0;
            }
            if !has_ins && self.quiet[i] > (sr * 0.5) as u32 {
                self.prev_g[i] = target;
                continue;
            }
            let comp = c.comp;
            let cut_open = cut >= 19_900.0;
            let sc = if comp.on && comp.sc != 0 && comp.sc != id { self.proj.channels.iter().take(nch).position(|x| x.id == comp.sc) } else { None };
            let sc_vol = sc.map(|j| self.proj.channels[j].vol).unwrap_or(1.0);
            self.strips[i].update(c.lo, c.hi, cut, sr);
            self.strips[i].update_fx(&c.eq, sr);
            for f in 0..frames {
                let (l, r) = self.strips[i].run(self.chl[i][f], self.chr[i][f], cut_open);
                let key = sc.map(|j| self.chl[j][f].abs().max(self.chr[j][f].abs()) * sc_vol);
                let (l, r) = self.strips[i].run_fx(l, r, &comp, key, sr);
                self.tl[f] = l;
                self.tr[f] = r;
            }
            if !c.efectos.is_empty() {
                let pasos_s = (1.0 / sps.max(1.0)) as f32 * sr;
                let procs = self.efectos.entry(id).or_default();
                crate::efectos::sincronizar(procs, &c.efectos, sr);
                for (pr, e) in procs.iter_mut().zip(c.efectos.iter()) {
                    if e.on {
                        pr.procesar(&mut self.tl[..frames], &mut self.tr[..frames], e, pasos_s);
                    }
                }
            }
            if has_ins {
                if let Some(list) = self.inserts.get_mut(&id) {
                    for slot in c.inserts.iter().filter(|s| s.on) {
                        if let Some(p) = list.iter_mut().find(|p| p.uid() == slot.uid) {
                            p.process(&mut self.tl[..frames], &mut self.tr[..frames], &[]);
                        }
                    }
                }
            }
            let prev = self.prev_g[i];
            let inv = 1.0 / frames as f32;
            let mut pk = self.peaks[i];
            for f in 0..frames {
                let a = (f + 1) as f32 * inv;
                let g = |k: usize| prev[k] + (target[k] - prev[k]) * a;
                let (l, r) = (self.tl[f], self.tr[f]);
                let m = (l + r) * 0.5;
                self.mixl[f] += l * g(0);
                self.mixr[f] += r * g(1);
                self.brev[f] += m * g(2);
                self.bdly[f] += m * g(3);
                self.bspc[f] += m * g(4);
                let v = l.abs().max(r.abs()) * vol;
                if v > pk {
                    pk = v;
                }
            }
            self.peaks[i] = pk;
            self.prev_g[i] = target;
        }

        // piano para tocar en vivo (su sonido propio, directo al master)
        // las notas de un clic se sueltan solas
        let fin_bloque = self.clock + frames as u64;
        if self.piano_suelta.iter().any(|x| x.0 < fin_bloque) {
            let evs = &mut self.piano_ev;
            self.piano_suelta.retain(|&(t, m)| {
                if t < fin_bloque {
                    evs.push(Ev { at: 0, on: false, note: m, vel: 0.0 });
                    false
                } else {
                    true
                }
            });
        }
        if self.piano.is_some() || !self.piano_ev.is_empty() {
            if self.piano.is_none() {
                if crate::banco::lista().is_none() {
                    crate::banco::cargar_de_fondo();
                }
                self.piano = crate::banco::Banco::con_voces(sr, self.piano_prog, 256);
            }
            if let Some(b) = self.piano.as_mut() {
                b.programa(self.piano_prog);
                self.tl[..frames].fill(0.0);
                self.tr[..frames].fill(0.0);
                b.process(&mut self.tl[..frames], &mut self.tr[..frames], &self.piano_ev);
                if self.piano_sala {
                    use crate::efectos::{EfectoP, Proceso, TipoEfecto as T};
                    if self.piano_fx.is_empty() {
                        // un poco de brillo y presencia, estéreo ancho y la sala de conciertos grande
                        for e in crate::efectos::cadena_gran_concierto() {
                            let pr = Proceso::new(e.tipo, sr);
                            self.piano_fx.push((e, pr));
                        }
                    }
                    let pasos_s = self.proj.bpm.max(20.0) / 60.0 * 4.0;
                    for (e, pr) in self.piano_fx.iter_mut() {
                        pr.procesar(&mut self.tl[..frames], &mut self.tr[..frames], e, pasos_s);
                    }
                }
                let g = self.piano_g;
                if self.piano_sala {
                    // muy fuerte: un limitador suave para que los acordes grandes no saturen
                    for f in 0..frames {
                        self.mixl[f] += (self.tl[f] * g).tanh();
                        self.mixr[f] += (self.tr[f] * g).tanh();
                    }
                } else {
                    for f in 0..frames {
                        self.mixl[f] += self.tl[f] * g;
                        self.mixr[f] += self.tr[f] * g;
                    }
                }
            }
            // si el banco todavía se está leyendo, esas notas no suenan
            self.piano_ev.clear();
        }

        // master
        let (verb_p, space_p, mcomp_p, lim_p) = (self.proj.verb, self.proj.space, self.proj.master_comp, self.proj.limiter);
        self.meq.set(&self.proj.master_eq, sr);
        let dly_samples = (sps * 3.0) as usize;
        // el vinilo es parte de la canción: solo suena mientras se reproduce
        let vinyl_to = if self.bypass_master || !self.playing { 0.0 } else { self.proj.vinyl * 0.6 };
        let vinyl_from = self.vinyl_g;
        let vinyl_step = (vinyl_to - vinyl_from) / frames as f32;
        self.vinyl_g = if (vinyl_to - vinyl_from).abs() < 1e-4 { vinyl_to } else { vinyl_from + (vinyl_to - vinyl_from) * 0.25 };
        let vinyl_on = vinyl_from > 0.0 || vinyl_to > 0.0;
        let mtarget = self.auto(AutoTarget::Master).unwrap_or(self.proj.master);
        let mprev = if self.prev_master < 0.0 { mtarget } else { self.prev_master };
        let inv = 1.0 / frames as f32;
        let bypass = self.bypass_master;
        for f in 0..frames {
            let (rl, rr) = self.verb.run(self.brev[f], &verb_p);
            let (dl, dr) = self.delay.run(self.bdly[f] * 0.8, self.bdly[f] * 0.8, dly_samples);
            let (sl, sr2) = if any_space { self.space.run(self.bspc[f], &space_p) } else { (0.0, 0.0) };
            let vn = if vinyl_on { self.vinyl.run() * (vinyl_from + vinyl_step * 0.25 * (f + 1) as f32) } else { 0.0 };
            let mut l = self.mixl[f] + rl + dl + sl + vn;
            let mut r = self.mixr[f] + rr + dr + sr2 + vn;
            if !bypass {
                let (el, er) = self.meq.stereo(l, r);
                let cg = self.mcomp.gain(el.abs().max(er.abs()), &mcomp_p, sr);
                l = el * cg;
                r = er * cg;
            }
            let mg = mprev + (mtarget - mprev) * (f + 1) as f32 * inv;
            self.mixl[f] = l * mg;
            self.mixr[f] = r * mg;
        }
        self.prev_master = mtarget;
        if !bypass && !self.proj.master_inserts.is_empty() {
            if let Some(list) = self.inserts.get_mut(&0) {
                for slot in self.proj.master_inserts.iter().filter(|s| s.on) {
                    if let Some(p) = list.iter_mut().find(|p| p.uid() == slot.uid) {
                        p.process(&mut self.mixl[..frames], &mut self.mixr[..frames], &[]);
                    }
                }
            }
        }
        // efectos NN del master
        if !bypass && !self.proj.master_efectos.is_empty() {
            let pasos_s = (1.0 / sps.max(1.0)) as f32 * sr;
            let lista = &self.proj.master_efectos;
            let procs = self.efectos.entry(0).or_default();
            crate::efectos::sincronizar(procs, lista, sr);
            for (pr, e) in procs.iter_mut().zip(lista.iter()) {
                if e.on {
                    pr.procesar(&mut self.mixl[..frames], &mut self.mixr[..frames], e, pasos_s);
                }
            }
        }
        let mut gr = [0f32; 2];
        let mut mpk = [0f32; 2];
        for f in 0..frames {
            let (mut ol, mut or) = if bypass { (self.mixl[f], self.mixr[f]) } else { self.limiter.run(self.mixl[f], self.mixr[f], &lim_p, sr) };
            gr[0] = gr[0].max(self.mcomp.gr_db);
            gr[1] = gr[1].max(self.limiter.gr_db);
            if !self.offline {
                self.lufs.push(ol, or);
            }
            mpk[0] = mpk[0].max(ol.abs());
            mpk[1] = mpk[1].max(or.abs());
            if let Some(v) = &mut self.prev_voice {
                let (a, b) = v.next2(sr);
                ol += a;
                or += b;
            }
            if !self.clicks.is_empty() {
                let dt = 1.0 / sr;
                for c in self.clicks.iter_mut() {
                    if c.delay > 0 {
                        c.delay -= 1;
                        continue;
                    }
                    let mut s = (c.t * c.f * std::f32::consts::TAU).sin();
                    if c.ruido > 0.0 {
                        // un poco de ruido para que suene a madera
                        let h = ((c.t * 1e6) as u32).wrapping_mul(2654435761);
                        s += c.ruido * ((h >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0);
                    }
                    let s = s * c.a * (-c.t / c.dec).exp();
                    ol += s;
                    or += s;
                    c.t += dt;
                }
            }
            out[f * 2] = ol;
            out[f * 2 + 1] = or;
        }
        self.clicks.retain(|c| c.t < (c.dec * 7.0).max(0.04));
        self.mix_monitor(out);
        if self.prev_voice.as_ref().is_some_and(|v| v.done) {
            self.prev_voice = None;
        }
        if self.playing && !en_precuenta {
            self.pos += frames as f64;
        }
        self.clock += frames as u64;
        if !self.offline {
            let st = &self.status;
            for k in 0..2 {
                let prev = f32::from_bits(st.master[k].load(Ordering::Relaxed));
                st.master[k].store(prev.max(mpk[k]).to_bits(), Ordering::Relaxed);
                st.gr[k].store(gr[k].to_bits(), Ordering::Relaxed);
            }
            self.lufs_blocks += frames;
            if self.lufs_blocks >= (sr * 0.1) as usize {
                self.lufs_blocks = 0;
                st.lufs[0].store(self.lufs.momentary.to_bits(), Ordering::Relaxed);
                st.lufs[1].store(self.lufs.short.to_bits(), Ordering::Relaxed);
                if self.playing {
                    st.lufs[2].store(self.lufs.integrated().to_bits(), Ordering::Relaxed);
                }
                st.tpeak.store(self.lufs.true_peak.to_bits(), Ordering::Relaxed);
            }
        }
    }
}

/// Renderiza la canción completa (modo SONG) a estéreo intercalado.
pub fn render_song(proj: &Project, bank: &Bank, sr: f32, progress: &AtomicU32, cancel: &AtomicBool) -> Vec<f32> {
    render_song_with(proj, bank, sr, progress, cancel, &mut |_| {})
}

/// Igual que `render_song`, con una función para preparar el motor (plugins, stems…).
pub fn render_song_with(proj: &Project, bank: &Bank, sr: f32, progress: &AtomicU32, cancel: &AtomicBool, setup: &mut dyn FnMut(&mut Engine)) -> Vec<f32> {
    let mut e = Engine::new(sr, proj.clone(), Arc::new(Status::new()));
    e.set_bank(bank);
    e.offline = true;
    setup(&mut e);
    e.start(Mode::Song, 0);
    let steps = (proj.song_bars() * spb()) as f64;
    let total = (steps * e.sps() + 2.6 * sr as f64) as usize;
    let mut out = Vec::with_capacity(total * 2 + 2048);
    let mut buf = vec![0f32; 1024];
    while out.len() / 2 < total && !cancel.load(Ordering::Relaxed) {
        e.render(&mut buf);
        out.extend_from_slice(&buf);
        progress.store(((out.len() / 2) as f64 / total as f64 * 1000.0) as u32, Ordering::Relaxed);
    }
    out.truncate(total * 2);
    out
}

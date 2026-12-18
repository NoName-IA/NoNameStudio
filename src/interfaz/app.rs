//! Interfaz de NoName Studio (egui nativo).
use crate::audio;
use crate::engine::{Cmd, Mode, Status};
use crate::export::{self, Format};
use crate::project::*;
use egui::{Align, Align2, Color32, CornerRadius, FontId, Frame, Key, Layout, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[path = "mezcla/plugins_ui.rs"]
mod plugins_ui;
use plugins_ui::*;
#[path = "estudio/studio_ui.rs"]
mod studio_ui;
use studio_ui::*;
#[path = "mezcla/plugin_ui.rs"]
mod plugin_ui;
#[path = "tutorial.rs"]
mod tutorial;
#[path = "estudio/rec_view.rs"]
mod rec_view;
#[path = "mezcla/masterizado_view.rs"]
mod masterizado_view;
#[path = "estudio/pads_view.rs"]
mod pads_view;
#[path = "mezcla/efectos_view.rs"]
mod efectos_view;
#[path = "teclas.rs"]
mod teclas;
#[path = "estudio/clips_view.rs"]
mod clips_view;
#[path = "piano_roll/roll_extra.rs"]
mod roll_extra;
#[path = "piano_roll/roll_cel.rs"]
mod roll_cel;
use clips_view::{Barra, ClipCopia, Toque};
#[path = "estudio/pistas.rs"]
mod pistas;
#[path = "estudio/seleccion.rs"]
mod seleccion;
use pistas::PlSel;
#[path = "mezcla/retune_view.rs"]
mod retune_view;
#[path = "herramientas/herramientas_ui.rs"]
mod herramientas_ui;
#[path = "estudio/pistas_extra.rs"]
mod pistas_extra;
#[path = "herramientas/utilidades_ui.rs"]
mod utilidades_ui;
#[path = "piano_roll/roll_pc.rs"]
mod roll_pc;
#[path = "estudio/banco_ui.rs"]
mod banco_ui;
#[path = "ventanas/acerca_ui.rs"]
mod acerca_ui;
#[path = "ventanas/novedades_ui.rs"]
mod novedades_ui;
#[path = "ventanas/actualizar_ui.rs"]
mod actualizar_ui;
#[path = "ventanas/carga_ui.rs"]
mod carga_ui;
use actualizar_ui::Actualiz;
#[path = "estudio/instrumentos_ui.rs"]
mod instrumentos_ui;
use instrumentos_ui::{NavInst, ParaQue};
#[path = "piano_roll/roll_lateral.rs"]
mod roll_lateral;
#[path = "estudio/vistas_ui.rs"]
mod vistas_ui;
#[path = "mixengine/mixengine_ui.rs"]
mod mixengine_ui;
#[path = "laboratorio/laboratorio_ui.rs"]
mod laboratorio_ui;
#[path = "video/video_ui.rs"]
mod video_ui;
#[path = "movimiento.rs"]
mod movimiento;
use vistas_ui::AnimVistas;
#[path = "herramientas/separador_ui.rs"]
mod separador_ui;
#[path = "estudio/karaoke_ui.rs"]
mod karaoke_ui;
use separador_ui::Separador;
#[path = "estudio/rack_orden.rs"]
mod rack_orden;
use rack_orden::ArrastreRack;
#[path = "estudio/paleta_ui.rs"]
mod paleta_ui;
use paleta_ui::Paleta;
#[path = "piano_roll/roll_partitura.rs"]
mod roll_partitura;
#[path = "estudio/teclas_inteligentes.rs"]
mod teclas_inteligentes;
#[path = "estudio/progresiones.rs"]
mod progresiones;
use teclas_inteligentes::TeclasInt;
#[path = "estudio/teclado_pc.rs"]
mod teclado_pc;
use teclado_pc::TecladoPc;
use utilidades_ui::{Afinador, AutoVivo, Latencia};
use herramientas_ui::Salida;
use retune_view::Retune;
use plugin_ui::*;
use std::path::Path;

pub struct Platform {
    pub data_dir: PathBuf,
    pub export_dir: PathBuf,
    /// carpeta de las canciones exportadas si es otra (Android: Música/NoName Studio)
    pub audio_dir: Option<PathBuf>,
    pub mobile: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Playlist,
    Rack,
    Roll,
    Mixer,
    Pads,
}

// Paleta monocroma «metal líquido»: negro profundo, grises neutros y plata.
const ACCENT: Color32 = Color32::from_gray(229);
const ACCENT2: Color32 = Color32::from_gray(193);
const BG: Color32 = Color32::from_gray(10);
const PANEL: Color32 = Color32::from_gray(17);
const PANEL2: Color32 = Color32::from_gray(27);
const LINE: Color32 = Color32::from_gray(40);
const DIM: Color32 = Color32::from_gray(125);
const GREEN: Color32 = Color32::from_rgb(58, 214, 140);
const RED: Color32 = Color32::from_rgb(255, 76, 80);

const CHORDS: [(&str, &[i32]); 10] = [
    ("Nota", &[0]),
    ("Acorde m9 abierto", &[0, 7, 15, 22, 26]),
    ("Acorde maj9 abierto", &[0, 7, 16, 23, 26]),
    ("Acorde m11 abierto", &[0, 7, 10, 15, 17]),
    ("Acorde m7 abierto (drop 2)", &[0, 10, 15, 19]),
    ("Acorde 7b13 abierto", &[0, 10, 16, 20]),
    ("Acorde sus4 abierto", &[0, 7, 10, 17]),
    ("Tríada menor abierta", &[0, 7, 15]),
    ("Tríada mayor abierta", &[0, 7, 16]),
    ("Octava", &[0, 12]),
];
const NOTE_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const LOW: u8 = 24;
const HIGH: u8 = 96;
const RH: f32 = 16.0;
const CW: f32 = 22.0;
const KW: f32 = 84.0;
const BW: f32 = 46.0;
const TH: f32 = 74.0;

fn nname(m: u8) -> String {
    format!("{}{}", NOTE_NAMES[(m % 12) as usize], m as i32 / 12 - 1)
}
fn c32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
fn is_black(m: u8) -> bool {
    matches!(m % 12, 1 | 3 | 6 | 8 | 10)
}

enum RollDrag {
    Move { idx: Vec<usize>, orig: Vec<(u32, u8)>, s0: i32, m0: i32 },
    Resize { idx: Vec<usize> },
}
struct ExportJob {
    progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<export::Done, String>>,
    fmt: Format,
    started: Instant,
}

pub struct StudioApp {
    p: Project,
    hist: Vec<Project>,
    status: Arc<Status>,
    audio: Option<audio::AudioOut>,
    audio_err: Option<String>,
    song_mode: bool,
    metro: bool,
    sel_pat: u32,
    sel_ch: u32,
    view: View,
    show_playlist: bool,
    /// PC: zona de abajo (Channel Rack / Piano Roll / Mixer / Pads) abierta, y la vista que se vio la última vez
    ver_vista: bool,
    vista_prev: View,
    tool: usize,
    note_len: u32,
    note_vel: f32,
    open_set: HashSet<u32>,
    roll_drag: Option<RollDrag>,
    roll_velocity_drag: Option<(u32, u32, usize, f32, f32)>,
    /// Piano Roll: notas seleccionadas, modo (0 dibujar, 1 seleccionar), zoom, imán, portapapeles,
    /// menú de una nota (índice, dónde, canal, cuadros abierto), pantalla completa y vista anterior
    roll_sel: HashSet<usize>,
    roll_modo: u8,
    roll_zx: f32,
    roll_zy: f32,
    roll_zoom_manual: bool,
    roll_iman: u32,
    roll_copia: Vec<Note>,
    roll_menu: Option<(usize, Pos2, u32, u32)>,
    roll_completo: bool,
    vista_antes_roll: View,
    roll_marco: Option<Pos2>,
    roll_seguir: Option<f32>,
    /// Piano Roll del teléfono: panel de herramientas, teclado en vivo (octava, dedos y notas sonando)
    /// y carril de fuerza a la vista
    roll_panel: bool,
    roll_teclado: bool,
    roll_fuerza_cel: bool,
    roll_octava: i32,
    roll_dedos: std::collections::HashMap<u64, Pos2>,
    roll_tocando: std::collections::HashMap<u64, u8>,
    step_drag: Option<(u32, usize)>,
    /// teléfono: dedo apoyado en un paso (canal, paso, cuándo, dónde) y, tras mantenerlo, ajuste de su
    /// fuerza deslizando arriba/abajo (canal, paso, fuerza al empezar, dónde empezó)
    paso_toque: Option<(u32, usize, f64, Pos2)>,
    paso_fuerza: Option<(u32, usize, f32, Pos2)>,
    roll_x: f32,
    roll_center: bool,
    msg: String,
    job: Option<ExportJob>,
    logo: Option<egui::TextureHandle>,
    plat: Platform,
    dirty: Option<Instant>,
    meters: Vec<f32>,
    mmeter: [f32; 2],
    open_list: Option<Vec<PathBuf>>,
    pub autotest: Option<AutoTest>,
    wins: Vec<Win>,
    eq_drag: Option<usize>,
    spec: Vec<f32>,
    samples: crate::engine::Samples,
    raws: std::collections::HashMap<(u32, u32), (Arc<Vec<f32>>, f32)>,
    takes: std::collections::HashMap<(u32, u32), TakeView>,
    rec: Option<RecState>,
    in_meter: f32,
    tune_tx: mpsc::Sender<TuneDone>,
    tune_rx: mpsc::Receiver<TuneDone>,
    tune_busy: usize,
    maximized: bool,
    gr_hold: [f32; 2],
    ctx: Option<egui::Context>,
    files: crate::media::Files,
    pending: HashSet<String>,
    bad_files: HashSet<String>,
    file_tx: mpsc::Sender<FileMsg>,
    file_rx: mpsc::Receiver<FileMsg>,
    files_dirty: bool,
    wave_peaks: std::collections::HashMap<String, (Arc<Vec<f32>>, f32)>,
    left_tab: u8,
    browser: Browser,
    snap_steps: u32,
    pl_drag: Option<PlDrag>,
    pl_menu: Option<PlMenu>,
    pl_org: Pos2,
    pl_rect: Option<Rect>,
    play_from: u32,
    /// paso donde se pausó (de la canción o del patrón), para seguir desde ahí
    pausa: Option<u32>,
    /// clips de la última grabación y dónde empezó: si se borran, el cabezal vuelve ahí
    ultima_toma: Option<(Vec<u32>, u32)>,
    #[cfg(not(target_os = "android"))]
    midi_conn: Option<crate::midi::input::Conn>,
    midi_tx: mpsc::Sender<crate::midi::Live>,
    midi_rx: mpsc::Receiver<crate::midi::Live>,
    midi_rec: bool,
    midi_held: std::collections::HashMap<u8, (u32, f64, f32)>,
    rec_track: Option<TrackRec>,
    /// pistas extra de la grabación multipista
    rec_extra: Vec<TrackRec>,
    settings: Settings,
    last_version: Instant,
    version_dirty: bool,
    /// masterizado en curso (y si se lanzó solo); su bandera para cancelarlo; cuándo relanzarlo; volumen final medido
    master_job: Option<(mpsc::Receiver<MasterRes>, bool)>,
    mast_cancel: Option<Arc<AtomicBool>>,
    mast_pendiente: Option<Instant>,
    /// (LUFS, ganancia del limitador) del último masterizado
    master_lufs: Option<(f32, f32)>,
    master_target: usize,
    /// mastering: estilo, intensidad (0 ligero, 1 normal, 2 pesado), graves/medios/agudos
    /// y canción de referencia (nombre, sonoridad, balance de graves/medios/agudos)
    master_estilo: usize,
    master_int: f32,
    master_eq_on: bool,
    /// panel «Masterizando» abierto y escuchar sin master
    mast_panel: bool,
    sin_master: bool,
    /// en el teléfono: cuál de los dos paneles se abrió último (el otro se cierra)
    mic_antes_que_mast: bool,
    /// recortes del micrófono ya vistos y cuándo cambió por última vez (aviso de saturación)
    recortes_vistos: (u32, f64),
    master_eq3: [f32; 3],
    master_ref: Option<(String, f32, [f32; 3])>,
    scale_snap: bool,
    sampler_sens: f32,
    auto_drag: Option<usize>,
    lufs_hold: [f32; 3],
    tpeak_hold: f32,
    load_hold: f32,
    plug: PlugState,
    trash_rx: Option<mpsc::Receiver<Box<dyn crate::engine::Proc>>>,
    /// paso actual del tutorial de bienvenida
    tut: Option<usize>,
    tut_rects: std::collections::HashMap<&'static str, Rect>,
    tut_base: usize,
    tut_ok: bool,
    /// en este paso ya se vio la tarea sin hacer (evita que un paso se cumpla solo al entrar)
    tut_falso: bool,
    /// se abrió el menú Exportar durante este paso del tutorial
    tut_export: bool,
    /// el tutorial armó su base oscura: marca dónde poner los golpes y las notas
    tut_guia: bool,
    /// picos (cada 10 ms) de lo que se está grabando
    rec_peaks: Vec<f32>,
    rec_leido: usize,
    /// micrófono abierto solo para escucharse (sin grabar)
    mic_mon: Option<audio::Recorder>,
    /// panel del micrófono abierto abajo
    mic_panel: bool,
    /// historial reciente de la voz: (nota cantada, nota corregida) para el gráfico
    trazo: std::collections::VecDeque<(f32, f32)>,
    /// ancho de un compás en la playlist (zoom)
    pl_bw: f32,
    /// desplazamiento horizontal que pide el seguimiento de la canción para el próximo cuadro
    pl_seguir: Option<f32>,
    /// posición del motor para dibujar: (último aviso, cuándo llegó, último valor mostrado)
    pos_reloj: std::cell::Cell<(f64, Instant, f64)>,
    /// cabezal animado al volver (playlist y piano roll): desde dónde, cuándo empezó, último mostrado
    pub(super) cab_anim: [Option<(f32, f64)>; 2],
    pub(super) cab_ult: [f32; 2],
    /// paneo de la playlist (arrastrar el fondo): desplazamiento pedido, si se está arrastrando,
    /// velocidad para la inercia y cuándo la moviste a mano (el seguimiento espera un poco)
    pl_mover: Option<Vec2>,
    pl_paneo: bool,
    pl_vel: Vec2,
    pl_manual: f64,
    /// tijera de la playlist: tocar un clip lo corta ahí
    pl_tijera: bool,
    /// cuándo se movió el Piano Roll a mano (rueda o botón del medio)
    roll_manual: f64,
    /// paneo solo de lado (empezó en la regla de compases)
    pl_paneo_h: bool,
    /// portapapeles de la playlist, toque en curso (teléfono), barrita de acciones y último toque (doble toque)
    pl_copia: Option<ClipCopia>,
    /// pista o clip elegido en la playlist (los atajos actúan sobre eso)
    pl_sel: Option<PlSel>,
    /// más pistas elegidas junto con la de `pl_sel` (Ctrl+clic, Shift+clic o arrastrando sobre las cabeceras)
    pl_multi: Vec<u32>,
    /// arrastrando sobre las cabeceras para elegir varias: pista donde empezó
    pl_rango: Option<u32>,
    /// arrastrando el cabezal desde su franja (debajo de los números)
    pl_scrub: bool,
    /// más clips elegidos junto con el de `pl_sel` (recuadro o Ctrl+clic)
    pl_clips: Vec<seleccion::ClipRef>,
    /// cuadro de la playlist elegido para pegar (pista, paso): clic en un lugar vacío lo marca
    pl_destino: Option<(u32, u32)>,
    /// lo copiado en la playlist ya dejó su marca en el portapapeles de Windows (sin eso Ctrl+V no llega)
    copia_sistema: bool,
    /// la selección se ve un rato y después se desvanece (sigue elegida, invisible):
    /// cómo era la última vez, cuándo cambió y cuánto se ve ahora (0..1)
    pl_sel_firma: String,
    pl_sel_t: f64,
    pl_sel_vis: f32,
    /// renombrando una pista: (pista, texto, primer cuadro)
    pl_renombrar: Option<(u32, String, bool)>,
    pl_toque: Option<Toque>,
    pl_barra: Option<Barra>,
    /// menú de opciones de una pista (pista, dónde, cuadros abierto)
    pl_menu_pista: Option<(u32, Pos2, u32)>,
    pl_doble: (f64, Option<(Kind, u32)>),
    /// Ajustes > Teclas: acción esperando su tecla nueva
    tecla_captura: Option<&'static str>,
    /// tecla de mover la vista: None = suelta; Some(se usó para arrastrar)
    mano: Option<bool>,
    /// toques de «Tocar» para sacar el tempo
    toques: Vec<f64>,
    /// pads de batería y acordes
    pads: pads_view::Pads,
    /// permisos de Android ya pedidos; lista de micrófonos (y cuándo se leyó)
    permisos_pedidos: bool,
    /// cuándo se abrió la app
    inicio: Instant,
    /// última vez que se reconectó el audio; lista de salidas (se lee junto con las entradas)
    reconexion: Option<Instant>,
    salidas: Vec<String>,
    /// se pidió el permiso del micrófono y se espera la respuesta
    mic_esperando: Option<Instant>,
    entradas: Vec<String>,
    entradas_t: Option<Instant>,
    /// selector de audio del teléfono abierto (None dentro = lista de lugares)
    elegir_audio: Option<Option<PathBuf>>,
    /// pista donde va el próximo audio importado desde el selector del teléfono (menú de la pista)
    importar_en: Option<u32>,
    /// el audio elegido en el selector del teléfono va al Channel Rack (pad nuevo) y no a la playlist
    elegir_al_rack: bool,
    /// el selector del teléfono elige una carpeta para usarla como kit de los Pads
    elegir_kit_dir: bool,
    /// última canción exportada (aviso con «Compartir» / «Abrir carpeta»)
    exportado: Option<(PathBuf, Instant)>,
    /// cuándo se pidió cerrar el aviso de exportado (sale animado por el mismo borde)
    exportado_cierre: Option<Instant>,
    /// filas de la playlist antes de plegar/desplegar un grupo y cuándo empezó el cambio
    filas_anim: Option<(Vec<(f32, f32)>, Instant)>,
    elegir_cache: Option<(PathBuf, Vec<(String, PathBuf, bool)>)>,
    /// panel lateral de letras y notas
    letras_panel: bool,
    /// pestaña del panel: 0 = notas, 1 = letra
    letras_tab: u8,
    /// karaoke encendido en la pestaña Letra: la letra se ilumina y se sigue mientras suena
    letras_karaoke: bool,
    /// línea del karaoke que sonaba en el cuadro anterior (para seguirla al cambiar)
    karaoke_ultima: Option<usize>,
    /// llegó una letra nueva que todavía no se vio: se anima al mostrarse el panel Letras
    letra_nueva: bool,
    /// cuándo empezó la animación de la letra que llega (segundos de egui)
    letra_anim: Option<f64>,
    /// fuente en negrita del karaoke: 0 = sin cargar, 1 = cargando, 2 = lista, 3 = no hay
    negrita: u8,
    /// editor Retune abierto (y clip que se está analizando)
    retune: Option<Retune>,
    retune_cargando: Option<u32>,
    /// «Proyecto completo» (Exportar) en curso: resultado, audios hechos y total
    compartiendo: Option<(mpsc::Receiver<String>, Arc<AtomicU32>, usize)>,
    /// tarjeta de carga al exportar (anillo con porcentaje y «¡Listo!»)
    carga: Option<carga_ui::Carga>,
    /// proyecto abierto que trae audio: se pone cuando el audio ya está en su lugar
    abriendo: Option<(mpsc::Receiver<Result<usize, String>>, Project, PathBuf)>,
    /// sonidos parecidos a un clip: (clip, resultados, buscando)
    similares: Option<(u32, Vec<(PathBuf, f32)>, bool)>,
    /// menú «+ Añadir pista» abierto: (posición, cuadros que lleva abierto)
    menu_pista_nueva: Option<(Pos2, u32)>,
    /// ayuda del Piano Roll según dónde está el cursor (PC)
    roll_ayuda: String,
    /// Piano Roll (PC): escuchar al poner notas y panel lateral abierto
    roll_escuchar: bool,
    /// PC: borrando notas con el botón derecho apretado
    roll_borrando: bool,
    /// pestañas de las vistas: animación y si el último cambio fue con F1…F4
    anim_vistas: AnimVistas,
    /// MixEngine (F5): mezclar como DJ
    mix: mixengine_ui::MixEngine,
    /// Laboratorio de sonido (F6)
    lab: laboratorio_ui::Laboratorio,
    /// Video para redes (F7)
    video: video_ui::VideoMod,
    /// prueba (NN_MIX): poner a sonar el plato A apenas cargue
    mix_auto_tocar: bool,
    teclas_int: TeclasInt,
    /// generador de progresiones de acordes
    prog: progresiones::Progresion,
    /// canales cuyas notas fantasma no se muestran en el piano roll
    fantasmas_ocultos: std::collections::HashSet<u32>,
    /// tocar el Piano Roll con el teclado de la PC
    teclado_pc: TecladoPc,
    /// zoom de la Playlist y del Piano Roll en el cuadro anterior (para vincularlos)
    zoom_prev: (f32, f32),
    /// el zoom del Piano Roll lo cambiaste tú en este cuadro (no el ajuste automático)
    zoom_toque: bool,
    /// el Piano Roll muestra la partitura en vez de la cuadrícula
    roll_partitura: bool,
    paleta: Paleta,
    rack_arrastre: ArrastreRack,
    separador: Separador,
    /// explorador de instrumentos
    nav_inst: NavInst,
    /// actualizaciones desde GitHub
    actualiz: Actualiz,
    /// filas del Channel Rack de este cuadro (canal, rectángulo) para ordenar arrastrando
    rack_filas: Vec<(u32, Rect)>,
    vista_por_tecla: bool,
    roll_lateral: bool,
    /// herramientas: afinador, prueba de latencia, aprender MIDI, automatización en vivo, AutoMix
    afinador: Option<Afinador>,
    latencia: Option<Latencia>,
    midi_aprender: Option<AutoTarget>,
    auto_vivo: AutoVivo,
    automix_trabajando: bool,
    /// canales cuyo patrón ya se vació en esta grabación MIDI (modo reemplazar)
    midi_reemplazo: HashSet<(u32, u32)>,
    /// archivo del proyecto (None = todavía sin guardar)
    proj_path: Option<PathBuf>,
    /// hay cambios sin guardar
    cambios: bool,
    /// acción que espera la respuesta de «¿Guardar cambios?»
    pendiente: Option<Pend>,
    /// copia de rescate: hay una de un cierre inesperado (se ofrece recuperarla) y cuándo se escribió la última
    rescate: bool,
    ultimo_rescate: Instant,
    cerrar_ok: bool,
    titulo: String,
    last_auto: Instant,
    zoom_puesto: f32,
    ajuste_sec: usize,
    export_dir_inicial: PathBuf,
    /// teléfono: la pantalla se pidió encendida (mientras suena o graba)
    pantalla_on: bool,
}

/// Acciones que pueden perder cambios sin guardar.
#[derive(Clone, Copy, PartialEq)]
enum Pend {
    Cerrar,
    Nuevo(usize),
    Abrir,
}

/// Prueba automática de la interfaz (se activa con --autotest).
pub struct AutoTest {
    pub frame: u32,
    pub log: Vec<String>,
}

impl StudioApp {
    pub fn new(cc: &eframe::CreationContext<'_>, plat: Platform) -> Self {
        setup_style(&cc.egui_ctx, plat.mobile);
        let _ = std::fs::create_dir_all(&plat.data_dir);
        let mut settings = StudioApp::load_settings(&plat.data_dir);
        // el piano de verdad elegido: el banco se lee ya, así la primera nota suena
        if settings.piano_casilla {
            crate::banco::cargar_de_fondo();
        }
        if plat.mobile && !settings.zoom_movil_v2 {
            settings.zoom_movil_v2 = true;
            if settings.zoom >= 1.29 {
                settings.zoom = 1.0;
            }
            if let Ok(s) = serde_json::to_string_pretty(&settings) {
                let _ = std::fs::write(plat.data_dir.join("ajustes.json"), s);
            }
        }
        // por defecto siempre empieza un proyecto nuevo; el último solo si así está en Ajustes
        let ultimo = if settings.abrir_ultimo {
            std::fs::read_to_string(plat.data_dir.join("autosave.json")).ok().and_then(|s| serde_json::from_str::<Project>(&s).ok()).filter(|p| p.version == 1 && !p.patterns.is_empty() && !p.channels.is_empty())
        } else {
            None
        };
        let p = ultimo.unwrap_or_else(|| StudioApp::proyecto_nuevo(&settings));
        let status = Arc::new(Status::new());
        let (mut audio, audio_err) = match audio::start(p.clone(), status.clone(), &settings.salida, settings.buffer).or_else(|_| audio::start(p.clone(), status.clone(), "", 0)) {
            Ok(a) => (Some(a), None),
            Err(e) => (None, Some(e)),
        };
        let trash_rx = audio.as_mut().and_then(|a| a.trash.take());
        studio_ui::ES_MOVIL.store(plat.mobile, Ordering::Relaxed);
        let export_dir_inicial = plat.export_dir.clone();
        let mut plat = plat;
        if !settings.export_dir.is_empty() && std::path::Path::new(&settings.export_dir).is_dir() {
            plat.export_dir = PathBuf::from(&settings.export_dir);
        }
        let hay_rescate = plat.data_dir.join("recuperacion.json").exists();
        let (file_tx, file_rx) = mpsc::channel();
        let (midi_tx, midi_rx) = mpsc::channel();
        let logo = load_logo(&cc.egui_ctx);
        let sel_pat = p.patterns[0].id;
        let sel_ch = p.channels.iter().find(|c| c.inst.melodic()).unwrap_or(&p.channels[0]).id;
        let msg = match &audio_err {
            None if plat.mobile => "Listo.".to_string(),
            None => "Listo. Espacio: reproducir · Enter: PAT/SONG · F1 a F4: abrir o cerrar ventanas · F5: MixEngine.".to_string(),
            Some(e) => format!("Sin audio: {e}"),
        };
        let (tune_tx, tune_rx) = mpsc::channel();
        let mut app = StudioApp {
            p,
            hist: vec![],
            status,
            audio,
            audio_err,
            song_mode: false,
            metro: false,
            sel_pat,
            sel_ch,
            view: if plat.mobile { View::Playlist } else { View::Rack },
            show_playlist: true,
            ver_vista: true,
            vista_prev: View::Rack,
            tool: 0,
            note_len: 4,
            note_vel: 0.8,
            open_set: HashSet::new(),
            roll_drag: None,
            roll_velocity_drag: None,
            roll_sel: HashSet::new(),
            roll_modo: 0,
            roll_zx: 1.0,
            roll_zy: if plat.mobile { 2.0 } else { 1.0 },
            roll_zoom_manual: false,
            roll_iman: 1,
            roll_copia: vec![],
            roll_menu: None,
            roll_completo: false,
            vista_antes_roll: View::Playlist,
            roll_marco: None,
            roll_seguir: None,
            roll_panel: false,
            roll_teclado: false,
            roll_fuerza_cel: false,
            roll_octava: 4,
            roll_dedos: Default::default(),
            roll_tocando: Default::default(),
            step_drag: None,
            paso_toque: None,
            paso_fuerza: None,
            roll_x: 0.0,
            roll_center: true,
            msg,
            job: None,
            logo,
            plat,
            dirty: None,
            meters: vec![0.0; 64],
            mmeter: [0.0; 2],
            open_list: None,
            autotest: None,
            wins: vec![],
            eq_drag: None,
            spec: vec![],
            samples: Default::default(),
            raws: Default::default(),
            takes: Default::default(),
            rec: None,
            in_meter: 0.0,
            tune_tx,
            tune_rx,
            tune_busy: 0,
            maximized: false,
            gr_hold: [0.0; 2],
            ctx: Some(cc.egui_ctx.clone()),
            files: Default::default(),
            pending: HashSet::new(),
            bad_files: HashSet::new(),
            file_tx,
            file_rx,
            files_dirty: true,
            wave_peaks: Default::default(),
            left_tab: 0,
            browser: Browser::default(),
            snap_steps: 0,
            pl_drag: None,
            pl_menu: None,
            pl_org: Pos2::ZERO,
            pl_rect: None,
            play_from: 0,
            pausa: None,
            ultima_toma: None,
            #[cfg(not(target_os = "android"))]
            midi_conn: None,
            midi_tx,
            midi_rx,
            midi_rec: false,
            midi_held: Default::default(),
            rec_track: None,
            rec_extra: Vec::new(),
            settings,
            last_version: Instant::now(),
            version_dirty: false,
            master_job: None,
            mast_cancel: None,
            mast_pendiente: None,
            master_lufs: None,
            master_target: 0,
            master_estilo: 0,
            master_int: 1.0,
            master_eq_on: false,
            mast_panel: false,
            mic_antes_que_mast: false,
            recortes_vistos: (0, -100.0),
            sin_master: false,
            master_eq3: [0.0; 3],
            master_ref: None,
            scale_snap: false,
            sampler_sens: 0.5,
            auto_drag: None,
            lufs_hold: [-70.0; 3],
            tpeak_hold: 0.0,
            load_hold: 0.0,
            plug: PlugState::default(),
            trash_rx,
            tut: None,
            tut_rects: Default::default(),
            tut_base: 0,
            tut_ok: false,
            tut_falso: false,
            tut_export: false,
            tut_guia: false,
            rec_peaks: Vec::new(),
            rec_leido: 0,
            mic_mon: None,
            mic_panel: false,
            trazo: std::collections::VecDeque::with_capacity(400),
            pl_bw: 72.0,
            pl_seguir: None,
            pos_reloj: std::cell::Cell::new((0.0, Instant::now(), 0.0)),
            cab_anim: [None; 2],
            cab_ult: [0.0; 2],
            pl_mover: None,
            pl_paneo: false,
            pl_vel: Vec2::ZERO,
            pl_manual: -100.0,
            pl_tijera: false,
            roll_manual: -100.0,
            pl_paneo_h: false,
            tecla_captura: None,
            pl_copia: None,
            pl_sel: None,
            pl_multi: vec![],
            pl_rango: None,
            pl_scrub: false,
            pl_clips: vec![],
            pl_destino: None,
            copia_sistema: false,
            pl_sel_firma: String::new(),
            pl_sel_t: 0.0,
            pl_sel_vis: 1.0,
            pl_renombrar: None,
            pl_toque: None,
            pl_menu_pista: None,
            pl_barra: None,
            pl_doble: (-10.0, None),
            mano: None,
            permisos_pedidos: false,
            pads: Default::default(),
            toques: vec![],
            inicio: Instant::now(),
            reconexion: None,
            salidas: vec![],
            mic_esperando: None,
            entradas: vec![],
            entradas_t: None,
            elegir_audio: None,
            importar_en: None,
            elegir_al_rack: false,
            elegir_kit_dir: false,
            exportado: None,
            exportado_cierre: None,
            filas_anim: None,
            elegir_cache: None,
            letras_panel: false,
            letras_tab: 0,
            letras_karaoke: false,
            karaoke_ultima: None,
            letra_nueva: false,
            letra_anim: None,
            negrita: 0,
            retune: None,
            retune_cargando: None,
            compartiendo: None,
            carga: None,
            abriendo: None,
            similares: None,
            menu_pista_nueva: None,
            roll_ayuda: String::new(),
            roll_escuchar: true,
            roll_borrando: false,
            anim_vistas: AnimVistas::default(),
            mix: Default::default(),
            lab: Default::default(),
            video: Default::default(),
            mix_auto_tocar: false,
            teclas_int: TeclasInt::default(),
            prog: progresiones::Progresion::default(),
            fantasmas_ocultos: Default::default(),
            teclado_pc: TecladoPc::default(),
            zoom_prev: (0.0, 0.0),
            zoom_toque: false,
            roll_partitura: false,
            paleta: Paleta::default(),
            rack_arrastre: ArrastreRack::default(),
            separador: Separador::default(),
            nav_inst: NavInst::default(),
            actualiz: Actualiz::default(),
            rack_filas: vec![],
            vista_por_tecla: false,
            roll_lateral: true,
            afinador: None,
            latencia: None,
            midi_aprender: None,
            auto_vivo: AutoVivo::default(),
            automix_trabajando: false,
            midi_reemplazo: HashSet::new(),
            proj_path: None,
            cambios: false,
            pendiente: None,
            rescate: hay_rescate,
            ultimo_rescate: Instant::now(),
            cerrar_ok: false,
            titulo: String::new(),
            last_auto: Instant::now(),
            zoom_puesto: -1.0,
            ajuste_sec: 0,
            export_dir_inicial,
            pantalla_on: false,
        };
        if !app.settings.tutorial_done {
            app.tut_mostrar(0);
        }
        app.reload_takes();
        app.plugins_list_load();
        app.plugins_reload_all();
        #[cfg(not(target_os = "android"))]
        if !app.plat.mobile && !crate::midi::input::ports().is_empty() {
            app.midi_connect();
        }
        app
    }

    // ---------- estado y edición ----------
    fn cmd(&self, c: Cmd) {
        if let Some(a) = &self.audio {
            let _ = a.tx.send(c);
        }
    }
    fn send(&mut self) {
        self.cmd(Cmd::Project(Box::new(self.p.clone())));
        self.dirty = Some(Instant::now());
        self.files_dirty = true;
        self.version_dirty = true;
        self.cambios = true;
        if self.settings.escucharme {
            // por si cambió la tonalidad: el autotune en vivo la sigue
            self.escucha_sync();
        }
    }

    /// Proyecto nuevo según los ajustes (plantilla y tempo).
    fn proyecto_nuevo(s: &Settings) -> Project {
        let i = s.plantilla_nueva.min(crate::templates::TEMPLATES.len() - 1);
        let mut p = crate::templates::build(i);
        if i == 0 {
            p.bpm = s.bpm_nuevo.clamp(50.0, 200.0);
        }
        p
    }

    /// Hace una acción que podría perder cambios, preguntando antes si hace falta.
    fn pedir(&mut self, a: Pend) {
        if self.cambios && self.settings.preguntar && self.autotest.is_none() {
            self.pendiente = Some(a);
        } else {
            self.hacer(a);
        }
    }
    fn hacer(&mut self, a: Pend) {
        self.pendiente = None;
        match a {
            Pend::Cerrar => {
                self.cerrar_ok = true;
                if let Some(c) = &self.ctx {
                    c.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Pend::Nuevo(i) => {
                self.stop();
                self.snap();
                self.p = if i == usize::MAX { StudioApp::proyecto_nuevo(&self.settings) } else { crate::templates::build(i) };
                self.fix_selection();
                self.send();
                self.reload_takes();
                self.plugins_reload_all();
                self.proj_path = None;
                self.cambios = false;
                self.ultima_toma = None;
                self.msg = "Proyecto nuevo.".into();
            }
            Pend::Abrir => self.open_project_dialog(),
        }
    }

    /// Ventana «¿Guardar los cambios?».
    fn borrar_rescate(&mut self) {
        let _ = std::fs::remove_file(self.plat.data_dir.join("recuperacion.json"));
        let _ = std::fs::remove_file(self.plat.data_dir.join("recuperacion_ruta.txt"));
    }

    /// La última vez la app se cerró de golpe con cambios sin guardar: se ofrece recuperarlos.
    fn dialogo_rescate(&mut self, ctx: &egui::Context) {
        if !self.rescate || self.pendiente.is_some() {
            return;
        }
        let mut r: Option<bool> = None;
        egui::Area::new(egui::Id::new("resc_fondo")).order(egui::Order::Foreground).fixed_pos(ctx.content_rect().min).show(ctx, |ui| {
            let (rr, _) = ui.allocate_exact_size(ctx.content_rect().size(), Sense::click());
            ui.painter().rect_filled(rr, 0, Color32::from_black_alpha(150));
        });
        egui::Area::new(egui::Id::new("dlg_rescate")).order(egui::Order::Tooltip).pivot(Align2::CENTER_CENTER).current_pos(pos_dialogo(ctx, egui::Id::new("dlg_rescate"))).movable(true).show(ctx, |ui| {
            Frame::new().fill(PANEL).stroke(Stroke::new(1.5, ACCENT)).corner_radius(10).inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.set_width(420.0);
                ui.label(RichText::new("¿Recuperar tu trabajo?").strong().size(18.0).color(Color32::WHITE));
                ui.add_space(4.0);
                ui.label(RichText::new("La última vez NoName Studio se cerró de golpe y quedaron cambios sin guardar. Hay una copia de rescate.").size(13.5));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new("Descartar").min_size(Vec2::new(110.0, 32.0))).clicked() {
                        r = Some(false);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if boton_metal(ui, "Recuperar", Vec2::new(130.0, 36.0)).clicked() {
                            r = Some(true);
                        }
                    });
                });
            });
        });
        let Some(si) = r else { return };
        self.rescate = false;
        if si {
            let ruta = self.plat.data_dir.join("recuperacion.json");
            match std::fs::read_to_string(&ruta).ok().and_then(|s| serde_json::from_str::<Project>(&s).ok()) {
                Some(p) if !p.patterns.is_empty() && !p.channels.is_empty() => {
                    let archivo = std::fs::read_to_string(self.plat.data_dir.join("recuperacion_ruta.txt")).unwrap_or_default();
                    self.hist.clear();
                    self.ultima_toma = None;
                    self.p = p;
                    self.fix_selection();
                    self.send();
                    self.reload_takes();
                    self.plugins_reload_all();
                    self.proj_path = if archivo.trim().is_empty() { None } else { Some(PathBuf::from(archivo.trim())) };
                    // queda como cambios sin guardar: Guardar lo escribe en su archivo
                    self.cambios = true;
                    self.ultimo_rescate = Instant::now();
                    self.msg = format!("Trabajo recuperado: «{}». Guárdalo para no perderlo.", self.p.name);
                    return;
                }
                _ => self.msg = "La copia de rescate estaba dañada.".into(),
            }
        }
        self.borrar_rescate();
    }

    fn dialogo_guardar(&mut self, ctx: &egui::Context) {
        let Some(a) = self.pendiente else { return };
        let que = match a {
            Pend::Cerrar => "antes de cerrar",
            Pend::Nuevo(_) => "antes de empezar otro proyecto",
            Pend::Abrir => "antes de abrir otro proyecto",
        };
        let mut r: Option<u8> = None;
        egui::Area::new(egui::Id::new("dlg_fondo")).order(egui::Order::Foreground).fixed_pos(ctx.content_rect().min).show(ctx, |ui| {
            let (rr, _) = ui.allocate_exact_size(ctx.content_rect().size(), Sense::click());
            ui.painter().rect_filled(rr, 0, Color32::from_black_alpha(150));
        });
        egui::Area::new(egui::Id::new("dlg_guardar")).order(egui::Order::Tooltip).pivot(Align2::CENTER_CENTER).current_pos(pos_dialogo(ctx, egui::Id::new("dlg_guardar"))).movable(true).show(ctx, |ui| {
            Frame::new().fill(PANEL).stroke(Stroke::new(1.5, ACCENT)).corner_radius(10).inner_margin(Margin::same(18)).show(ui, |ui| {
                ui.set_width(400.0);
                ui.label(RichText::new("¿Guardar los cambios?").strong().size(18.0).color(Color32::WHITE));
                ui.add_space(4.0);
                ui.label(RichText::new(format!("«{}» tiene cambios sin guardar. ¿Quieres guardarlos {que}?", self.p.name)).size(13.5));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        r = Some(0);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if boton_metal(ui, "Guardar", Vec2::new(130.0, 36.0)).clicked() {
                            r = Some(1);
                        }
                        if ui.add(egui::Button::new("No guardar").min_size(Vec2::new(110.0, 32.0))).clicked() {
                            r = Some(2);
                        }
                    });
                });
            });
        });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            r = Some(0);
        }
        match r {
            Some(0) => self.pendiente = None,
            Some(1) => {
                if self.guardar(false) {
                    self.hacer(a);
                }
            }
            Some(2) => self.hacer(a),
            _ => {}
        }
    }
    fn snap(&mut self) {
        self.hist.push(self.p.clone());
        if self.hist.len() > 150 {
            self.hist.remove(0);
        }
    }
    fn track(&mut self, r: &Response) {
        if r.drag_started() || (r.changed() && !r.dragged()) {
            self.snap();
        }
    }
    fn undo(&mut self) {
        if let Some(p) = self.hist.pop() {
            self.p = p;
            self.fix_selection();
            self.send();
            self.reload_takes();
            self.plugins_reload_all();
            self.msg = "Deshecho.".into();
        } else {
            self.msg = "Nada que deshacer.".into();
        }
    }
    fn fix_selection(&mut self) {
        if self.p.pattern(self.sel_pat).is_none() {
            self.sel_pat = self.p.patterns[0].id;
        }
        if self.p.channel(self.sel_ch).is_none() {
            self.sel_ch = self.p.channels[0].id;
        }
    }
    fn playing(&self) -> bool {
        self.status.playing.load(Ordering::Relaxed)
    }
    fn mode(&self) -> Mode {
        if self.song_mode { Mode::Song } else { Mode::Pattern(self.sel_pat) }
    }
    fn play(&mut self, from: u32) {
        if self.audio.is_none() {
            self.msg = format!("No hay salida de audio: {}", self.audio_err.clone().unwrap_or_default());
            return;
        }
        self.cmd(Cmd::Play { mode: self.mode(), from_step: from });
        self.status.playing.store(true, Ordering::Relaxed);
        self.msg = if self.song_mode { "Reproduciendo canción…".into() } else { format!("Reproduciendo patrón «{}»…", self.cur_pat().name) };
    }
    fn stop(&mut self) {
        if self.rec_track.is_some() {
            self.rec_track_stop();
            return;
        }
        self.cmd(Cmd::Stop);
        self.status.playing.store(false, Ordering::Relaxed);
        self.msg = "Detenido.".into();
    }
    fn toggle_play(&mut self) {
        if self.rec_track.is_some() {
            self.rec_track_stop();
        } else if self.playing() {
            self.pausar()
        } else {
            let pausa = self.pausa.take();
            let from = if !self.song_mode {
                pausa.unwrap_or(0)
            } else if pausa.is_some_and(|p| p == self.play_from) {
                // sigue donde se pausó (si no se movió el cabezal mientras tanto)
                self.play_from
            } else if self.view == View::Roll && self.roll_es_completo() {
                // en el Piano Roll el cabezal arranca en el inicio del patrón que editas
                // (su primera aparición en la canción)
                let pid = self.sel_pat;
                self.p.playlist.iter().filter(|c| c.pat == pid).map(|c| c.inicio()).min().unwrap_or(self.play_from)
            } else {
                self.play_from
            };
            self.play(from)
        }
    }
    /// Pausa: para la música y deja el cabezal donde iba; el play sigue desde ahí.
    fn pausar(&mut self) {
        let pos = self.status.pos().max(0.0);
        self.stop();
        if self.rec_track.is_some() {
            return;
        }
        let paso = if self.song_mode {
            self.play_from = pos.floor() as u32;
            self.play_from
        } else {
            pos.floor() as u32 % (self.cur_pat().bars * 16).max(1)
        };
        self.pausa = Some(paso);
        self.msg = "En pausa.".into();
    }
    /// El cuadrito: para la música y vuelve al principio de la canción.
    fn detener_al_inicio(&mut self) {
        let grabando = self.rec_track.is_some();
        self.stop();
        if grabando {
            return;
        }
        self.play_from = 0;
        self.pausa = None;
    }
    fn set_song_mode(&mut self, song: bool) {
        self.pausa = None;
        self.song_mode = song;
        if self.playing() {
            self.play(0);
        }
    }
    fn select_pat(&mut self, id: u32) {
        if self.sel_pat != id {
            self.sel_pat = id;
            self.roll_center = true;
            if !self.song_mode {
                self.cmd(Cmd::SetMode(Mode::Pattern(id)));
                if self.playing() {
                    self.msg = format!("Reproduciendo patrón «{}»…", self.cur_pat().name);
                }
            }
        }
    }
    fn cur_pat(&self) -> &Pattern {
        self.p.pattern(self.sel_pat).unwrap_or(&self.p.patterns[0])
    }
    fn preview(&self, ch: u32, m: u8, v: f32) {
        self.cmd(Cmd::Preview { ch, m, v });
    }
    fn melodic(&self) -> Vec<(u32, String)> {
        self.p.channels.iter().filter(|c| c.inst.melodic()).map(|c| (c.id, c.name.clone())).collect()
    }
    fn roll_ch(&mut self) -> Option<u32> {
        match self.p.channel(self.sel_ch) {
            Some(c) if c.inst.melodic() => Some(c.id),
            _ => {
                let id = self.p.channels.iter().find(|c| c.inst.melodic())?.id;
                self.sel_ch = id;
                Some(id)
            }
        }
    }
    /// Paso local del patrón seleccionado bajo el cabezal (o None).
    /// Posición de la canción (pasos) para dibujar. El motor la avisa una vez por bloque de audio
    /// (hasta ~45 ms en el teléfono): entre aviso y aviso se avanza con el reloj, así el cabezal y
    /// lo que se graba corren suaves en vez de a saltitos.
    pub(super) fn pos_suave(&self) -> f64 {
        let real = self.status.pos();
        if !self.playing() {
            self.pos_reloj.set((real, Instant::now(), real));
            return real;
        }
        let ahora = Instant::now();
        let (v, t, antes) = self.pos_reloj.get();
        let pasos_s = 1.0 / self.p.step_secs().max(1e-6);
        let (v, t) = if real != v { (real, ahora) } else { (v, t) };
        // nunca más de 0,1 s por delante del último aviso (por si el audio se trabó)
        let est = real + (ahora - t).as_secs_f64().min(0.1) * pasos_s;
        // sin ir para atrás por el temblor entre avisos, salvo un salto de verdad (bucle, inicio)
        let mostrado = if est < antes && antes - est < 1.0 { antes } else { est };
        self.pos_reloj.set((v, t, mostrado));
        mostrado
    }

    /// Cabezal que vuelve animado: cuando salta (parar, ir al inicio, la vuelta de un bucle) no
    /// aparece de golpe en su lugar nuevo, se desliza hasta ahí con una curva suave. `cual`: 0 la
    /// playlist, 1 el piano roll. `a_mano`: lo está arrastrando el usuario (va pegado al dedo).
    pub(super) fn cabezal_suave(&mut self, ctx: &egui::Context, cual: usize, objetivo: f32, a_mano: bool) -> f32 {
        let ahora = ctx.input(|i| i.time);
        let ult = self.cab_ult[cual];
        if a_mano {
            self.cab_anim[cual] = None;
        } else if (objetivo - ult).abs() > 2.0 && self.cab_anim[cual].is_none() {
            self.cab_anim[cual] = Some((ult, ahora));
        }
        let mostrado = match self.cab_anim[cual] {
            Some((desde, t0)) => {
                // más lejos, un poco más de tiempo (entre 0,22 y 0,5 s)
                let dur = (0.22 + (objetivo - desde).abs() as f64 / 400.0).min(0.5);
                let k = ((ahora - t0) / dur).clamp(0.0, 1.0) as f32;
                let e = 1.0 - (1.0 - k).powi(3);
                if k >= 1.0 {
                    self.cab_anim[cual] = None;
                } else {
                    ctx.request_repaint();
                }
                desde + (objetivo - desde) * e
            }
            None => objetivo,
        };
        self.cab_ult[cual] = mostrado;
        mostrado
    }

    fn local_step(&self) -> Option<f64> {
        if !self.playing() {
            return None;
        }
        let pos = self.pos_suave();
        let p = self.cur_pat();
        let len = p.len_steps() as f64;
        if !self.song_mode {
            return Some(pos.rem_euclid(len));
        }
        self.p.playlist.iter().filter(|c| c.pat == p.id).map(|c| pos - c.inicio() as f64).find(|l| *l >= 0.0 && *l < len)
    }

    // ---------- archivos ----------
    /// Guardado automático: solo si está activado en Ajustes.
    fn autosave(&mut self) {
        let min = self.settings.autoguardar_min;
        let quieto = self.dirty.is_none_or(|t| t.elapsed() > Duration::from_millis(1500));
        // copia de rescate escondida (no toca tus archivos): solo sirve si la app se cierra de golpe
        if !self.rescate {
            let ruta = self.plat.data_dir.join("recuperacion.json");
            if self.cambios && quieto && self.ultimo_rescate.elapsed() > Duration::from_secs(40) {
                self.ultimo_rescate = Instant::now();
                if let Ok(s) = serde_json::to_string(&self.p) {
                    let _ = std::fs::write(&ruta, s);
                    let _ = std::fs::write(self.plat.data_dir.join("recuperacion_ruta.txt"), self.proj_path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default());
                }
            } else if !self.cambios && self.ultimo_rescate.elapsed() > Duration::from_secs(2) {
                // ya está guardado (o se descartó): la copia de rescate sobra (se revisa cada 2 s)
                self.ultimo_rescate = Instant::now();
                if ruta.exists() {
                    self.borrar_rescate();
                }
            }
        }
        if min == 0 || !self.cambios || !quieto || self.last_auto.elapsed() < Duration::from_secs(min as u64 * 60) {
            return;
        }
        self.last_auto = Instant::now();
        self.dirty = None;
        if self.proj_path.is_some() {
            self.guardar(false);
        } else {
            self.plugins_store_state();
            if let Ok(s) = serde_json::to_string(&self.p) {
                let _ = std::fs::write(self.plat.data_dir.join("recuperacion.json"), s);
            }
        }
    }
    fn save_project(&mut self) {
        self.guardar(false);
    }
    /// Guarda en el archivo del proyecto (o pide dónde si es nuevo o `como`). Devuelve si se guardó.
    fn guardar(&mut self, como: bool) -> bool {
        self.plugins_store_state();
        let json = match crate::project::a_archivo(&self.p) {
            Ok(s) => s,
            Err(e) => {
                self.msg = format!("Error al guardar: {e}");
                return false;
            }
        };
        if let (false, Some(path)) = (como, self.proj_path.clone()) {
            return match std::fs::write(&path, &json) {
                Ok(_) => {
                    self.cambios = false;
                    self.msg = format!("Guardado: {}", path.display());
                    true
                }
                Err(e) => {
                    self.msg = format!("No se pudo guardar: {e}");
                    false
                }
            };
        }
        #[cfg(not(target_os = "android"))]
        let path = rfd::FileDialog::new()
            .set_title("Guardar proyecto")
            .add_filter("Proyecto NoName Studio", &["nns"])
            .set_directory(&self.plat.export_dir)
            .set_file_name(format!("{}.nns", export::safe_name(&self.p.name)))
            .save_file();
        #[cfg(target_os = "android")]
        let path = {
            let _ = std::fs::create_dir_all(&self.plat.export_dir);
            Some(self.plat.export_dir.join(format!("{}.nns", export::safe_name(&self.p.name))))
        };
        match path {
            Some(path) => match std::fs::write(&path, json) {
                Ok(_) => {
                    self.msg = format!("Proyecto guardado: {}", path.display());
                    self.proj_path = Some(path);
                    self.cambios = false;
                    true
                }
                Err(e) => {
                    self.msg = format!("No se pudo guardar: {e}");
                    false
                }
            },
            None => false,
        }
    }
    /// Guarda una copia del proyecto con todo su audio adentro, para mandarla a otro equipo.
    fn compartir_proyecto(&mut self) {
        self.plugins_store_state();
        let texto = match crate::project::a_archivo(&self.p) {
            Ok(s) => s,
            Err(e) => {
                self.msg = format!("No se pudo exportar el proyecto: {e}");
                return;
            }
        };
        let reunido = crate::compartir::reunir(&self.p, &self.plat.data_dir);
        let nombre = format!("{} (completo).nns", export::safe_name(&self.p.name));
        #[cfg(not(target_os = "android"))]
        let path = rfd::FileDialog::new()
            .set_title("Exportar el proyecto completo")
            .add_filter("Proyecto NoName Studio", &["nns"])
            .set_directory(&self.plat.export_dir)
            .set_file_name(nombre)
            .save_file();
        #[cfg(target_os = "android")]
        let path = {
            let _ = std::fs::create_dir_all(&self.plat.export_dir);
            Some(self.plat.export_dir.join(nombre))
        };
        let Some(path) = path else { return };
        // se arma en segundo plano (comprimir el audio toma unos segundos): la app sigue andando
        let (tx, rx) = mpsc::channel();
        let hechos = Arc::new(AtomicU32::new(0));
        let total = reunido.piezas.len();
        let h = hechos.clone();
        std::thread::spawn(move || {
            let r = crate::compartir::armar(&texto, &reunido, &h).and_then(|b| std::fs::write(&path, &b).map(|_| b.len()).map_err(|e| e.to_string()));
            let msg = match r {
                Ok(bytes) => {
                    let aviso = if reunido.faltan.is_empty() { String::new() } else { format!(" Ojo: faltan {} audio(s) que tampoco están en este equipo.", reunido.faltan.len()) };
                    format!("Proyecto completo guardado ({total} audio(s), {:.0} MB): {}.{aviso}", bytes as f64 / 1048576.0, path.display())
                }
                Err(e) => format!("No se pudo exportar el proyecto: {e}"),
            };
            let _ = tx.send(msg);
        });
        self.compartiendo = Some((rx, hechos, total));
        self.msg = format!("Preparando el proyecto completo (0 de {total} audios)…");
    }
    /// Avance de «compartir» y de «abrir un proyecto con audio» (los dos van en segundo plano).
    fn compartir_paso(&mut self, ctx: &egui::Context) {
        if let Some((rx, hechos, total)) = &self.compartiendo {
            match rx.try_recv() {
                Ok(m) => {
                    let ok = !m.starts_with("No se pudo");
                    let detalle = if ok { format!("{} (completo).nns", export::safe_name(&self.p.name)) } else { m.clone() };
                    self.msg = m;
                    self.compartiendo = None;
                    self.carga_terminada("Exportando el proyecto completo", ok, detalle);
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.msg = format!("Preparando el proyecto completo ({} de {total} audios)…", hechos.load(Ordering::Relaxed));
                    ctx.request_repaint_after(Duration::from_millis(150));
                }
                Err(mpsc::TryRecvError::Disconnected) => self.compartiendo = None,
            }
        }
        if let Some((rx, _, _)) = &self.abriendo {
            match rx.try_recv() {
                Ok(r) => {
                    if let Some((_, p, path)) = self.abriendo.take() {
                        self.poner_abierto(p, path, Some(r));
                    }
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(150)),
                Err(mpsc::TryRecvError::Disconnected) => self.abriendo = None,
            }
        }
    }
    fn open_project_dialog(&mut self) {
        #[cfg(not(target_os = "android"))]
        {
            if let Some(path) = rfd::FileDialog::new().set_title("Abrir proyecto").add_filter("Proyecto NoName Studio", &["nns", "json"]).set_directory(&self.plat.export_dir).pick_file() {
                self.open_path(path);
            }
        }
        #[cfg(target_os = "android")]
        {
            let mut v = vec![];
            for d in [&self.plat.export_dir, &self.plat.data_dir] {
                if let Ok(rd) = std::fs::read_dir(d) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if crate::project::es_ruta_proyecto(&p) && !p.ends_with("autosave.json") {
                            v.push(p);
                        }
                    }
                }
            }
            self.open_list = Some(v);
        }
    }
    /// Abre el proyecto con el que se lanzó la app (doble clic en un archivo .nns).
    pub fn abrir_al_iniciar(&mut self, path: PathBuf) {
        // la copia de rescate se conserva para otra vez: ahora manda el archivo elegido
        self.rescate = false;
        self.open_path(path);
    }
    fn open_path(&mut self, path: PathBuf) {
        let leido = crate::compartir::leer(&path);
        match leido.as_ref().and_then(|(t, _)| crate::project::de_archivo(t)) {
            Some(p) if !p.patterns.is_empty() && !p.channels.is_empty() => match leido.and_then(|(_, cola)| cola) {
                // trae su audio adentro (compartido desde otro equipo): se saca en segundo plano y
                // el proyecto se pone cuando el audio ya está en su lugar
                Some(cola) => {
                    let (tx, rx) = mpsc::channel();
                    let data = self.plat.data_dir.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::compartir::sacar_audios(&cola, &data));
                    });
                    self.msg = format!("Abriendo «{}» y sacando su audio…", p.name);
                    self.abriendo = Some((rx, p, path));
                }
                None => self.poner_abierto(p, path, None),
            },
            _ => self.msg = "Ese archivo no es un proyecto de NoName Studio.".into(),
        }
    }
    /// Pone el proyecto recién abierto. `traidos`: resultado de sacar el audio que traía.
    fn poner_abierto(&mut self, p: Project, path: PathBuf, traidos: Option<Result<usize, String>>) {
        // otro archivo: el historial del proyecto anterior no se puede deshacer sobre este
        // (si no, Guardar escribiría el proyecto viejo encima del archivo recién abierto)
        self.hist.clear();
        self.ultima_toma = None;
        self.p = p;
        self.fix_selection();
        self.send();
        self.reload_takes();
        self.plugins_reload_all();
        self.proj_path = Some(path);
        self.cambios = false;
        let faltan = crate::compartir::reunir(&self.p, &self.plat.data_dir).faltan;
        self.msg = match traidos {
            Some(Err(e)) => format!("Proyecto «{}» abierto, pero no se pudo sacar su audio: {e}", self.p.name),
            _ if !faltan.is_empty() => format!(
                "Proyecto «{}» abierto, pero faltan {} audio(s) (por ejemplo «{}»). Si viene de otro equipo, allá usa Exportar › «Proyecto completo (.nns)» y manda ese archivo.",
                self.p.name,
                faltan.len(),
                faltan[0]
            ),
            Some(Ok(n)) if n > 0 => format!("Proyecto «{}» abierto con su audio ({n} archivo(s)).", self.p.name),
            _ => format!("Proyecto «{}» abierto.", self.p.name),
        };
    }
    fn start_export(&mut self, fmt: Format) {
        let p = self.p.clone();
        self.start_export_de(fmt, p);
    }
    /// Exporta solo una pista de la playlist (con sus efectos) como WAV.
    pub(super) fn exportar_pista(&mut self, t: u32) {
        let mut p = self.p.clone();
        for i in 0..p.tracks.len() {
            let x = p.pista_mut(i);
            x.solo = i == t as usize;
            if i == t as usize {
                x.mute = false;
            }
        }
        for g in p.grupos.iter_mut() {
            g.solo = false;
            g.mute = false;
        }
        let nombre = p.tracks.get(t as usize).cloned().unwrap_or_default();
        p.name = format!("{} - {}", p.name, nombre);
        self.start_export_de(Format::Wav, p);
        self.msg = format!("Exportando la pista «{nombre}»…");
    }
    fn start_export_de(&mut self, fmt: Format, p: Project) {
        if self.job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let progress = Arc::new(AtomicU32::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        self.plugins_store_state();
        let mut bank = self.bank();
        crate::media::ensure(&self.p, &self.plat.data_dir, &mut bank.files);
        let mut setup = self.export_setup();
        let dir = self.plat.audio_dir.clone().unwrap_or_else(|| self.plat.export_dir.clone());
        let (dir, pr, ca) = (dir, progress.clone(), cancel.clone());
        let opts = export::Opts { sr: self.settings.sr_export, kbps: self.settings.mp3_kbps, bits: self.settings.wav_bits, norm: self.settings.normalizar };
        std::thread::spawn(move || {
            let _ = tx.send(export::export_full(&p, &bank, &dir, fmt, &opts, &pr, &ca, &mut setup));
        });
        self.msg = if fmt == Format::Stems { format!("Renderizando stems ({} pistas)…", self.p.tracks.len()) } else { format!("Renderizando canción ({} compases)…", self.p.song_bars()) };
        self.job = Some(ExportJob { progress, cancel, rx, fmt, started: Instant::now() });
    }
    fn poll_export(&mut self) {
        let Some(j) = &self.job else { return };
        match j.rx.try_recv() {
            Ok(r) => {
                let secs = j.started.elapsed().as_secs_f32();
                let fmt = j.fmt;
                if let Ok(d) = &r {
                    // también con stems: ahí la ruta es la carpeta con los archivos
                    self.exportado = Some((d.path.clone(), Instant::now()));
                    self.exportado_cierre = None;
                    // Android: que aparezca ya en la música del teléfono
                    #[cfg(target_os = "android")]
                    {
                        if fmt == Format::Stems {
                            if let Ok(it) = std::fs::read_dir(&d.path) {
                                for e in it.flatten() {
                                    audio::avisar_archivo_nuevo(&e.path());
                                }
                            }
                        } else {
                            audio::avisar_archivo_nuevo(&d.path);
                        }
                    }
                }
                // la tarjeta de carga termina con el visto (o la cruz); si se canceló, se va
                let fin = match &r {
                    Ok(d) => Some((true, d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())),
                    Err(e) if e.contains("cancelada") => None,
                    Err(e) => Some((false, e.clone())),
                };
                match fin {
                    Some((ok, detalle)) => self.carga_terminada("", ok, detalle),
                    None => self.carga = None,
                }
                let movil = self.plat.mobile;
                self.msg = match r {
                    Ok(d) if fmt == Format::Stems => format!("Stems exportados: {} pistas en {} · {:.1} s", d.files, d.path.display(), secs),
                    Ok(d) if movil => format!("Canción guardada en Música/NoName Studio: {} · {:.1} LUFS", d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), d.lufs),
                    Ok(d) => format!("Exportado: {} · {:.1} s · {:.1} LUFS · pico {:.1} dBFS · {:.1} s", d.path.display(), d.secs, d.lufs, d.peak_db, secs),
                    Err(e) => format!("Error al exportar: {e}"),
                };
                if let Some(t) = &mut self.autotest {
                    t.log.push(self.msg.clone());
                }
                self.job = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(_) => {
                self.msg = "La exportación terminó sin respuesta.".into();
                self.job = None;
            }
        }
    }

    // ---------- teclado ----------
    /// Atajos de teclado (se cambian en Ajustes > Teclas).
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.tecla_captura.is_some() {
            // se está eligiendo una tecla nueva en Ajustes: nada más reacciona
            return;
        }
        let typing = ctx.memory(|m| m.focused().is_some());
        // con los Pads a la vista, las teclas de los pads son de los pads (no disparan otra acción)
        let pads_visibles = self.view == View::Pads && (self.ver_vista || self.plat.mobile || ctx.content_rect().width() < 900.0);
        let tecla_de_pad = |this: &Self, id: &str| {
            pads_visibles && this.atajo(id).is_some_and(|a| teclas::PADS_IDS.iter().any(|p| this.atajo(p) == Some(a)))
        };
        let t = |this: &Self, id: &str| this.tecla(ctx, id) && !tecla_de_pad(this, id);
        // F5: entrar o salir de MixEngine; adentro, sus teclas reemplazan a las del estudio
        if self.tecla(ctx, "mixengine") {
            self.alternar_mix();
        }
        // F6 y F7: Laboratorio de sonido y Video para redes (pantalla entera, como MixEngine)
        if self.tecla(ctx, "laboratorio") {
            self.alternar_lab();
        }
        if self.tecla(ctx, "video") {
            self.alternar_video();
        }
        if self.lab.abierto || self.video.abierto {
            for (id, v) in [("rack", View::Rack), ("roll", View::Roll), ("mixer", View::Mixer), ("pads", View::Pads)] {
                if self.tecla(ctx, id) {
                    if self.lab.abierto {
                        self.alternar_lab();
                    }
                    if self.video.abierto {
                        self.alternar_video();
                    }
                    self.ver_vista = false;
                    self.alternar_vista(v);
                    return;
                }
            }
            if self.lab.abierto {
                self.lab_teclas(ctx);
            }
            return;
        }
        if self.mix.abierto {
            // F1…F4 salen de MixEngine y abren esa ventana del estudio
            for (id, v) in [("rack", View::Rack), ("roll", View::Roll), ("mixer", View::Mixer), ("pads", View::Pads)] {
                if self.tecla(ctx, id) {
                    self.alternar_mix();
                    self.ver_vista = false;
                    self.alternar_vista(v);
                    return;
                }
            }
            self.mix_teclas(ctx);
            return;
        }
        // las ventanas (F1…) andan aunque estés escribiendo
        for (id, v) in [("rack", View::Rack), ("roll", View::Roll), ("mixer", View::Mixer), ("pads", View::Pads)] {
            if t(self, id) {
                self.alternar_vista(v);
            }
        }
        if typing {
            self.mano = None;
            return;
        }
        // borrar, copiar, pegar… sobre la pista o el clip elegido
        self.atajos_playlist(ctx);
        // Espacio: tocar y soltar = play/pausa; mantener y arrastrar en la playlist = mover la vista.
        // Si play y «mover la vista» tienen la misma tecla, el play se decide al soltar.
        let (play, mano) = (self.atajo("play"), self.atajo("mano"));
        let comparten = play.is_some() && play.map(|a| a.key) == mano.map(|a| a.key);
        if let Some(m) = mano {
            if ctx.input(|i| m.apretado(i)) {
                self.mano = Some(false);
            }
        }
        if comparten {
            let p = play.unwrap();
            if self.mano.is_some() && ctx.input(|i| p.soltado(i)) {
                if self.mano == Some(false) && !tecla_de_pad(self, "play") {
                    self.toggle_play();
                }
                self.mano = None;
            }
        } else {
            if t(self, "play") {
                self.toggle_play();
            }
            if let Some(m) = mano {
                if ctx.input(|i| m.soltado(i)) {
                    self.mano = None;
                }
            }
        }
        // en el Piano Roll con el piano activo, «Mantener» gana a «Detener» si comparten tecla
        let piano_activo = self.view == View::Roll && !self.plat.mobile && (self.settings.teclado_pc || self.settings.piano_horizontal);
        if piano_activo && t(self, "mantener") {
            let m = self.teclado_pc.mantener;
            self.piano_mantener(!m);
        } else if t(self, "detener") {
            self.detener_al_inicio();
        }
        if t(self, "grabar") {
            if self.rec_track.is_some() { self.rec_track_stop() } else { self.rec_track_start() }
        }
        if t(self, "pat_song") {
            self.set_song_mode(!self.song_mode);
        }
        if t(self, "metronomo") {
            self.metro = !self.metro;
            self.cmd(Cmd::Metronome(self.metro));
        }
        if t(self, "bucle") {
            self.snap();
            self.p.loop_on = !self.p.loop_on;
            self.cambios = true;
            self.send();
            self.msg = if self.p.loop_on { "Bucle encendido.".into() } else { "Bucle apagado.".into() };
        }
        if t(self, "inicio") {
            self.play_from = 0;
            if self.playing() {
                self.play(0);
            }
            // la vista no salta: acompaña al cabezal mientras vuelve animado al inicio
        }
        if t(self, "guardar") {
            self.save_project();
        }
        if t(self, "guardar_como") {
            self.guardar(true);
        }
        if t(self, "abrir") {
            self.pedir(Pend::Abrir);
        }
        if t(self, "nuevo") {
            self.pedir(Pend::Nuevo(usize::MAX));
        }
        if t(self, "deshacer") {
            self.undo();
        }
        if t(self, "exportar_mp3") {
            self.start_export(Format::Mp3);
        }
        if t(self, "exportar_wav") {
            self.start_export(Format::Wav);
        }
        if t(self, "microfono") {
            self.mic_panel = !self.mic_panel;
        }
        if t(self, "letras") {
            self.letras_panel = !self.letras_panel;
        }
        if t(self, "ajustes") {
            self.alternar_win(Win::Settings);
        }
        if t(self, "acercar") {
            self.pl_bw = (self.pl_bw * 1.25).min(240.0);
        }
        if t(self, "alejar") {
            self.pl_bw = (self.pl_bw / 1.25).max(16.0);
        }
    }

    // ---------- barra superior ----------
    fn top_bar(&mut self, ui: &mut Ui, compact: bool) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = if compact { 6.0 } else { 8.0 };
            let ancho = ui.available_width();
            // la derecha tiene su lugar fijo; la izquierda usa lo que queda y nunca se monta encima
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.barra_der(ui, !compact && ancho > 1750.0, compact);
                ui.add_space(if compact { 6.0 } else { 14.0 });
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let caja = ui.max_rect();
                    ui.set_clip_rect(caja.intersect(ui.clip_rect()));
                    if compact {
                        // en el teléfono todo en una fila: se desliza con el dedo si no entra
                        egui::ScrollArea::horizontal()
                            .id_salt("barra_izq")
                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| self.barra_izq(ui, true, 0.0));
                            });
                    } else {
                        self.barra_izq(ui, false, ancho);
                    }
                });
            });
        });
    }

    /// Barra de arriba, izquierda: logo, transporte, micrófono, letras, PAT/SONG, tempo, swing y nombre.
    fn barra_izq(&mut self, ui: &mut Ui, compact: bool, ancho: f32) {
        // lugar que de verdad queda para esta parte (lo de la derecha ya está puesto)
        let _ = ancho;
        let libre = if compact { 0.0 } else { ui.available_width() };
        // lo básico (transporte, tempo, swing y nombre) ocupa unos 1040 px; el título y los rótulos solo si caben
        let extra = libre - 1040.0;
        // el nombre de la app siempre se ve en la PC (en el teléfono, solo el logo)
        let con_titulo = !compact && libre > 1080.0;
        let con_rotulos = !compact && extra > 235.0;
        if let Some(t) = &self.logo {
            // tocar el logo abre «Acerca de»
            let r = ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::splat(30.0)).sense(Sense::click())).on_hover_text(concat!("NoName Studio ", env!("CARGO_PKG_VERSION"), " · Acerca de"));
            if r.clicked() {
                self.alternar_win(Win::AcercaDe);
            }
        }
        // en el teléfono el nombre del proyecto va al principio, siempre a la vista
        if compact {
            self.campo_nombre(ui, 120.0);
        }
        if con_titulo {
            ui.label(RichText::new("NoName Studio").strong().size(15.0).color(Color32::WHITE));
        }
        ui.add_space(6.0);
        let playing = self.playing();
        let r = icon_button(ui, if playing { Ic::Pause } else { Ic::Play }, Vec2::new(40.0, 28.0), false, if playing { Some(ACCENT) } else { None });
        if playing {
            let k = (ui.input(|i| i.time) as f32 * 3.0).sin() * 0.5 + 0.5;
            ui.painter().rect_stroke(r.rect.expand(2.0 + 2.0 * k), 11, Stroke::new(1.5, ACCENT.gamma_multiply(0.25 + 0.35 * (1.0 - k))), StrokeKind::Outside);
        }
        self.tut_mark("play", r.rect);
        if r.on_hover_text("Reproducir / pausar (Espacio)").clicked() {
            self.toggle_play();
        }
        if icon_button(ui, Ic::Stop, Vec2::new(40.0, 28.0), false, None).on_hover_text("Detener y volver al principio").clicked() {
            self.detener_al_inicio();
        }
        let recording = self.rec_track.is_some() || self.rec.is_some();
        if icon_button(ui, Ic::Rec, Vec2::new(36.0, 28.0), recording, if recording { Some(RED) } else { None }).on_hover_text("Grabar audio en la pista seleccionada (Ctrl+R). Con Bucle: una toma por vuelta. Con Punch: solo la región.").clicked() {
            if self.rec_track.is_some() {
                self.rec_track_stop();
            } else if self.rec.is_some() {
                self.rec_stop();
            } else {
                self.rec_track_start();
            }
        }
        self.rec_indicator(ui);
        self.micro_boton(ui);
        let r = ui.add(egui::Button::selectable(self.letras_panel, RichText::new("Letras").size(12.5)).min_size(Vec2::new(0.0, 28.0)));
        if self.letra_nueva && !self.letras_panel {
            self.letra_nueva_brillo(ui, r.rect);
        }
        if r.on_hover_text(if self.letra_nueva { "Ya está la letra de tu canción: ábrela aquí" } else { "Escribe la letra y notas de la canción (se guardan en el proyecto)" }).clicked() {
            self.letras_panel = !self.letras_panel;
        }
        if ui.add(egui::Button::selectable(!self.song_mode, "PAT").min_size(Vec2::new(44.0, 28.0))).on_hover_text("Patrón en bucle").clicked() {
            self.set_song_mode(false);
        }
        let r = ui.add(egui::Button::selectable(self.song_mode, "SONG").min_size(Vec2::new(50.0, 28.0)));
        self.tut_mark("song", r.rect);
        if r.on_hover_text("Canción completa (playlist)").clicked() {
            self.set_song_mode(true);
        }
        // metrónomo: el botón lo prende y apaga; la flechita abre sus ajustes
        ui.spacing_mut().item_spacing.x = 0.0;
        let rm = icon_button(ui, Ic::Metro, Vec2::new(34.0, 28.0), self.metro, None).on_hover_text("Metrónomo (M)");
        if rm.clicked() {
            self.metro = !self.metro;
            self.cmd(Cmd::Metronome(self.metro));
        }
        let (rr, rf) = ui.allocate_exact_size(Vec2::new(20.0, 28.0), Sense::click());
        let abierto = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&rf));
        let cf = if rf.hovered() || abierto { Color32::WHITE } else { DIM };
        let c = rr.center();
        let (a1, a2) = if abierto { (-3.0, 2.0) } else { (2.0, -3.0) };
        ui.painter().add(egui::Shape::line(vec![c + Vec2::new(-4.5, -a1 - 0.5), c + Vec2::new(0.0, -a2 - 0.5), c + Vec2::new(4.5, -a1 - 0.5)], Stroke::new(1.6, cf)));
        let rf = rf.on_hover_text("Ajustes del metrónomo");
        ui.spacing_mut().item_spacing.x = 6.0;
        egui::Popup::menu(&rf).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| self.menu_metronomo(ui));
        if rm.secondary_clicked() || rm.long_touched() {
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&rf));
        }
        // LCD
        // parado, marca donde arrancará el play (en pausa, donde quedó)
        let pos = if playing { self.status.pos().max(0.0) } else if self.song_mode { self.play_from as f64 } else { self.pausa.unwrap_or(0) as f64 };
        let lcd = if self.settings.reloj_compases {
            let s = pos as u64;
            let (cb, tb) = (spb() as u64, spt() as u64);
            format!("{:03}:{}:{:02}", s / cb + 1, (s % cb) / tb + 1, s % tb + 1)
        } else {
            // minutos, segundos y décimas: 02:15.4
            let d = (pos * self.p.step_secs() * 10.0) as u64;
            format!("{:02}:{:02}.{}", d / 600, d / 10 % 60, d % 10)
        };
        let r = Frame::new()
            .fill(Color32::from_gray(12))
            .corner_radius(5)
            .inner_margin(Margin::symmetric(10, 4))
            .show(ui, |ui| {
                // ancho fijo: al cambiar de modo la barra no salta
                ui.add_sized([82.0, 20.0], egui::Label::new(RichText::new(lcd).monospace().size(16.0).color(ACCENT2)).selectable(false));
            })
            .response
            .interact(Sense::click());
        if r.hovered() {
            ui.painter().rect_stroke(r.rect, 5, Stroke::new(1.0, ACCENT2.gamma_multiply(0.4)), StrokeKind::Inside);
        }
        let r = r.on_hover_text("Tócalo para ver el tiempo en minutos y segundos o en compases y tiempos");
        egui::Popup::menu(&r).show(|ui| {
            let mut cambio = None;
            if ui.selectable_label(!self.settings.reloj_compases, "Minutos y segundos").clicked() {
                cambio = Some(false);
            }
            if ui.selectable_label(self.settings.reloj_compases, "Compases y tiempos").clicked() {
                cambio = Some(true);
            }
            if let Some(c) = cambio {
                self.settings.reloj_compases = c;
                self.save_settings();
                ui.close();
            }
        });
        if con_rotulos {
            ui.label(RichText::new("TEMPO").small().color(DIM));
        }
        let mut bpm = self.p.bpm;
        let r = ui.add(egui::DragValue::new(&mut bpm).range(50.0..=200.0).speed(0.25).fixed_decimals(0).suffix(" bpm"));
        self.track(&r);
        if r.changed() {
            self.p.bpm = bpm.round();
            self.send();
        }
        // compás (4/4, 3/4, 6/8…)
        let mut nuevo = None;
        egui::ComboBox::from_id_salt("compas").width(46.0).selected_text(self.p.compas_txt()).show_ui(ui, |ui| {
            for (n, d) in COMPASES {
                let txt = format!("{n}/{d}");
                let ayuda = match (n, d) {
                    (4, 4) => "El de casi todo: pop, trap, reggaetón, house",
                    (3, 4) => "Vals, baladas lentas",
                    (2, 4) => "Marchas, cumbia, polka",
                    (5, 4) => "Rock progresivo, jazz",
                    (6, 8) => "Baladas con balanceo, bachata lenta, rock lento",
                    (7, 8) => "Ritmos de los Balcanes, rock raro",
                    (9, 8) => "Danzas con tres grupos de tres",
                    _ => "Blues lento con tresillos (shuffle)",
                };
                if ui.selectable_label(self.p.compas == (n, d), txt).on_hover_text(ayuda).clicked() {
                    nuevo = Some((n, d));
                }
            }
        })
        .response
        .on_hover_text("Compás: cuántos tiempos tiene cada compás");
        if let Some((n, d)) = nuevo.filter(|c| *c != self.p.compas) {
            self.snap();
            let viejo = spb();
            self.p.cambiar_compas(n, d);
            if self.snap_steps == viejo {
                self.snap_steps = spb();
            }
            self.send();
            self.msg = format!("Compás {n}/{d}");
        }
        if con_rotulos {
            ui.label(RichText::new("SWING").small().color(DIM));
        }
        let mut sw = self.p.swing;
        // con poco lugar (p. ej. con la campana de actualizaciones) el deslizador se achica
        ui.spacing_mut().slider_width = if !compact && libre < 1060.0 { 40.0 } else { 64.0 };
        let r = ui.add(egui::Slider::new(&mut sw, 0.0..=0.5).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))).on_hover_text("Swing: atrasa un poco los golpes pares para que suene con más groove");
        self.track(&r);
        if r.changed() {
            self.p.swing = sw;
            self.send();
        }
        if ui.add(egui::Button::selectable(self.p.swing8, if self.p.swing8 { "1/8" } else { "1/16" }).min_size(Vec2::new(34.0, 22.0))).on_hover_text("Swing sobre semicorcheas (1/16) o corcheas (1/8)").clicked() {
            self.snap();
            self.p.swing8 = !self.p.swing8;
            self.send();
        }
        if !compact {
            let w = (ui.available_width() - 6.0).min(200.0);
            if w >= 60.0 {
                self.campo_nombre(ui, w);
            }
        }
    }

    /// Cuadro con el nombre del proyecto.
    fn campo_nombre(&mut self, ui: &mut Ui, ancho: f32) {
        let mut name = self.p.name.clone();
        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(ancho).hint_text("Nombre del proyecto"));
        if r.changed() {
            if r.gained_focus() || !self.hist.last().is_some_and(|h| h.name != self.p.name) {
                self.snap();
            }
            self.p.name = name;
            self.send();
        }
    }

    /// Barra de arriba, derecha (de derecha a izquierda): Exportar, sonoridad, CPU, ajustes, Archivo y deshacer.
    /// Menú del metrónomo (flechita junto a su botón): tempo con «Tocar», sonido, volumen y precuenta.
    fn menu_metronomo(&mut self, ui: &mut Ui) {
        ui.set_width(270.0);
        let mut guardar = false;
        let titulo = |ui: &mut Ui, t: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(t).strong().size(15.0));
            ui.add_space(2.0);
        };
        // ---------- tempo
        titulo(ui, "Tempo");
        Frame::new().fill(PANEL2).corner_radius(10).inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let ancho = ui.available_width();
                let lado = Vec2::new(44.0, 44.0);
                if ui.add(egui::Button::new(RichText::new("−").size(18.0)).frame(false).min_size(lado)).clicked() {
                    self.snap();
                    self.p.bpm = (self.p.bpm.round() - 1.0).max(50.0);
                    self.send();
                }
                // centro: el número y «Tocar» (toca al ritmo para sacar el tempo)
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ancho - lado.x * 2.0 - 16.0, 44.0), Sense::click());
                let t = ui.input(|i| i.time);
                if resp.clicked() {
                    if self.toques.last().is_some_and(|u| t - u > 2.0) {
                        self.toques.clear();
                    }
                    self.toques.push(t);
                    if self.toques.len() > 6 {
                        self.toques.remove(0);
                    }
                    if self.toques.len() >= 3 {
                        let n = self.toques.len();
                        let prom = (self.toques[n - 1] - self.toques[0]) / (n - 1) as f64;
                        let bpm = (60.0 / prom).round().clamp(50.0, 200.0) as f32;
                        if bpm != self.p.bpm {
                            self.p.bpm = bpm;
                            self.cambios = true;
                            self.send();
                        }
                    }
                }
                let brillo = ui.ctx().animate_bool_with_time(resp.id.with("toque"), resp.is_pointer_button_down_on(), 0.1);
                let p = ui.painter();
                if resp.hovered() || brillo > 0.0 {
                    p.rect_filled(r, 8, Color32::from_white_alpha((10.0 + 30.0 * brillo) as u8));
                }
                p.text(r.center() - Vec2::new(0.0, 7.0), Align2::CENTER_CENTER, format!("{:.0}", self.p.bpm), FontId::proportional(20.0), Color32::WHITE);
                let pista = if self.toques.len() == 1 || self.toques.len() == 2 { "sigue tocando…" } else { "Tocar" };
                p.text(r.center() + Vec2::new(0.0, 13.0), Align2::CENTER_CENTER, pista, FontId::proportional(11.0), DIM);
                resp.on_hover_text("Toca aquí al ritmo de la canción (3 veces o más) y el tempo se ajusta solo");
                if ui.add(egui::Button::new(RichText::new("+").size(18.0)).frame(false).min_size(lado)).clicked() {
                    self.snap();
                    self.p.bpm = (self.p.bpm.round() + 1.0).min(200.0);
                    self.send();
                }
            });
        });
        // ---------- sonido
        titulo(ui, "Sonido del metrónomo");
        ui.horizontal(|ui| {
            const SONIDOS: [&str; 4] = ["Clásico", "Madera", "Electrónico", "Suave"];
            let actual = SONIDOS[(self.settings.metro_sonido as usize).min(3)];
            egui::ComboBox::from_id_salt("metro_sonido").width(200.0).selected_text(actual).show_ui(ui, |ui| {
                for (k, n) in SONIDOS.iter().enumerate() {
                    if ui.selectable_label(self.settings.metro_sonido as usize == k, *n).clicked() {
                        self.settings.metro_sonido = k as u8;
                        self.status.metro_sonido.store(k as u32, Ordering::Relaxed);
                        self.cmd(Cmd::ClicPrueba);
                        guardar = true;
                    }
                }
            });
            if icon_button(ui, Ic::Play, Vec2::new(30.0, 30.0), false, None).on_hover_text("Escuchar").clicked() {
                self.cmd(Cmd::ClicPrueba);
            }
        });
        // ---------- volumen (en dB)
        titulo(ui, "Volumen del metrónomo");
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 170.0;
            let mut v = self.settings.metro_vol;
            let r = ui.add(egui::Slider::new(&mut v, 0.0..=1.5).show_value(false));
            // doble clic: vuelve a 0 dB
            if r.double_clicked() {
                v = 1.0;
            }
            if v != self.settings.metro_vol {
                self.settings.metro_vol = v;
                guardar = true;
            }
            if r.drag_stopped() {
                self.cmd(Cmd::ClicPrueba);
            }
            let db = 20.0 * self.settings.metro_vol.max(1e-4).log10();
            ui.label(RichText::new(if self.settings.metro_vol < 0.01 { "−∞".to_string() } else { format!("{db:+.1} dB") }).monospace().small());
        });
        // ---------- precuenta
        titulo(ui, "Precuenta al grabar");
        Frame::new().fill(PANEL2).corner_radius(99).inner_margin(Margin::same(3)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let w = (ui.available_width() - 6.0) / 3.0;
                for (k, n) in ["No", "1 compás", "2 compases"].iter().enumerate() {
                    let sel = self.settings.precuenta as usize == k;
                    let b = egui::Button::new(RichText::new(*n).color(if sel { Color32::from_gray(15) } else { DIM }))
                        .fill(if sel { ACCENT } else { Color32::TRANSPARENT })
                        .corner_radius(99)
                        .min_size(Vec2::new(w, 30.0));
                    if ui.add(b).clicked() {
                        self.settings.precuenta = k as u8;
                        guardar = true;
                    }
                }
            });
        });
        ui.add_space(6.0);
        titulo(ui, "Empezar antes de grabar");
        Frame::new().fill(PANEL2).corner_radius(99).inner_margin(Margin::same(3)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let w = (ui.available_width() - 9.0) / 4.0;
                for (v, n) in [(0u8, "No"), (2, "2 s"), (4, "4 s"), (8, "8 s")] {
                    let sel = self.settings.preroll == v;
                    let b = egui::Button::new(RichText::new(n).color(if sel { Color32::from_gray(15) } else { DIM }))
                        .fill(if sel { ACCENT } else { Color32::TRANSPARENT })
                        .corner_radius(99)
                        .min_size(Vec2::new(w, 30.0));
                    if ui.add(b).on_hover_text("La canción suena desde un poco antes del cabezal para que entres a tiempo; la toma empieza justo en el cabezal. Con esto no hace falta la precuenta.").clicked() {
                        self.settings.preroll = v;
                        guardar = true;
                    }
                }
            });
        });
        // ---------- más
        ui.add_space(6.0);
        ui.collapsing("Más opciones", |ui| {
            ui.horizontal(|ui| {
                for (k, n) in ["Negras", "Corcheas"].iter().enumerate() {
                    if ui.add(egui::Button::selectable(self.settings.metro_sub as usize == k, *n)).clicked() {
                        self.settings.metro_sub = k as u8;
                        guardar = true;
                    }
                }
            });
            guardar |= ui.checkbox(&mut self.settings.metro_acento, "Primer tiempo más fuerte").changed();
            guardar |= ui.checkbox(&mut self.settings.metro_grabar, "Prender al grabar").changed();
        });
        if guardar {
            self.save_settings();
        }
    }

    fn barra_der(&mut self, ui: &mut Ui, holgado: bool, compact: bool) {
        let tam = if compact { Vec2::new(96.0, 32.0) } else if holgado { Vec2::new(124.0, 34.0) } else { Vec2::new(106.0, 34.0) };
        // exportando (o recién terminado): la animación va ahí mismo, en el botón
        match self.boton_carga(ui, tam) {
            Some(r) => self.tut_mark("export", r.rect),
            None => {
                // botón de metal líquido; el clic abre las opciones de exportar
                let r = boton_metal(ui, "Exportar", if compact { Vec2::new(96.0, 32.0) } else if holgado { Vec2::new(124.0, 34.0) } else { Vec2::new(106.0, 34.0) });
                if egui::Popup::menu(&r).show(|ui| desplazable(ui, |ui| self.export_menu(ui))).is_some() {
                    // el tutorial pide abrir este menú
                    self.tut_export = true;
                }
                self.tut_mark("export", r.rect);
            }
        }
        // en el teléfono la sonoridad y el mastering están en el menú Archivo
        self.pildora_master(ui, compact);
        // en pantallas angostas el medidor se esconde (la sonoridad sigue en Archivo) para que entren
        // el tempo, el compás y el swing
        if !compact && holgado {
            let lufs = self.lufs_text();
            if ui.add(egui::Button::new(RichText::new(lufs).monospace().size(12.0).color(ACCENT2)).min_size(Vec2::new(84.0, 28.0))).on_hover_text("Sonoridad (corto plazo). Clic: NN Master y mastering con un clic").clicked() {
                self.alternar_win(Win::Master);
            }
        }
        // actualizaciones manuales: campana (con bolita si hay una versión nueva)
        if self.settings.act_manual {
            self.campana(ui);
        }
        if icon_button(ui, Ic::Gear, Vec2::new(34.0, 28.0), false, None).on_hover_text("Configuración").clicked() {
            self.alternar_win(Win::Settings);
        }
        ui.menu_button("Archivo", |ui| desplazable(ui, |ui| {
            if ui.button("Nuevo proyecto").clicked() {
                ui.close();
                self.pedir(Pend::Nuevo(usize::MAX));
            }
            if ui.button("Abrir proyecto…").clicked() {
                ui.close();
                self.pedir(Pend::Abrir);
            }
            if ui.button("Guardar  (Ctrl+S)").clicked() {
                ui.close();
                self.guardar(false);
            }
            if ui.button("Guardar como…").clicked() {
                ui.close();
                self.guardar(true);
            }
            if ui.button("Acerca de NoName Studio").clicked() {
                ui.close();
                self.open_win(Win::AcercaDe);
            }
            if ui.button("Novedades de esta versión").clicked() {
                ui.close();
                self.open_win(Win::Novedades);
            }
            if ui.button("Buscar actualización…").on_hover_text("Mira en GitHub si hay una versión nueva de NoName Studio y la instala").clicked() {
                ui.close();
                self.buscar_actualizacion(true);
            }
            ui.separator();
            if ui.add_enabled(self.job.is_none(), egui::Button::new(format!("Exportar WAV ({} bits)", self.settings.wav_bits))).clicked() {
                ui.close();
                self.start_export(Format::Wav);
            }
            if ui.button("Sonoridad y mastering…").clicked() {
                ui.close();
                self.open_win(Win::Master);
            }
            if ui.button("Cargar beat de ejemplo").clicked() {
                ui.close();
                self.snap();
                self.p = Project::demo();
                self.fix_selection();
                self.send();
                self.reload_takes();
                self.plugins_reload_all();
                self.msg = "Beat de ejemplo cargado (Deshacer para volver).".into();
            }
            self.file_menu_extra(ui);
            if compact || !holgado {
                ui.menu_button("Herramientas", |ui| self.menu_herramientas(ui));
            }
            ui.separator();
            ui.label(RichText::new(format!("Exporta en: {}", self.plat.export_dir.display())).small().color(DIM));
        }));
        if !compact && holgado {
            ui.menu_button("Herramientas", |ui| desplazable(ui, |ui| self.menu_herramientas(ui)));
        }
        if icon_button(ui, Ic::Undo, Vec2::new(36.0, 28.0), false, None).on_hover_text("Deshacer (Ctrl+Z)").clicked() {
            self.undo();
        }
    }

    /// Aviso al terminar de exportar: el nombre de la canción y «Compartir» (teléfono) o
    /// «Abrir carpeta» (PC). Se va solo a los 15 s.
    fn aviso_exportado(&mut self, ctx: &egui::Context) {
        let Some((ruta, cuando)) = self.exportado.clone() else { return };
        // entra subiendo 12 px con fundido (220 ms) y sale por el mismo borde (160 ms),
        // a los 15 s o al tocar un botón
        const ENTRA: f32 = 0.22;
        const SALE: f32 = 0.16;
        let edad = cuando.elapsed().as_secs_f32();
        if edad > 15.0 && self.exportado_cierre.is_none() {
            self.exportado_cierre = Some(Instant::now());
        }
        let sale = self.exportado_cierre.map(|c| (c.elapsed().as_secs_f32() / SALE).clamp(0.0, 1.0)).unwrap_or(0.0);
        if sale >= 1.0 {
            self.exportado = None;
            self.exportado_cierre = None;
            return;
        }
        let entra = movimiento::salida(edad / ENTRA);
        let sale_k = sale * sale;
        if entra < 1.0 || sale > 0.0 {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        let pantalla = ctx.content_rect();
        let movil = self.plat.mobile;
        let alto = if movil { 40.0 } else { 28.0 };
        let mut cerrar = false;
        let baja = (1.0 - entra) * 12.0 + sale_k * 12.0;
        egui::Area::new(egui::Id::new("aviso_exportado"))
            .order(egui::Order::Foreground)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(pantalla.center().x, pantalla.bottom() - if movil { 70.0 } else { 60.0 } + baja))
            .interactable(sale == 0.0)
            .show(ctx, |ui| {
                ui.multiply_opacity(entra * (1.0 - sale_k));
                Frame::new()
                    .fill(Color32::from_gray(24))
                    .stroke(Stroke::new(1.0, ACCENT))
                    .corner_radius(14)
                    .inner_margin(Margin::symmetric(14, 10))
                    .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(160) })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            ui.vertical(|ui| {
                                ui.label(RichText::new(if ruta.is_dir() { "Stems exportados" } else { "Canción exportada" }).strong().color(ACCENT2));
                                ui.label(RichText::new(nombre).small());
                            });
                            ui.add_space(10.0);
                            #[cfg(target_os = "android")]
                            if ui.add(egui::Button::new(RichText::new("Compartir").strong().color(Color32::from_gray(15))).fill(ACCENT).min_size(Vec2::new(110.0, alto))).clicked() {
                                audio::compartir_archivo(&ruta);
                                cerrar = true;
                            }
                            #[cfg(windows)]
                            if ui.add(egui::Button::new("Abrir carpeta").min_size(Vec2::new(110.0, alto))).clicked() {
                                abrir_en_explorador(&ruta);
                                cerrar = true;
                            }
                            if ui.add(egui::Button::new(RichText::new("Cerrar").small()).frame(false).min_size(Vec2::new(alto, alto))).clicked() {
                                cerrar = true;
                            }
                        });
                    });
            });
        if cerrar && self.exportado_cierre.is_none() {
            self.exportado_cierre = Some(Instant::now());
        }
    }

    /// Opciones del botón «Exportar».
    fn export_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(290.0);
        ui.set_max_width(290.0);
        let mut opcion = |ui: &mut Ui, titulo: &str, detalle: &str| -> bool {
            let r = ui.add(egui::Button::new(RichText::new(titulo).strong()).min_size(Vec2::new(ui.available_width(), 26.0)));
            ui.label(RichText::new(detalle).small().color(DIM));
            ui.add_space(4.0);
            r.clicked()
        };
        ui.label(RichText::new("GUARDAR LA CANCIÓN").small().color(DIM));
        let mp3 = format!("Archivo liviano para compartir o subir ({} kbps).", self.settings.mp3_kbps);
        if opcion(ui, "Canción en MP3", &mp3) {
            ui.close();
            self.start_export(Format::Mp3);
        }
        if opcion(ui, "Canción en WAV", "Calidad completa, sin compresión.") {
            ui.close();
            self.start_export(Format::Wav);
        }
        if opcion(ui, "Descargar stems", "Un WAV por cada pista de la playlist (con sus efectos), en una carpeta. Para mezclar en otro programa.") {
            ui.close();
            self.start_export(Format::Stems);
        }
        if opcion(ui, "Patrón actual en MIDI", "Solo las notas, para usarlas en otro programa.") {
            ui.close();
            self.export_midi();
        }
        ui.add_space(2.0);
        ui.label(RichText::new("GUARDAR EL PROYECTO").small().color(DIM));
        if opcion(
            ui,
            "Proyecto completo (.nns)",
            "El proyecto con todo su audio adentro. Se abre con doble clic, en la PC o en el teléfono, y suena igual.",
        ) {
            ui.close();
            self.compartir_proyecto();
        }
        ui.separator();
        if opcion(ui, "Masterizar antes de exportar…", "Deja la canción al volumen de las plataformas.") {
            ui.close();
            self.open_win(Win::Master);
        }
        let dir_canciones = self.plat.audio_dir.clone().unwrap_or_else(|| self.plat.export_dir.clone());
        let carpeta = dir_canciones.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let carpeta = if carpeta.eq_ignore_ascii_case("Desktop") { "tu Escritorio".to_string() } else if carpeta.eq_ignore_ascii_case("Music") { "tu carpeta Música".to_string() } else { format!("la carpeta «{carpeta}»") };
        let carpeta = if self.plat.mobile && dir_canciones.ends_with("Music/NoName Studio") { "Música › NoName Studio (en el teléfono)".to_string() } else { carpeta };
        ui.label(RichText::new(format!("Se guarda en {carpeta}.")).small().color(DIM)).on_hover_text(dir_canciones.display().to_string());
    }

    // ---------- lista de patrones ----------
    fn pattern_list(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("PATRONES").small().color(DIM));
        let mut clicked = None;
        for p in &self.p.patterns {
            let sel = p.id == self.sel_pat;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::click());
            let painter = ui.painter();
            if sel {
                painter.rect(r, 5, Color32::from_gray(30), Stroke::new(1.0, ACCENT), StrokeKind::Inside);
            } else if resp.hovered() {
                painter.rect_filled(r, 5, PANEL2);
            }
            painter.rect_filled(Rect::from_center_size(Pos2::new(r.left() + 12.0, r.center().y), Vec2::splat(10.0)), 2, c32(p.color));
            painter.text(Pos2::new(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, &p.name, FontId::proportional(13.0), Color32::WHITE);
            painter.text(Pos2::new(r.right() - 6.0, r.center().y), Align2::RIGHT_CENTER, format!("{}c", p.bars), FontId::proportional(11.0), DIM);
            if resp.clicked() {
                clicked = Some(p.id);
            }
        }
        if let Some(id) = clicked {
            self.select_pat(id);
        }
        ui.add_space(4.0);
        let mut name = self.cur_pat().name.clone();
        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY));
        if r.changed() {
            if r.gained_focus() || self.hist.last().and_then(|h| h.pattern(self.sel_pat)).is_none_or(|hp| hp.name == self.cur_pat().name) {
                self.snap();
            }
            let id = self.sel_pat;
            if let Some(p) = self.p.pattern_mut(id) {
                p.name = name;
            }
            self.send();
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("+ Nuevo").clicked() {
                self.snap();
                let id = self.p.new_id();
                let color = PALETTE[self.p.patterns.len() % PALETTE.len()];
                let n = self.p.patterns.len() + 1;
                self.p.patterns.push(Pattern { id, name: format!("Patrón {n}"), bars: 1, color, steps: Default::default(), notes: Default::default(), audio: Default::default() });
                self.select_pat(id);
                self.send();
            }
            if ui.button("Clonar").clicked() {
                self.snap();
                let mut c = self.cur_pat().clone();
                c.id = self.p.new_id();
                c.name = format!("{} 2", c.name);
                c.color = PALETTE[self.p.patterns.len() % PALETTE.len()];
                let id = c.id;
                self.p.patterns.push(c);
                self.select_pat(id);
                self.send();
            }
            if ui.button("Borrar").clicked() {
                if self.p.patterns.len() < 2 {
                    self.msg = "Debe quedar al menos un patrón.".into();
                } else {
                    self.snap();
                    let id = self.sel_pat;
                    self.p.patterns.retain(|p| p.id != id);
                    self.p.playlist.retain(|c| c.pat != id);
                    let first = self.p.patterns[0].id;
                    self.select_pat(first);
                    self.send();
                }
            }
        });
    }

    // ---------- playlist ----------
    fn playlist(&mut self, ui: &mut Ui) {
        egui::Panel::left("patlist").resizable(true).default_size(if self.plat.mobile { 132.0 } else { 190.0 }).min_size(if self.plat.mobile { 110.0 } else { 150.0 }).frame(Frame::new().fill(Color32::from_gray(26)).inner_margin(6)).show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, n) in [(0u8, "Patrones"), (1, "Navegador")] {
                    let r = ui.add(egui::Button::selectable(self.left_tab == i, n));
                    if i == 1 {
                        self.tut_mark("browser", r.rect);
                    }
                    if r.clicked() {
                        self.left_tab = i;
                        // el navegador busca sonidos en el teléfono: ahí se pide el permiso de los archivos
                        #[cfg(target_os = "android")]
                        if i == 1 {
                            audio::pedir_permisos(&["android.permission.READ_MEDIA_AUDIO", "android.permission.READ_EXTERNAL_STORAGE"]);
                        }
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt("patscroll").auto_shrink([false, false]).show(ui, |ui| {
                if self.left_tab == 1 {
                    self.browser_panel(ui);
                } else {
                    self.pattern_list(ui);
                }
            });
        });
        egui::CentralPanel::default().frame(Frame::new().fill(PANEL)).show(ui, |ui| {
            self.playlist_toolbar(ui);
            let mut area = egui::ScrollArea::both().id_salt("pl").auto_shrink([false, false]);
            // seguimiento de la canción: solo se mueve de lado, el desplazamiento vertical no se toca
            if let Some(o) = self.pl_mover.take() {
                // lo que mueves a mano manda sobre el seguimiento
                self.pl_seguir = None;
                area = area.scroll_offset(o.max(Vec2::ZERO));
            } else if let Some(x) = self.pl_seguir.take() {
                area = area.horizontal_scroll_offset(x.max(0.0));
            }
            area.show(ui, |ui| self.playlist_canvas(ui));
        });
    }

    // ---------- channel rack ----------
    fn rack(&mut self, ui: &mut Ui) {
        Frame::new().fill(PANEL2).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Channel Rack — {}", self.cur_pat().name)).strong());
                ui.label(RichText::new("COMPASES").small().color(DIM));
                let mut bars = self.cur_pat().bars;
                egui::ComboBox::from_id_salt("bars").width(50.0).selected_text(bars.to_string()).show_ui(ui, |ui| {
                    for b in [1, 2, 4, 8] {
                        ui.selectable_value(&mut bars, b, b.to_string());
                    }
                });
                if bars != self.cur_pat().bars {
                    self.snap();
                    let id = self.sel_pat;
                    if let Some(p) = self.p.pattern_mut(id) {
                        p.set_bars(bars);
                    }
                    self.send();
                }
                if ui.add_enabled(self.p.channels.len() < crate::engine::MAX_CH, egui::Button::new(RichText::new("+ Instrumento").strong())).on_hover_text("Elegir un instrumento: batería, pianos, guitarras, cuerdas, sintes… (NN Banco) y los del estudio").clicked() {
                    self.abrir_instrumentos(ParaQue::Canal);
                }
                self.rack_boton_reiniciar(ui);
                if self.settings.ayudas {
                    ui.label(RichText::new("Clic: paso · clic derecho: golpe suave · arrastrar arriba/abajo: velocidad · nombre: piano roll").small().color(DIM));
                }
            });
        });
        let cur_step = self.local_step().map(|s| s.floor() as usize);
        let out = egui::ScrollArea::both().id_salt("rack").auto_shrink([false, false]).scroll_source(egui::scroll_area::ScrollSource { drag: if self.paso_fuerza.is_some() || self.rack_arrastre.id.is_some() { egui::scroll_area::DragScroll::Never } else { egui::scroll_area::DragScroll::OnTouch }, ..Default::default() }).show(ui, |ui| {
            ui.add_space(6.0);
            let ids: Vec<u32> = self.p.channels.iter().map(|c| c.id).collect();
            self.rack_lista(ui, ids, cur_step);
            ui.add_space(30.0);
            if self.settings.ayudas {
                ui.label(RichText::new("   Arrastra aquí un audio desde el navegador para crear un canal NN Sampler.").small().color(DIM));
            }
        });
        let resp = ui.interact(out.inner_rect, egui::Id::new("rackdrop"), Sense::hover());
        if let Some(path) = resp.dnd_release_payload::<PathBuf>() {
            self.stop_preview();
            self.import_to_rack(&path);
        }
    }

    fn rack_row(&mut self, ui: &mut Ui, id: u32, cur_step: Option<usize>) {
        let Some(c) = self.p.channel(id).cloned() else { return };
        let pat = self.cur_pat().clone();
        let n = pat.len_steps() as usize;
        let fila = ui.horizontal(|ui| {
            ui.add_space(2.0);
            self.rack_asa(ui, id);
            ui.spacing_mut().slider_width = 52.0;
            let (r, led) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
            ui.painter().circle(r.center(), 6.5, if c.mute { Color32::from_gray(43) } else { GREEN }, Stroke::new(1.0, Color32::BLACK));
            if led.on_hover_text("Silenciar").clicked() {
                self.snap();
                if let Some(cm) = self.p.channel_mut(id) {
                    cm.mute = !cm.mute;
                }
                self.send();
            }
            let nb = egui::Button::selectable(self.sel_ch == id, RichText::new(&c.name)).min_size(Vec2::new(110.0, 28.0));
            let r = ui.add(nb);
            if self.tut_melo_id() == Some(id) {
                self.tut_mark("melo", r.rect.intersect(ui.clip_rect()));
            }
            let r = r.on_hover_text(format!("{} · clic derecho: duplicar, subir o bajar", c.inst.name()));
            r.context_menu(|ui| self.rack_menu(ui, id));
            if r.clicked() {
                self.sel_ch = id;
                if c.inst == Inst::Vocal {
                    self.alternar_win(Win::Tune(id));
                } else if c.inst == Inst::Sampler {
                    self.alternar_win(Win::Sampler(id));
                    self.preview(id, c.smp.root, 0.85);
                } else if c.inst == Inst::Audio {
                    self.show_playlist = true;
                } else if c.inst == Inst::Plugin {
                    self.alternar_win(Win::Inserts(id));
                } else if c.inst.is_drum() {
                    self.preview(id, 60, 0.85);
                } else {
                    self.view = View::Roll;
                    self.roll_center = true;
                }
            }
            let mut vol = c.vol;
            let r = ui.add(egui::Slider::new(&mut vol, 0.0..=1.2).show_value(false)).on_hover_text("Volumen");
            self.track(&r);
            if r.changed() {
                if let Some(cm) = self.p.channel_mut(id) {
                    cm.vol = vol;
                }
                self.send();
            }
            let mut pan = c.pan;
            let r = ui.add(egui::Slider::new(&mut pan, -1.0..=1.0).show_value(false)).on_hover_text("Paneo");
            self.track(&r);
            if r.changed() {
                if let Some(cm) = self.p.channel_mut(id) {
                    cm.pan = pan;
                }
                self.send();
            }
            let cb = spb() as usize;
            let step_x = |i: usize| i as f32 * 24.0 + (i / cb) as f32 * 6.0;
            let width = step_x(n - 1) + 22.0;
            if c.inst == Inst::Vocal {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 3, Color32::from_gray(32));
                let recording = self.rec.as_ref().is_some_and(|r| r.ch == id);
                match self.takes.get(&(pat.id, id)) {
                    Some(v) if !recording => {
                        let n = v.peaks.len().max(1);
                        let total = pat.len_steps() as f64 * self.p.step_secs();
                        let wfrac = (v.dur as f64 / total).min(1.0) as f32;
                        for (i, pk) in v.peaks.iter().enumerate() {
                            let x = rect.left() + i as f32 / n as f32 * rect.width() * wfrac;
                            let h = pk * 13.0;
                            painter.vline(x, (rect.center().y - h)..=(rect.center().y + h), Stroke::new(1.0, Color32::from_rgb(224, 122, 184)));
                        }
                    }
                    _ if recording => {
                        // forma de onda en vivo sobre el largo del patrón
                        painter.rect_filled(rect, 3, Color32::from_gray(28));
                        let total = (pat.len_steps() as f64 * self.p.step_secs()) as f32;
                        self.rec_draw(&painter, rect, rect.width() / total.max(0.1), 0.0, total);
                        painter.text(rect.left_top() + Vec2::new(6.0, 2.0), Align2::LEFT_TOP, "GRABANDO", FontId::proportional(10.0), Color32::WHITE);
                    }
                    _ => {
                        painter.text(rect.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, "Sin toma — toca para abrir NN Tune y grabar con el micrófono", FontId::proportional(11.0), DIM);
                    }
                }
                if resp.clicked() {
                    self.alternar_win(Win::Tune(id));
                }
            } else if c.inst == Inst::Audio {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 3, Color32::from_gray(35));
                let n = self.p.audio_clips.iter().filter(|a| a.ch == id).count();
                let t = if n == 0 { "Pista de audio — importa un audio o graba con el botón rojo para crear clips en la playlist".to_string() } else { format!("Pista de audio — {n} clips en la playlist") };
                painter.text(rect.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, t, FontId::proportional(11.0), Color32::from_gray(205));
                if resp.clicked() {
                    self.sel_ch = id;
                    self.show_playlist = true;
                }
            } else if c.inst.uses_steps() && !pat.notes.get(&id).is_some_and(|v| !v.is_empty()) {
                // en el teléfono los pasos solo se tocan: arrastrar el dedo desliza la vista (con inercia)
                let sentido = if self.plat.mobile { Sense::click() } else { Sense::click_and_drag() };
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), sentido);
                if self.tut_kick_id() == Some(id) {
                    self.tut_mark("kick", rect.intersect(ui.clip_rect()));
                }
                let painter = ui.painter_at(rect);
                let steps = pat.steps.get(&id).cloned().unwrap_or_default();
                let guia_kick = self.tut_guia_golpes(id);
                for i in 0..n {
                    let r = Rect::from_min_size(Pos2::new(rect.left() + step_x(i), rect.top()), Vec2::new(22.0, 28.0));
                    painter.rect_filled(r, 3, if ((i % cb) / spt() as usize) % 2 == 1 { Color32::from_gray(55) } else { Color32::from_gray(46) });
                    let v = steps.get(i).copied().unwrap_or(0.0);
                    let suena = cur_step == Some(i);
                    if v > 0.0 {
                        let h = 28.0 * v.clamp(0.08, 1.0);
                        let col = if suena { ACCENT2 } else { ACCENT };
                        if suena {
                            painter.rect_filled(r.expand(2.0), 5, ACCENT.gamma_multiply(0.35));
                        }
                        painter.rect_filled(Rect::from_min_max(Pos2::new(r.left(), r.bottom() - h), r.right_bottom()), 4, col);
                    }
                    if suena {
                        painter.rect_stroke(r, 4, Stroke::new(1.5, Color32::from_white_alpha(150)), StrokeKind::Inside);
                    }
                    if v <= 0.0 && guia_kick.contains(&i) {
                        self.tut_marca(ui.ctx(), &painter, r);
                    }
                }
                let hit = |x: f32| (0..n).find(|&i| {
                    let l = rect.left() + step_x(i);
                    x >= l && x < l + 23.0
                });
                let movil = self.plat.mobile;
                // si se estaba ajustando la fuerza, al soltar no cuenta como toque (no apaga el paso)
                let ajustando = movil && self.paso_fuerza.is_some_and(|f| f.0 == id);
                // teléfono: mantener apretado un paso y deslizar arriba/abajo cambia su fuerza
                if movil {
                    let ahora = ui.input(|inp| inp.time);
                    let abajo = ui.input(|inp| inp.pointer.primary_down());
                    if self.paso_toque.is_none() && self.paso_fuerza.is_none() && resp.is_pointer_button_down_on() {
                        if let Some(p0) = ui.input(|inp| inp.pointer.press_origin()) {
                            if let Some(i) = hit(p0.x) {
                                self.paso_toque = Some((id, i, ui.input(|inp| inp.pointer.press_start_time()).unwrap_or(ahora), p0));
                            }
                        }
                    }
                    if let Some((tid, i, t0, p0)) = self.paso_toque {
                        if tid == id {
                            let movido = ui.input(|inp| inp.pointer.interact_pos()).is_some_and(|p| (p - p0).length() > 10.0);
                            if !abajo || movido {
                                // soltó rápido o empezó a deslizar la vista: no es un ajuste de fuerza
                                self.paso_toque = None;
                            } else if ahora - t0 >= 0.35 {
                                self.paso_toque = None;
                                self.snap();
                                let v0 = {
                                    let pid = self.sel_pat;
                                    let p = self.p.pattern_mut(pid).unwrap();
                                    let a = p.steps.entry(id).or_insert_with(|| vec![0.0; n]);
                                    a.resize(n, 0.0);
                                    if a[i] <= 0.0 {
                                        a[i] = 0.85;
                                    }
                                    a[i]
                                };
                                self.paso_fuerza = Some((id, i, v0, p0));
                                self.preview(id, if c.inst == Inst::Sampler { c.smp.root } else { 60 }, v0);
                                #[cfg(target_os = "android")]
                                audio::vibrar();
                                self.send();
                            } else {
                                ui.ctx().request_repaint_after(Duration::from_millis(30));
                            }
                        }
                    }
                    if let Some((fid, i, v0, p0)) = self.paso_fuerza {
                        if fid == id {
                            if abajo {
                                if let Some(p) = ui.input(|inp| inp.pointer.interact_pos()) {
                                    // 150 puntos de recorrido = de 0 a 100 %: más fino que la altura del paso
                                    let v = (v0 - (p.y - p0.y) / 150.0).clamp(0.05, 1.0);
                                    let v = (v * 100.0).round() / 100.0;
                                    let pid = self.sel_pat;
                                    if let Some(a) = self.p.pattern_mut(pid).and_then(|pp| pp.steps.get_mut(&id)) {
                                        if (a[i] - v).abs() > 0.001 {
                                            a[i] = v;
                                            self.cmd(Cmd::Project(Box::new(self.p.clone())));
                                        }
                                    }
                                    self.msg = format!("{} paso {}: fuerza {:.0}%", c.name, i + 1, v * 100.0);
                                    // burbuja con el porcentaje encima del paso
                                    let r = Rect::from_min_size(Pos2::new(rect.left() + step_x(i), rect.top()), Vec2::new(22.0, 28.0));
                                    let burbuja = Rect::from_center_size(Pos2::new(r.center().x, r.top() - 26.0), Vec2::new(64.0, 30.0));
                                    let pt = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("fuerza_paso")));
                                    pt.rect_filled(burbuja, 10, Color32::from_gray(235));
                                    pt.text(burbuja.center(), Align2::CENTER_CENTER, format!("{:.0}%", v * 100.0), FontId::proportional(15.0), Color32::from_gray(20));
                                    pt.rect_stroke(r.expand(2.0), 5, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
                                }
                                ui.ctx().request_repaint();
                            } else {
                                self.paso_fuerza = None;
                                self.send();
                            }
                        }
                    }
                }
                if (resp.clicked() || (resp.secondary_clicked() && !movil)) && !ajustando {
                    if let Some(i) = resp.interact_pointer_pos().and_then(|p| hit(p.x)) {
                        self.snap();
                        let soft = resp.secondary_clicked();
                        let v = {
                            let pid = self.sel_pat;
                            let p = self.p.pattern_mut(pid).unwrap();
                            let a = p.steps.entry(id).or_insert_with(|| vec![0.0; n]);
                            a.resize(n, 0.0);
                            a[i] = if a[i] > 0.0 { 0.0 } else if soft { 0.35 } else { 0.85 };
                            a[i]
                        };
                        if v > 0.0 {
                            self.preview(id, if c.inst == Inst::Sampler { c.smp.root } else { 60 }, v);
                        }
                        self.send();
                    }
                }
                if resp.drag_started() {
                    if let Some(i) = ui.input(|inp| inp.pointer.press_origin()).and_then(|p| hit(p.x)) {
                        if steps.get(i).copied().unwrap_or(0.0) > 0.0 {
                            self.snap();
                            self.step_drag = Some((id, i));
                        }
                    }
                }
                if let Some((sid, i)) = self.step_drag {
                    if sid == id {
                        if let Some(p) = resp.interact_pointer_pos() {
                            let v = (1.0 - (p.y - rect.top()) / 28.0).clamp(0.05, 1.0);
                            let pid = self.sel_pat;
                            if let Some(a) = self.p.pattern_mut(pid).and_then(|pp| pp.steps.get_mut(&id)) {
                                a[i] = (v * 100.0).round() / 100.0;
                            }
                            self.msg = format!("{} paso {}: velocidad {:.0}%", c.name, i + 1, v * 100.0);
                            self.cmd(Cmd::Project(Box::new(self.p.clone())));
                        }
                        if resp.drag_stopped() {
                            self.step_drag = None;
                            self.send();
                        }
                    }
                }
            } else {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 3, Color32::from_gray(39));
                let ns = pat.notes.get(&id).cloned().unwrap_or_default();
                if ns.is_empty() {
                    painter.text(rect.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, "Vacío — toca para escribir notas en el piano roll", FontId::proportional(11.0), DIM);
                } else {
                    let lo = ns.iter().map(|x| x.m).min().unwrap() as f32;
                    let hi = ns.iter().map(|x| x.m).max().unwrap() as f32;
                    let rg = (hi - lo).max(8.0);
                    for x in &ns {
                        let px = rect.left() + step_x(x.s as usize);
                        let w = (x.l as f32 * 24.0 - 3.0).max(3.0);
                        let y = rect.bottom() - 5.0 - (x.m as f32 - lo) / rg * 19.0;
                        painter.rect_filled(Rect::from_min_size(Pos2::new(px, y), Vec2::new(w, 3.0)), 1, c32(pat.color));
                    }
                }
                if resp.clicked() {
                    self.sel_ch = id;
                    self.view = View::Roll;
                    self.roll_center = true;
                }
            }
            if c.inst == Inst::Synth && ui.button("NN Wave").on_hover_text("Editar el sintetizador").clicked() {
                self.alternar_win(Win::Wave(id));
            }
            if c.inst == Inst::Lab && ui.button("Laboratorio").on_hover_text("Editar sus módulos y cables (F6)").clicked() {
                self.abrir_lab(id);
            }
            if c.inst == Inst::Sampler && ui.button("NN Sampler").on_hover_text("Sample, cortes, tono y tempo").clicked() {
                self.alternar_win(Win::Sampler(id));
            }
            if c.inst == Inst::Banco {
                self.banco_boton(ui, id);
            }
            if c.inst == Inst::Plugin && ui.button("Plugin").on_hover_text("Elegir y abrir el instrumento (CLAP o VST3)").clicked() {
                self.alternar_win(Win::Inserts(id));
            }
            if c.inst == Inst::Audio {
                let recording = self.rec_track.as_ref().is_some_and(|r| r.ch == id);
                if recording {
                    if icon_button(ui, Ic::Stop, Vec2::new(28.0, 26.0), false, Some(RED)).on_hover_text("Detener grabación").clicked() {
                        self.rec_track_stop();
                    }
                } else if icon_button(ui, Ic::Rec, Vec2::new(28.0, 26.0), false, None).on_hover_text("Grabar en esta pista (desde el marcador de la regla)").clicked() {
                    self.sel_ch = id;
                    self.rec_track_start();
                }
            }
            if c.inst == Inst::Vocal {
                let recording = self.rec.as_ref().is_some_and(|r| r.ch == id);
                if recording {
                    if icon_button(ui, Ic::Stop, Vec2::new(28.0, 26.0), false, Some(RED)).on_hover_text("Detener grabación").clicked() {
                        self.rec_stop();
                    }
                } else if icon_button(ui, Ic::Rec, Vec2::new(28.0, 26.0), false, None).on_hover_text("Grabar voz en este patrón").clicked() {
                    self.rec_start(id);
                }
                if ui.button("NN Tune").clicked() {
                    self.alternar_win(Win::Tune(id));
                }
            }
            let open = self.open_set.contains(&id);
            if icon_button(ui, Ic::Gear, Vec2::new(28.0, 26.0), open, None).on_hover_text("Ajustes del canal").clicked() {
                if open { self.open_set.remove(&id); } else { self.open_set.insert(id); }
            }
            if icon_button(ui, Ic::Close, Vec2::new(28.0, 26.0), false, None).on_hover_text("Quitar canal").clicked() && self.p.channels.len() > 1 {
                self.snap();
                self.p.channels.retain(|x| x.id != id);
                for p in &mut self.p.patterns {
                    p.steps.remove(&id);
                    p.notes.remove(&id);
                }
                self.p.audio_clips.retain(|a| a.ch != id);
                self.p.autos.retain(|a| a.target.channel() != Some(id));
                self.fix_selection();
                self.send();
                self.plugins_reload_all();
            }
        });
        self.rack_filas.push((id, fila.response.rect));
        if self.open_set.contains(&id) {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(40.0);
                ui.spacing_mut().slider_width = 110.0;
                ui.label(RichText::new("Afinación").small().color(DIM));
                let mut tune = c.tune;
                let r = ui.add(egui::Slider::new(&mut tune, -12.0..=12.0).step_by(1.0).suffix(" st"));
                self.track(&r);
                if r.changed() {
                    if let Some(cm) = self.p.channel_mut(id) {
                        cm.tune = tune;
                    }
                    self.send();
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    self.preview(id, 60, 0.85);
                }
                if c.inst.is_drum() {
                    ui.label(RichText::new("Decay").small().color(DIM));
                    let mut d = c.decay;
                    let r = ui.add(egui::Slider::new(&mut d, 0.3..=2.5).prefix("×"));
                    self.track(&r);
                    if r.changed() {
                        if let Some(cm) = self.p.channel_mut(id) {
                            cm.decay = d;
                        }
                        self.send();
                    }
                    if r.drag_stopped() {
                        self.preview(id, 60, 0.85);
                    }
                } else if c.inst.melodic() {
                    ui.label(RichText::new("Strum (rasgueo)").small().color(DIM));
                    let mut s = c.strum * 1000.0;
                    let r = ui.add(egui::Slider::new(&mut s, 0.0..=60.0).suffix(" ms"));
                    self.track(&r);
                    if r.changed() {
                        if let Some(cm) = self.p.channel_mut(id) {
                            cm.strum = s / 1000.0;
                        }
                        self.send();
                    }
                }
                self.channel_presets(ui, id);
                if !c.inst.is_drum() {
                    if let Some(k) = self.p.channels.iter().find(|x| x.inst == Inst::Kick).map(|x| x.id) {
                        let on = c.comp.on && c.comp.sc == k;
                        if ui.add(egui::Button::selectable(on, "Sidechain al kick")).on_hover_text("El canal se agacha en cada golpe del kick (bombeo)").clicked() {
                            self.snap();
                            if let Some(cm) = self.p.channel_mut(id) {
                                cm.comp = if on { CompP::channel() } else { CompP::ducking(k) };
                            }
                            self.send();
                        }
                    }
                }
                ui.label(RichText::new("Nombre").small().color(DIM));
                let mut name = c.name.clone();
                let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(120.0));
                if r.gained_focus() {
                    self.snap();
                }
                if r.changed() {
                    if let Some(cm) = self.p.channel_mut(id) {
                        cm.name = name;
                    }
                    self.send();
                }
            });
        }
        ui.add_space(3.0);
    }

    /// Teclado del Piano Roll (PC y teléfono): teclas blancas que ocupan su lugar real (con medio renglón
    /// de las negras vecinas), negras al 62 % del ancho, nombre en cada Do, la tecla bajo el
    /// cursor iluminada y la marca de la escala en el borde.
    fn roll_piano(&self, painter: &egui::Painter, rect: Rect, kx: f32, row_y: impl Fn(u8) -> f32, rh: f32) {
        let key = self.p.key;
        let encima = painter.ctx().input(|i| i.pointer.hover_pos()).filter(|p| p.x >= kx && p.x < kx + KW && rect.contains(*p));
        let bajo_cursor = |top: f32, bot: f32| encima.is_some_and(|p| p.y >= top && p.y < bot);
        painter.rect_filled(Rect::from_min_size(Pos2::new(kx, rect.top()), Vec2::new(KW, rect.height())), 0, Color32::from_gray(20));
        // blancas
        for m in LOW..=HIGH {
            if is_black(m) {
                continue;
            }
            let y = row_y(m);
            let top = if m < HIGH && is_black(m + 1) { y - rh / 2.0 } else { y };
            let bot = if m > LOW && is_black(m - 1) { y + rh * 1.5 } else { y + rh };
            let r = Rect::from_min_max(Pos2::new(kx, top), Pos2::new(kx + KW - 1.0, bot));
            let base = if bajo_cursor(top, bot) { Color32::from_rgb(255, 236, 200) } else { Color32::from_gray(236) };
            painter.rect_filled(r.shrink2(Vec2::new(0.0, 0.5)), 2, base);
            // sombra suave a la derecha, como el borde de la tecla
            painter.rect_filled(Rect::from_min_max(Pos2::new(r.right() - 6.0, r.top()), r.right_bottom()), 0, Color32::from_black_alpha(18));
            painter.hline(kx..=kx + KW - 1.0, bot - 0.5, Stroke::new(1.0, Color32::from_gray(150)));
            // nombres: en cada Do; con filas grandes (teléfono), en todas las blancas
            if m % 12 == 0 || rh >= 14.0 {
                let nombre = if m % 12 == 0 { nname(m) } else { nname(m).trim_end_matches(|c: char| c.is_ascii_digit() || c == '-').to_string() };
                let col = if m % 12 == key % 12 { Color32::from_rgb(170, 110, 20) } else { Color32::from_gray(70) };
                painter.text(Pos2::new(kx + KW - 10.0, y + rh / 2.0), Align2::RIGHT_CENTER, nombre, FontId::proportional((rh * 0.5).clamp(9.0, 15.0)), col);
            }
        }
        // negras
        let ancho_negra = (KW * 0.62).round();
        for m in LOW..=HIGH {
            if !is_black(m) {
                continue;
            }
            let y = row_y(m);
            let r = Rect::from_min_size(Pos2::new(kx, y + 1.0), Vec2::new(ancho_negra, rh - 2.0));
            let base = if bajo_cursor(r.top(), r.bottom()) { Color32::from_gray(70) } else { Color32::from_gray(26) };
            painter.rect_filled(r, egui::CornerRadius { nw: 0, sw: 0, ne: 3, se: 3 }, base);
            // brillo arriba para que se vea en relieve
            painter.hline(r.left()..=r.right() - 3.0, r.top() + 1.5, Stroke::new(1.0, Color32::from_gray(60)));
        }
        // escala: marca en el borde (la tónica más fuerte)
        for m in LOW..=HIGH {
            if self.p.in_scale(m as i32) {
                let y = row_y(m);
                let col = if m % 12 == key % 12 { ACCENT } else { ACCENT.gamma_multiply(0.45) };
                painter.rect_filled(Rect::from_min_size(Pos2::new(kx + KW - 4.0, y + 1.0), Vec2::new(4.0, rh - 2.0)), 1, col);
            }
        }
        // teclado de la PC: la letra de cada tecla y las que estás tocando, iluminadas
        if self.teclado_pc_activo() {
            let ancho_negra = (KW * 0.62).round();
            for (m, l) in self.teclado_pc_letras() {
                if !(LOW..=HIGH).contains(&m) {
                    continue;
                }
                let y = row_y(m);
                let negra = is_black(m);
                let w = if negra { ancho_negra } else { KW - 1.0 };
                let r = Rect::from_min_size(Pos2::new(kx, y + 1.0), Vec2::new(w, rh - 2.0));
                if !rect.intersects(r) {
                    continue;
                }
                let apretada = self.teclado_pc.sonando.iter().any(|t| t.1 == m);
                if apretada {
                    painter.rect_filled(r, 2, if negra { Color32::from_white_alpha(80) } else { Color32::from_black_alpha(60) });
                }
                let col = if negra { Color32::from_gray(200) } else { Color32::from_gray(90) };
                painter.text(Pos2::new(kx + 5.0, y + rh / 2.0), Align2::LEFT_CENTER, l, FontId::monospace((rh * 0.55).clamp(8.0, 12.0)), col);
            }
        }
        painter.vline(kx + KW - 0.5, rect.y_range(), Stroke::new(1.0, Color32::from_gray(10)));
    }

    // ---------- piano roll ----------
    fn roll(&mut self, ui: &mut Ui) {
        // en la PC no hay herramientas que elegir: cada botón del mouse hace lo suyo
        if !self.plat.mobile {
            self.roll_modo = 0;
        }
        let rc = self.roll_ch();
        if self.roll_es_completo() && !self.roll_cel() {
            self.roll_cabecera(ui);
        }
        let cel = self.roll_cel();
        if cel {
            // teléfono: barra de transporte abajo y herramientas en el panel lateral
            self.roll_transporte(ui);
        }
        let Some(ch) = rc else {
            ui.centered_and_justified(|ui| ui.label("Agrega un canal melódico (Rhodes, Pad, Sub Bass, Campana, NN Wave, NN Sampler o un plugin) en el Channel Rack."));
            return;
        };
        if cel {
            if self.roll_teclado {
                let alto = (ui.available_height() * 0.42).max(150.0);
                egui::Panel::bottom("roll_teclado").exact_size(alto).frame(Frame::new().fill(Color32::from_gray(14)).inner_margin(Margin::symmetric(6, 4))).show(ui, |ui| self.roll_teclado_vivo(ui, ch));
            } else if !self.roll_tocando.is_empty() {
                self.roll_teclado_soltar(ch);
            }
            let mut abierto = self.roll_panel;
            egui::Panel::right("roll_herramientas")
                .exact_size(300.0)
                .resizable(false)
                .frame(Frame::new().fill(PANEL2).inner_margin(Margin::same(10)).stroke(Stroke::new(1.0, Color32::from_gray(60))))
                .show_collapsible(ui, &mut abierto, |ui| {
                    egui::ScrollArea::vertical().id_salt("roll_herr_scroll").show(ui, |ui| {
                        ui.label(RichText::new("HERRAMIENTAS").small().strong().color(DIM));
                        let w = ui.available_width();
                        self.boton_partitura(ui, w, 36.0);
                        let ti = self.wins.contains(&Win::Teclas);
                        if ui.add(egui::Button::selectable(ti, "Acordes de la escala").min_size(Vec2::new(w, 36.0))).clicked() {
                            if ti {
                                self.wins.retain(|x| *x != Win::Teclas);
                            } else {
                                self.open_win(Win::Teclas);
                            }
                        }
                        let pg = self.wins.contains(&Win::Progresiones);
                        if ui.add(egui::Button::selectable(pg, "Generador de progresiones").min_size(Vec2::new(w, 36.0))).clicked() {
                            if pg {
                                self.wins.retain(|x| *x != Win::Progresiones);
                            } else {
                                self.open_win(Win::Progresiones);
                            }
                        }
                        self.roll_barra(ui);
                    });
                });
            self.roll_panel = abierto && self.roll_panel;
        }
        if !cel {
            // PC: el piano horizontal (si está prendido) abajo, a todo lo ancho
            if self.settings.piano_horizontal {
                egui::Panel::bottom("piano_h")
                    .exact_size(178.0)
                    .frame(Frame::new().fill(Color32::from_gray(14)).inner_margin(Margin::symmetric(8, 6)).stroke(Stroke::new(1.0, LINE)))
                    .show(ui, |ui| self.piano_horizontal(ui, ch));
            } else if !self.roll_tocando.is_empty() {
                self.piano_horizontal_soltar();
            }
            // PC: herramientas en un panel a la izquierda
            self.roll_lateral(ui, ch);
        }
        if self.roll_partitura {
            let area = egui::CentralPanel::default().frame(Frame::new().fill(PANEL)).show(ui, |ui| self.roll_partitura_ver(ui, ch)).response.rect;
            if cel {
                let ctx = ui.ctx().clone();
                self.roll_pestana(&ctx, area);
            }
            return;
        }
        self.roll_barra_seleccion(ui, ch);
        if !cel {
            self.roll_ayuda_barra(ui);
        }
        let velocity = if !cel || self.roll_fuerza_cel {
            Some(egui::Panel::bottom("vel").exact_size(74.0).frame(Frame::new().fill(BG)).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.new_child(egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap()))
            }).inner)
        } else {
            None
        };
        let rh = self.rh();
        let mut zoom = 1.0;
        let area_rejilla = egui::CentralPanel::default().frame(Frame::new().fill(PANEL)).show(ui, |ui| {
            self.tut_mark("roll", ui.max_rect());
            let pat = self.cur_pat().clone();
            let steps = pat.len_steps();
            let rows = (HIGH - LOW + 1) as f32;
            // Las barras flotantes no cambian el ancho al aparecer o desaparecer.
            ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
            let min_zx = ((ui.available_width() - KW).floor().max(1.0) / (steps.max(1) as f32 * CW)).clamp(0.4, 3.0);
            let zx = if !self.plat.mobile && !self.roll_zoom_manual {
                min_zx
            } else {
                self.roll_zx.max(min_zx)
            };
            if zx != self.roll_zx {
                self.roll_zx = zx;
                ui.ctx().request_repaint();
            }
            let cw = self.cw();
            let mut sa = egui::ScrollArea::both().id_salt(("roll", pat.id)).auto_shrink([false, false]);
            if let Some(x) = self.roll_seguir.take() {
                sa = sa.horizontal_scroll_offset(x.max(0.0));
            }
            // seleccionando con recuadro, arrastrar no desliza la vista
            if self.roll_modo == 1 || self.roll_marco.is_some() {
                sa = sa.scroll_source(egui::scroll_area::ScrollSource { drag: egui::scroll_area::DragScroll::Never, ..Default::default() });
            }
            if self.roll_center {
                let ns = pat.notes.get(&ch).cloned().unwrap_or_default();
                let mid = if ns.is_empty() { 60.0 } else { ns.iter().map(|n| n.m as f32).sum::<f32>() / ns.len() as f32 };
                sa = sa.vertical_scroll_offset(((HIGH as f32 - mid) * rh - ui.available_height() / 2.0).max(0.0));
                self.roll_center = false;
            }
            sa.show_viewport(ui, |ui, vp| {
                self.roll_x = vp.min.x;
                // espacio para la regla de compases (teléfono y PC)
                ui.add_space(24.0);
                let size = Vec2::new(KW + steps as f32 * cw, rows * rh);
                // teléfono: arrastrar en el vacío desliza la vista; arrastrar una nota la mueve o la alarga
                let sentido = if self.plat.mobile {
                    let previo = Rect::from_min_size(ui.cursor().min, size);
                    let sobre_nota = ui.input(|i| i.pointer.press_origin()).is_some_and(|p| {
                        pat.notes.get(&ch).is_some_and(|ns| {
                            ns.iter().any(|n| {
                                let x = previo.left() + KW + n.s as f32 * cw;
                                let y = previo.top() + (HIGH.saturating_sub(n.m)) as f32 * rh;
                                Rect::from_min_size(Pos2::new(x, y), Vec2::new((n.l as f32 * cw).max(8.0), rh)).expand(6.0).contains(p)
                            })
                        })
                    });
                    if sobre_nota || self.roll_drag.is_some() || self.roll_modo == 1 { Sense::click_and_drag() } else { Sense::click() }
                } else {
                    Sense::click_and_drag()
                };
                let (rect, resp) = ui.allocate_exact_size(size, sentido);
                let painter = ui.painter_at(rect);
                let gx = rect.left() + KW;
                let row_y = |m: u8| rect.top() + (HIGH - m) as f32 * rh;
                let key = self.p.key;
                for m in LOW..=HIGH {
                    let y = row_y(m);
                    let pc = (m % 12) as usize;
                    let col = if self.p.in_scale(m as i32) {
                        if pc == key as usize % 12 { Color32::from_gray(62) } else { Color32::from_gray(44) }
                    } else if is_black(m) {
                        Color32::from_gray(25)
                    } else {
                        Color32::from_gray(30)
                    };
                    painter.rect_filled(Rect::from_min_size(Pos2::new(gx, y), Vec2::new(steps as f32 * cw, rh)), 0, col);
                    painter.hline(gx..=rect.right(), y + rh - 0.5, Stroke::new(1.0, Color32::from_gray(24)));
                }
                for s in 0..=steps {
                    let x = gx + s as f32 * cw;
                    let iman = self.roll_iman.max(1);
                    let (w, c) = if s % spb() == 0 {
                        (2.0, Color32::from_gray(12))
                    } else if s % iman == 0 {
                        (1.5, Color32::from_gray(20))
                    } else if s % spt() == 0 {
                        (1.0, Color32::from_gray(22))
                    } else {
                        (1.0, Color32::from_gray(29))
                    };
                    painter.vline(x, rect.top()..=rect.bottom(), Stroke::new(w, c));
                }
                // notas fantasma de otros canales
                for (oid, ns) in &pat.notes {
                    if *oid == ch || self.fantasmas_ocultos.contains(oid) {
                        continue;
                    }
                    for n in ns.iter().filter(|n| n.m >= LOW && n.m <= HIGH) {
                        painter.rect_filled(Rect::from_min_size(Pos2::new(gx + n.s as f32 * cw + 1.0, row_y(n.m) + 1.0), Vec2::new(n.l as f32 * cw - 2.0, rh - 2.0)), 2, Color32::from_white_alpha(16));
                    }
                }
                let ns = pat.notes.get(&ch).map(Vec::as_slice).unwrap_or_default();
                for (i, n) in ns.iter().enumerate().filter(|(_, n)| n.m >= LOW && n.m <= HIGH) {
                    let r = Rect::from_min_size(Pos2::new(gx + n.s as f32 * cw + 1.0, row_y(n.m) + 1.0), Vec2::new(n.l as f32 * cw - 2.0, rh - 2.0));
                    let a = (0.45 + 0.55 * n.v).clamp(0.0, 1.0);
                    painter.rect_filled(r, 2, c32(pat.color).gamma_multiply(a));
                    // fuerza de la nota: una rayita adentro, tan larga como fuerte suena
                    if r.height() >= 8.0 && r.width() > 10.0 {
                        let largo = (r.width() - 8.0) * n.v.clamp(0.0, 1.0);
                        painter.hline((r.left() + 3.0)..=(r.left() + 3.0 + largo), r.bottom() - 2.5, Stroke::new(1.5, Color32::from_white_alpha(150)));
                    }
                    if self.roll_sel.contains(&i) {
                        painter.rect_stroke(r, 2, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside);
                    }
                    painter.rect_filled(Rect::from_min_max(Pos2::new(r.right() - 4.0, r.top() + 1.0), Pos2::new(r.right() - 1.0, r.bottom() - 1.0)), 1, Color32::from_black_alpha(130));
                    if r.width() > 34.0 {
                        painter.text(r.left_center() + Vec2::new(3.0, 0.0), Align2::LEFT_CENTER, nname(n.m), FontId::proportional(9.0), Color32::from_gray(13));
                    }
                }
                // tutorial: notas marcadas que faltan poner
                for &(s, l, m) in self.tut_guia_notas(ch) {
                    if m >= LOW && m <= HIGH && !ns.iter().any(|n| n.s == s && n.m == m) {
                        let r = Rect::from_min_size(Pos2::new(gx + s as f32 * cw + 1.0, row_y(m) + 1.0), Vec2::new(l as f32 * cw - 2.0, rh - 2.0));
                        self.tut_marca(ui.ctx(), &painter, r);
                    }
                }
                // cabezal: siempre a la vista; al parar o al dar la vuelta vuelve animado al inicio
                let sonando_aqui = self.local_step();
                let ls = self.cabezal_suave(ui.ctx(), 1, sonando_aqui.map(|v| v as f32).unwrap_or(0.0), false);
                {
                    let x = gx + ls * cw;
                    let col = if sonando_aqui.is_some() || self.cab_anim[1].is_some() { ACCENT2 } else { ACCENT2.gamma_multiply(0.45) };
                    painter.vline(x, rect.top()..=rect.bottom(), Stroke::new(2.0, col));
                    // la rueda del mouse sobre el Piano Roll frena el seguimiento un momento
                    if ui.rect_contains_pointer(ui.clip_rect()) && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. })) || i.pointer.middle_down()) {
                        self.roll_manual = ui.input(|i| i.time);
                    }
                    let roll_a_mano = ui.input(|i| i.time) - self.roll_manual < 2.5;
                    if self.settings.seguir && !roll_a_mano && sonando_aqui.is_some() && self.roll_drag.is_none() && self.roll_velocity_drag.is_none() && self.roll_marco.is_none() {
                        let izq = rect.left() + vp.min.x + KW;
                        let ancho = (vp.width() - KW).max(50.0);
                        if x < izq || x > izq + ancho * 0.85 {
                            let max_scroll = (rect.width() - vp.width()).max(0.0);
                            let destino = (x - gx - ancho * 0.1).clamp(0.0, max_scroll);
                            if (destino - vp.min.x).abs() > 0.5 {
                                self.roll_seguir = Some(destino);
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                }
                // recuadro de selección
                if let (Some(a), Some(b)) = (self.roll_marco, ui.input(|i| i.pointer.interact_pos())) {
                    let r = Rect::from_two_pos(a, b);
                    painter.rect_filled(r, 2, Color32::from_white_alpha(18));
                    painter.rect_stroke(r, 2, Stroke::new(1.0, Color32::from_white_alpha(170)), StrokeKind::Inside);
                }
                // teclado fijo a la izquierda
                let kx = rect.left() + vp.min.x;
                // PC: dónde caería la nota, fila bajo el cursor y ayuda; vacío: cómo empezar
                if !self.plat.mobile {
                    self.roll_fantasma(ui, &painter, rect, kx, ch, steps, ns, c32(pat.color));
                }

                // un piano de verdad (teclas blancas enteras y negras más cortas encima)
                self.roll_piano(&painter, rect, kx, row_y, rh);
                self.roll_regla(&ui.painter().clone(), rect, vp, gx, cw, steps);
                self.roll_input(ui, &resp, rect, kx, ch, steps);
                // zoom con Ctrl + rueda (PC) o pellizco (teléfono)
                if resp.hovered() || ui.input(|i| i.multi_touch()).is_some() {
                    zoom = ui.input(|i| i.zoom_delta());
                }
            });
        })
        .response
        .rect;
        if let Some(mut ui) = velocity {
            self.velocity_lane(&mut ui, ch);
        }
        if (zoom - 1.0).abs() > 1e-3 {
            self.roll_zx = (self.roll_zx * zoom).clamp(0.4, 3.0);
            self.roll_zoom_manual = true;
            self.zoom_toque = true;
            ui.ctx().request_repaint();
        }
        if cel {
            // pestaña en el borde derecho para abrir/cerrar las herramientas
            let ctx = ui.ctx().clone();
            self.roll_pestana(&ctx, area_rejilla);
        }
    }

    /// Herramientas del Piano Roll (arriba en la PC; en el panel lateral en el teléfono).
    fn roll_barra(&mut self, ui: &mut Ui) {
        let melodic = self.melodic();
        let rc = self.roll_ch();
        // en el panel lateral del teléfono: un grupo por fila
        let filas = self.roll_cel();
        Frame::new().fill(PANEL2).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let chn = rc.and_then(|id| self.p.channel(id)).map(|c| c.name.clone()).unwrap_or_default();
                let titulo = ui.label(RichText::new(format!("Piano Roll — {} · {}", self.cur_pat().name, chn)).strong());
                if !self.plat.mobile {
                    titulo.on_hover_text("Clic derecho: opciones de nota. Ctrl + clic izquierdo: escuchar. Arrastrar arriba o abajo con el botón derecho: intensidad.");
                }
                if filas {
                    ui.end_row();
                }
                ui.label(RichText::new("CANAL").small().color(DIM));
                let mut sel = self.sel_ch;
                egui::ComboBox::from_id_salt("rollch").width(110.0).selected_text(chn.clone()).show_ui(ui, |ui| {
                    for (id, n) in &melodic {
                        ui.selectable_value(&mut sel, *id, n);
                    }
                });
                if sel != self.sel_ch {
                    self.sel_ch = sel;
                    self.roll_center = true;
                    self.roll_sel.clear();
                }
                if filas {
                    ui.end_row();
                }
                // modo: dibujar notas o seleccionar con un recuadro
                for (m, t, ayuda) in [(0u8, "Dibujar", "Tocar pone notas; arrastrar una nota la mueve"), (1, "Seleccionar", "Arrastra un recuadro para seleccionar notas; tocar una la agrega o la quita")] {
                    if ui.add(egui::Button::selectable(self.roll_modo == m, t)).on_hover_text(ayuda).clicked() {
                        self.roll_modo = m;
                    }
                }
                if filas {
                    ui.end_row();
                }
                ui.label(RichText::new("REJILLA").small().color(DIM)).on_hover_text("Las notas se ponen, se mueven y se alargan de a este tamaño");
                let im = roll_extra::IMANES.iter().find(|x| x.0 == self.roll_iman).map(|x| x.1).unwrap_or("1/16");
                egui::ComboBox::from_id_salt("iman").width(80.0).selected_text(im).show_ui(ui, |ui| {
                    for (v, n) in roll_extra::IMANES {
                        ui.selectable_value(&mut self.roll_iman, v, n);
                    }
                });
                if filas {
                    ui.end_row();
                }
                ui.label(RichText::new("HERRAMIENTA").small().color(DIM));
                egui::ComboBox::from_id_salt("tool").width(190.0).selected_text(CHORDS[self.tool].0).show_ui(ui, |ui| {
                    for (i, (n, _)) in CHORDS.iter().enumerate() {
                        ui.selectable_value(&mut self.tool, i, *n);
                    }
                });
                if filas {
                    ui.end_row();
                }
                ui.label(RichText::new("DURACIÓN").small().color(DIM));
                let lens = [(1, "1/16"), (2, "1/8"), (4, "1/4"), (8, "1/2"), (16, "1 compás")];
                let cur = lens.iter().find(|l| l.0 == self.note_len).map(|l| l.1).unwrap_or("…");
                egui::ComboBox::from_id_salt("len").width(80.0).selected_text(cur).show_ui(ui, |ui| {
                    for (v, n) in lens {
                        ui.selectable_value(&mut self.note_len, v, n);
                    }
                });
                ui.label(RichText::new("VEL").small().color(DIM));
                ui.spacing_mut().slider_width = 70.0;
                ui.add(egui::Slider::new(&mut self.note_vel, 0.1..=1.0).show_value(false));
                if filas {
                    ui.end_row();
                }
                self.scale_picker(ui);
                if filas {
                    ui.end_row();
                }
                if ui.button("Adivinar escala").on_hover_text("Elige la tonalidad y la escala que mejor calzan con las notas del patrón").clicked() {
                    self.adivinar_escala();
                }
                if let Some(id) = rc {
                    self.roll_tools(ui, id);
                }
                if filas {
                    ui.end_row();
                }
                // zoom de lado y de alto
                ui.label(RichText::new("ANCHO").small().color(DIM));
                if ui.small_button("−").on_hover_text("Alejar de lado").clicked() {
                    self.roll_zx = (self.roll_zx / 1.25).max(0.4);
                    self.roll_zoom_manual = true;
                    self.zoom_toque = true;
                }
                if ui.small_button("+").on_hover_text("Acercar de lado").clicked() {
                    self.roll_zx = (self.roll_zx * 1.25).min(3.0);
                    self.roll_zoom_manual = true;
                    self.zoom_toque = true;
                }
                ui.add_sized([46.0, 0.0], egui::Label::new(format!("{:.0}%", self.roll_zx * 100.0)))
                    .on_hover_text(format!("{:.1} puntos por paso", self.cw()));
                if filas {
                    ui.end_row();
                }
                ui.label(RichText::new("ALTO").small().color(DIM));
                if ui.small_button("−").on_hover_text("Filas más bajas").clicked() {
                    self.roll_zy = (self.roll_zy / 1.2).max(0.6);
                }
                if ui.small_button("+").on_hover_text("Filas más altas").clicked() {
                    self.roll_zy = (self.roll_zy * 1.2).min(2.5);
                }
                ui.add_sized([46.0, 0.0], egui::Label::new(format!("{:.0}%", self.roll_zy * 100.0)))
                    .on_hover_text(format!("{:.1} puntos por nota", self.rh()));

                if filas {
                    ui.end_row();
                }
                let mr = self.midi_rec;
                if ui.add(egui::Button::selectable(mr, if mr { "Grabando MIDI" } else { "Grabar MIDI" })).on_hover_text("Dale Play y toca: lo que toques se escribe aquí; con la canción sonando, va al clip de la playlist que está bajo el cabezal").clicked() {
                    self.grabar_midi_alternar();
                }
                self.teclado_pc_boton(ui, 0.0);
                if ui.button("Vaciar").clicked() {
                    if let Some(id) = rc {
                        self.snap();
                        let pid = self.sel_pat;
                        if let Some(p) = self.p.pattern_mut(pid) {
                            p.notes.insert(id, vec![]);
                        }
                        self.send();
                    }
                }
            });
        });
    }

    fn roll_input(&mut self, ui: &Ui, resp: &Response, rect: Rect, kx: f32, ch: u32, steps: u32) {
        let (cw, rh) = (self.cw(), self.rh());
        let gx = rect.left() + KW;
        let at = |p: Pos2| -> (f32, u8) { ((p.x - gx) / cw, (HIGH as i32 - ((p.y - rect.top()) / rh).floor() as i32).clamp(LOW as i32, HIGH as i32) as u8) };
        let pid = self.sel_pat;
        let hit = |ns: &[Note], fx: f32, m: u8| ns.iter().rposition(|n| n.m == m && fx >= n.s as f32 && fx < (n.s + n.l) as f32);
        let on_keys = |p: Pos2| p.x < kx + KW;
        if !self.plat.mobile && ui.input(|i| i.modifiers.ctrl) && self.roll_drag.is_none() && self.roll_marco.is_none() {
            if resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let (fx, m) = at(p);
                    if on_keys(p) {
                        self.piano_clic(ch, m, self.note_vel);
                    } else if let Some(n) = self.p.pattern(pid).and_then(|pp| pp.notes.get(&ch)).and_then(|ns| hit(ns, fx, m).map(|i| ns[i])) {
                        self.preview(ch, n.m, n.v);
                    }
                }
                return;
            }
            if resp.drag_started_by(egui::PointerButton::Primary) {
                return;
            }
        }
        // teclado: escuchar
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if on_keys(p) {
                    self.piano_clic(ch, at(p).1, 0.8);
                    return;
                }
            }
        }
        // menú de la nota: doble clic (PC) o mantener apretada (teléfono)
        let abrir_menu = resp.double_clicked() || (self.plat.mobile && resp.secondary_clicked());
        if abrir_menu {
            if let Some(p) = resp.interact_pointer_pos().filter(|p| !on_keys(*p)) {
                let (fx, m) = at(p);
                let ns = self.p.pattern(pid).and_then(|pp| pp.notes.get(&ch)).cloned().unwrap_or_default();
                if let Some(i) = hit(&ns, fx, m) {
                    self.roll_menu = Some((i, p, ch, 0));
                    return;
                }
            }
        }
        let secundario = egui::PointerButton::Secondary;
        let medio = egui::PointerButton::Middle;
        // PC: cada botón del mouse hace una cosa (sin cambiar de herramienta)
        //  - izquierdo: poner, mover y alargar notas (doble clic: opciones de la nota)
        //  - derecho: borrar la nota (manteniéndolo apretado y pasando por encima, borra varias)
        //  - rueda apretada: elegir notas (clic en una nota la suma o la quita; arrastrar: recuadro)
        if !self.plat.mobile {
            let der = ui.input(|i| i.pointer.button_down(secundario));
            if der && (resp.contains_pointer() || self.roll_borrando) {
                if !self.roll_borrando {
                    self.roll_borrando = true;
                    self.snap();
                }
                if let Some(p) = ui.input(|i| i.pointer.interact_pos()).filter(|p| rect.contains(*p) && !on_keys(*p)) {
                    let (fx, m) = at(p);
                    let borrar = self.p.pattern(pid).and_then(|pp| pp.notes.get(&ch)).and_then(|ns| hit(ns, fx, m));
                    if let Some(i) = borrar {
                        if let Some(ns) = self.p.pattern_mut(pid).and_then(|pp| pp.notes.get_mut(&ch)) {
                            ns.remove(i);
                        }
                        self.roll_sel.clear();
                        self.cmd(Cmd::Project(Box::new(self.p.clone())));
                    }
                }
                return;
            }
            if self.roll_borrando {
                self.roll_borrando = false;
                self.send();
                return;
            }
            let ns = self.p.pattern(pid).and_then(|pp| pp.notes.get(&ch)).cloned().unwrap_or_default();
            if resp.clicked_by(medio) {
                if let Some(p) = resp.interact_pointer_pos() {
                    let (fx, m) = at(p);
                    match hit(&ns, fx, m) {
                        Some(i) => {
                            if !self.roll_sel.remove(&i) {
                                self.roll_sel.insert(i);
                            }
                        }
                        None => self.roll_sel.clear(),
                    }
                }
                return;
            }
            if resp.drag_started_by(medio) {
                if let Some(p) = ui.input(|i| i.pointer.press_origin()).filter(|p| !on_keys(*p)) {
                    self.roll_marco = Some(p);
                }
            }
            if let Some(a) = self.roll_marco {
                if resp.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                    if let Some(b) = ui.input(|i| i.pointer.interact_pos()) {
                        let r = Rect::from_two_pos(a, b);
                        let gx0 = rect.left() + KW;
                        let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.shift);
                        let dentro: Vec<usize> = ns
                            .iter()
                            .enumerate()
                            .filter(|(_, n)| Rect::from_min_size(Pos2::new(gx0 + n.s as f32 * cw, rect.top() + (HIGH.saturating_sub(n.m)) as f32 * rh), Vec2::new(n.l as f32 * cw, rh)).intersects(r))
                            .map(|(i, _)| i)
                            .collect();
                        if !ctrl {
                            self.roll_sel.clear();
                        }
                        self.roll_sel.extend(dentro);
                        self.msg = format!("{} notas elegidas.", self.roll_sel.len());
                    }
                    self.roll_marco = None;
                }
                return;
            }
        }
        // modo seleccionar: recuadro, y tocar una nota la agrega o la quita
        if self.roll_modo == 1 {
            let ns = self.p.pattern(pid).and_then(|pp| pp.notes.get(&ch)).cloned().unwrap_or_default();
            if resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let (fx, m) = at(p);
                    match hit(&ns, fx, m) {
                        Some(i) => {
                            if !self.roll_sel.remove(&i) {
                                self.roll_sel.insert(i);
                            }
                        }
                        None => self.roll_sel.clear(),
                    }
                }
                return;
            }
            if resp.drag_started_by(egui::PointerButton::Primary) {
                if let Some(p) = ui.input(|i| i.pointer.press_origin()).filter(|p| !on_keys(*p)) {
                    let (fx, m) = at(p);
                    match hit(&ns, fx, m) {
                        // arrastrar una nota seleccionada mueve toda la selección
                        Some(i) => {
                            if !self.roll_sel.contains(&i) {
                                self.roll_sel = [i].into_iter().collect();
                            }
                            self.snap();
                            let idx: Vec<usize> = self.roll_sel_validos(ch);
                            let orig = idx.iter().map(|&k| (ns[k].s, ns[k].m)).collect();
                            self.roll_drag = Some(RollDrag::Move { idx, orig, s0: fx.floor() as i32, m0: m as i32 });
                        }
                        None => self.roll_marco = Some(p),
                    }
                }
            }
            if let Some(a) = self.roll_marco {
                if resp.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                    if let Some(b) = ui.input(|i| i.pointer.interact_pos()) {
                        let r = Rect::from_two_pos(a, b);
                        let gx0 = rect.left() + KW;
                        self.roll_sel = ns
                            .iter()
                            .enumerate()
                            .filter(|(_, n)| {
                                let nr = Rect::from_min_size(Pos2::new(gx0 + n.s as f32 * cw, rect.top() + (HIGH.saturating_sub(n.m)) as f32 * rh), Vec2::new(n.l as f32 * cw, rh));
                                nr.intersects(r)
                            })
                            .map(|(i, _)| i)
                            .collect();
                        self.msg = format!("{} notas seleccionadas.", self.roll_sel.len());
                    }
                    self.roll_marco = None;
                }
                return;
            }
        }
        let begin = |this: &mut Self, p: Pos2, dragging: bool| {
            let (fx, m) = at(p);
            if fx < 0.0 || fx >= steps as f32 {
                return;
            }
            this.snap();
            let tool = this.tool;
            let (len, vel) = (this.note_len, this.note_vel);
            let snap_sc = this.scale_snap;
            let proj = if snap_sc { Some(this.p.clone()) } else { None };
            let Some(pp) = this.p.pattern_mut(pid) else { return };
            let ns = pp.notes.entry(ch).or_default();
            if let Some(i) = hit(ns, fx, m) {
                let n = ns[i];
                if dragging {
                    let near_end = fx > (n.s + n.l) as f32 - 0.35;
                    let grupo: Vec<usize> = if this.roll_sel.contains(&i) { let mut v: Vec<usize> = this.roll_sel.iter().copied().filter(|k| *k < ns.len()).collect(); v.sort(); v } else { vec![i] };
                    let orig = grupo.iter().map(|&k| (ns[k].s, ns[k].m)).collect();
                    this.roll_drag = Some(if near_end { RollDrag::Resize { idx: grupo } } else { RollDrag::Move { idx: grupo, orig, s0: fx.floor() as i32, m0: m as i32 } });
                }
                if dragging || this.plat.mobile {
                    if this.roll_escuchar {
                        this.preview(ch, n.m, n.v);
                    }
                }
            } else {
                // la nota nueva cae en el imán
                let iman = this.roll_iman.max(1);
                let s = (fx.floor() as u32) / iman * iman;
                this.roll_sel.clear();
                let start = ns.len();
                let base = proj.as_ref().map(|p| p.snap_scale(m as i32)).unwrap_or(m as i32);
                for d in CHORDS[tool].1 {
                    let mm = proj.as_ref().map(|p| p.snap_scale(base + d)).unwrap_or(base + d);
                    if (LOW as i32..=HIGH as i32).contains(&mm) {
                        ns.push(Note { s, l: len.min(steps - s).max(1), m: mm as u8, v: vel, o: 0.0 });
                    }
                }
                let new: Vec<usize> = (start..ns.len()).collect();
                let ms: Vec<u8> = new.iter().map(|&i| ns[i].m).collect();
                for mm in ms {
                    if this.roll_escuchar {
                        this.preview(ch, mm, vel * 0.8);
                    }
                }
                if dragging {
                    this.roll_drag = Some(RollDrag::Resize { idx: new });
                }
            }
            this.cmd(Cmd::Project(Box::new(this.p.clone())));
        };
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                begin(self, p, false);
                self.send();
            }
        }
        if self.roll_modo != 1 && resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                if !on_keys(p) {
                    begin(self, p, true);
                }
            }
        }
        if let (Some(d), Some(p)) = (&self.roll_drag, resp.interact_pointer_pos()) {
            let (fx, m) = at(p);
            if let Some(ns) = self.p.pattern_mut(pid).and_then(|pp| pp.notes.get_mut(&ch)) {
                match d {
                    RollDrag::Move { idx, orig, s0, m0 } => {
                        // se mueve de a un imán
                        let iman = self.roll_iman.max(1) as i32;
                        let ds = ((fx.floor() as i32 - s0) as f32 / iman as f32).round() as i32 * iman;
                        let dm = m as i32 - m0;
                        for (k, &i) in idx.iter().enumerate() {
                            if let Some(n) = ns.get_mut(i) {
                                n.s = (orig[k].0 as i32 + ds).clamp(0, steps.saturating_sub(n.l) as i32) as u32;
                                n.m = (orig[k].1 as i32 + dm).clamp(LOW as i32, HIGH as i32) as u8;
                            }
                        }
                    }
                    RollDrag::Resize { idx } => {
                        let iman = self.roll_iman.max(1) as f32;
                        for &i in idx {
                            if let Some(n) = ns.get_mut(i) {
                                n.l = ((((fx - n.s as f32) / iman).round() * iman).max(1.0) as u32).min(steps.saturating_sub(n.s).max(1));
                            }
                        }
                    }
                }
            }
            if !resp.drag_stopped() {
                self.cmd(Cmd::Project(Box::new(self.p.clone())));
            }
        }
        if (resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down())) && self.roll_drag.is_some() {
            if let Some(RollDrag::Resize { idx }) = self.roll_drag.take() {
                if let Some(n) = idx.first().and_then(|&i| self.p.pattern(pid)?.notes.get(&ch)?.get(i)) {
                    self.note_len = n.l;
                }
            }
            self.send();
        }
    }

    fn velocity_lane(&mut self, ui: &mut Ui, ch: u32) {
        let cw = self.cw();
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0, BG);
        painter.hline(rect.left()..=rect.right(), rect.top() + 0.5, Stroke::new(2.0, Color32::from_gray(13)));
        let pat = self.cur_pat().clone();
        let gx = rect.left() + KW - self.roll_x;
        let h = rect.height() - 10.0;
        for s in (0..=pat.len_steps()).step_by(spt() as usize) {
            let x = gx + s as f32 * cw;
            if x > rect.left() + KW {
                painter.vline(x, rect.top()..=rect.bottom(), Stroke::new(1.0, if s % spb() == 0 { Color32::from_gray(12) } else { Color32::from_gray(31) }));
            }
        }
        if let Some(ns) = pat.notes.get(&ch) {
            for n in ns {
                let x = gx + n.s as f32 * cw + cw / 2.0;
                if x < rect.left() + KW {
                    continue;
                }
                let top = rect.bottom() - n.v * h;
                painter.vline(x, top..=rect.bottom(), Stroke::new(3.0, c32(pat.color)));
                painter.circle_filled(Pos2::new(x, top), 3.5, c32(pat.color));
            }
        }
        painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(KW, rect.height())), 0, Color32::from_gray(25));
        painter.text(rect.left_top() + Vec2::new(6.0, 8.0), Align2::LEFT_TOP, "FUERZA", FontId::proportional(10.5), DIM);
        painter.text(rect.left_top() + Vec2::new(6.0, 24.0), Align2::LEFT_TOP, "arrastra las
barras", FontId::proportional(9.0), Color32::from_gray(90));
        if resp.drag_started() || resp.clicked() {
            self.snap();
        }
        if resp.dragged() || resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if p.x > rect.left() + KW {
                    let s = ((p.x - gx) / cw).floor() as i64;
                    let v = ((rect.bottom() - p.y) / h).clamp(0.05, 1.0);
                    let pid = self.sel_pat;
                    let mut changed = false;
                    if let Some(ns) = self.p.pattern_mut(pid).and_then(|pp| pp.notes.get_mut(&ch)) {
                        for n in ns.iter_mut().filter(|n| n.s as i64 == s) {
                            n.v = (v * 100.0).round() / 100.0;
                            changed = true;
                        }
                    }
                    if changed {
                        self.msg = format!("Velocidad paso {}: {:.0}%", s + 1, v * 100.0);
                        self.cmd(Cmd::Project(Box::new(self.p.clone())));
                    }
                }
            }
        }
        if resp.drag_stopped() || resp.clicked() {
            self.send();
        }
    }

    // ---------- mixer ----------
    fn mixer(&mut self, ui: &mut Ui) {
        egui::ScrollArea::both().id_salt("mix").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.add_space(6.0);
                let ids: Vec<u32> = self.p.channels.iter().map(|c| c.id).collect();
                for (i, id) in ids.into_iter().enumerate() {
                    self.strip(ui, i, id);
                }
                self.master_strip(ui);
            });
        });
    }

    fn strip(&mut self, ui: &mut Ui, idx: usize, id: u32) {
        let Some(mut c) = self.p.channel(id).cloned() else { return };
        let before = c.clone();
        let mut touched = false;
        let mut started = false;
        let (mut open_eq, mut open_comp, mut open_fx) = (false, false, false);
        let mut open_nn = false;
        Frame::new().fill(Color32::from_gray(25)).stroke(Stroke::new(1.0, Color32::from_gray(13))).corner_radius(6).inner_margin(6).show(ui, |ui| {
            ui.set_width(96.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(&c.name).strong().size(12.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if ui.add(egui::Button::selectable(!eq_is_flat(&c.eq), RichText::new("EQ").size(10.5)).min_size(Vec2::new(40.0, 18.0))).on_hover_text("NN EQ del canal").clicked() {
                        open_eq = true;
                    }
                    if ui.add(egui::Button::selectable(c.comp.on, RichText::new(if c.comp.sc != 0 { "SC" } else { "Comp" }).size(10.5)).min_size(Vec2::new(44.0, 18.0))).on_hover_text("NN Dynamics del canal (y sidechain)").clicked() {
                        open_comp = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let n = c.inserts.len();
                    if ui.add(egui::Button::selectable(n > 0, RichText::new(if n > 0 { format!("FX {n}") } else { "FX".into() }).size(10.5)).min_size(Vec2::new(40.0, 18.0))).on_hover_text("Plugins del canal (CLAP y VST3)").clicked() {
                        open_fx = true;
                    }
                    let has_auto = self.p.autos.iter().any(|a| a.target.channel() == Some(id));
                    ui.menu_button(RichText::new(if has_auto { "Auto*" } else { "Auto" }).size(10.5), |ui| desplazable(ui, |ui| {
                        ui.label(RichText::new("CREAR AUTOMATIZACIÓN").small().color(DIM));
                        self.auto_menu(ui, id);
                    }));
                });
                let ne = c.efectos.len();
                if ui.add(egui::Button::selectable(ne > 0, RichText::new(if ne > 0 { format!("Efectos ({ne})") } else { "Efectos".into() }).size(10.5)).min_size(Vec2::new(87.0, 18.0))).on_hover_text("Chorus, Phaser, Tape Delay, Bitcrusher, Spreader…").clicked() {
                    open_nn = true;
                }
                let mut cutn = ((c.cut / 200.0).ln() / 100f32.ln()).clamp(0.0, 1.0);
                egui::Grid::new(("knobs", id)).spacing(Vec2::new(4.0, 2.0)).show(ui, |ui| {
                    let r = knob(ui, &mut c.hi, -12.0, 12.0, 0.0, "Agudos", |v| format!("{:+.1}", v));
                    started |= r.drag_started();
                    touched |= r.changed();
                    let r = knob(ui, &mut c.lo, -12.0, 12.0, 0.0, "Graves", |v| format!("{:+.1}", v));
                    started |= r.drag_started();
                    touched |= r.changed();
                    ui.end_row();
                    let r = knob(ui, &mut cutn, 0.0, 1.0, 1.0, "Filtro", |v| {
                        let hz = 200.0 * 100f32.powf(v);
                        if hz >= 19_900.0 { "abierto".to_string() } else if hz >= 1000.0 { format!("{:.1}k", hz / 1000.0) } else { format!("{:.0}", hz) }
                    });
                    if r.changed() {
                        c.cut = (200.0 * 100f32.powf(cutn)).round();
                    }
                    started |= r.drag_started();
                    touched |= r.changed();
                    let r = knob(ui, &mut c.rev, 0.0, 1.0, 0.0, "Reverb", |v| format!("{:.0}%", v * 100.0));
                    started |= r.drag_started();
                    touched |= r.changed();
                    ui.end_row();
                    let r = knob(ui, &mut c.dly, 0.0, 0.8, 0.0, "Delay", |v| format!("{:.0}%", v * 100.0));
                    started |= r.drag_started();
                    touched |= r.changed();
                    let r = knob(ui, &mut c.space, 0.0, 1.0, 0.0, "Space", |v| format!("{:.0}%", v * 100.0));
                    started |= r.drag_started();
                    touched |= r.changed();
                    ui.end_row();
                    let r = knob(ui, &mut c.pan, -1.0, 1.0, 0.0, "Paneo", pan_txt);
                    started |= r.drag_started();
                    touched |= r.changed();
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    let r = ui.add_sized([24.0, 130.0], egui::Slider::new(&mut c.vol, 0.0..=1.2).vertical().show_value(false));
                    started |= r.drag_started();
                    touched |= r.changed();
                    meter(ui, Vec2::new(10.0, 130.0), self.meters.get(idx).copied().unwrap_or(0.0));
                });
                let db = if c.vol > 0.0 { format!("{:.1} dB", 20.0 * c.vol.log10()) } else { "-∞".into() };
                ui.label(RichText::new(db).monospace().size(10.0).color(DIM));
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    let m = egui::Button::new(RichText::new("M").size(11.0)).fill(if c.mute { RED } else { PANEL2 }).min_size(Vec2::new(28.0, 20.0));
                    if ui.add(m).on_hover_text("Silenciar").clicked() {
                        c.mute = !c.mute;
                        started = true;
                        touched = true;
                    }
                    let s = egui::Button::new(RichText::new("S").size(11.0).color(if c.solo { Color32::BLACK } else { Color32::WHITE })).fill(if c.solo { Color32::from_rgb(224, 201, 74) } else { PANEL2 }).min_size(Vec2::new(28.0, 20.0));
                    if ui.add(s).on_hover_text("Solo").clicked() {
                        c.solo = !c.solo;
                        started = true;
                        touched = true;
                    }
                });
            });
        });
        if open_nn {
            self.alternar_win(Win::Efectos(id));
        }
        if open_eq {
            self.alternar_win(Win::Eq(Some(id)));
        }
        if open_comp {
            self.alternar_win(Win::Comp(id));
        }
        if open_fx {
            self.alternar_win(Win::Inserts(id));
        }
        if started {
            self.snap();
        }
        if touched {
            let _ = before;
            if let Some(cm) = self.p.channel_mut(id) {
                *cm = c;
            }
            self.send();
        }
    }

    fn master_strip(&mut self, ui: &mut Ui) {
        Frame::new().fill(Color32::from_gray(24)).stroke(Stroke::new(1.0, Color32::from_gray(70))).corner_radius(6).inner_margin(6).show(ui, |ui| {
            ui.set_width(104.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Master").strong().size(12.0));
                egui::Grid::new("mbtn").spacing(Vec2::new(3.0, 3.0)).show(ui, |ui| {
                    for (i, (n, w)) in [("EQ", Win::Eq(None)), ("Dinám.", Win::Dyn), ("Verb", Win::Verb), ("Space", Win::Space), ("Master", Win::Master), ("FX", Win::Inserts(0)), ("Efectos", Win::Efectos(0))].into_iter().enumerate() {
                        if ui.add(egui::Button::new(RichText::new(n).size(10.5)).min_size(Vec2::new(46.0, 18.0))).clicked() {
                            self.alternar_win(w);
                        }
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
                let mut vin = self.p.vinyl;
                let r = knob(ui, &mut vin, 0.0, 1.0, 0.0, "Vinilo", |v| format!("{:.0}%", v * 100.0));
                if r.drag_started() {
                    self.snap();
                }
                if r.changed() {
                    self.p.vinyl = vin;
                    self.send();
                }
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    let mut m = self.p.master;
                    let r = ui.add_sized([24.0, 130.0], egui::Slider::new(&mut m, 0.0..=1.2).vertical().show_value(false));
                    if r.drag_started() {
                        self.snap();
                    }
                    if r.changed() {
                        self.p.master = m;
                        self.send();
                    }
                    meter(ui, Vec2::new(10.0, 130.0), self.mmeter[0]);
                    meter(ui, Vec2::new(10.0, 130.0), self.mmeter[1]);
                });
                ui.label(RichText::new(format!("{:.1} dB", 20.0 * self.p.master.max(1e-4).log10())).monospace().size(10.0).color(DIM));
                ui.label(RichText::new(format!("Comp -{:.1} · Lim -{:.1} dB", self.gr_hold[0], self.gr_hold[1])).small().color(DIM));
                ui.label(RichText::new(self.lufs_text()).monospace().size(11.0).color(ACCENT2));
                if ui.small_button("Auto volumen").clicked() {
                    self.add_auto(AutoTarget::Master);
                }
            });
        });
    }

    // ---------- vistas ----------
    fn view_tabs(&mut self, ui: &mut Ui, compact: bool) {
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let tabs: &[(View, &str)] = if compact {
                &[(View::Playlist, "Playlist"), (View::Rack, "Channel Rack"), (View::Roll, "Piano Roll"), (View::Mixer, "Mixer"), (View::Pads, "Pads")]
            } else {
                &[(View::Rack, "Channel Rack  F1"), (View::Roll, "Piano Roll  F2"), (View::Mixer, "Mixer  F3"), (View::Pads, "Pads  F4")]
            };
            for &(v, n) in tabs {
                let activa = self.view == v || (!compact && v == View::Rack && self.view == View::Playlist);
                // en la PC la pestaña se ve encendida solo si su zona está abierta
                let sel = activa && (compact || self.ver_vista);
                let r = pestana_metal(ui, sel, n, if compact { 0.0 } else { 130.0 });
                if v == View::Mixer {
                    self.tut_mark("mixer", r.rect);
                }
                if v == View::Pads {
                    self.tut_mark("pads", r.rect);
                }
                if r.clicked() {
                    if compact && self.view == v && v != View::Playlist {
                        // teléfono: tocar otra vez la pestaña activa la cierra y vuelve a la Playlist
                        self.view = View::Playlist;
                    } else if compact {
                        self.view = v;
                        if v == View::Roll {
                            self.roll_center = true;
                        }
                    } else {
                        self.alternar_vista(v);
                    }
                }
            }
            if compact && pestana_metal(ui, false, "MixEngine", 0.0).clicked() {
                self.alternar_mix();
            }
            if compact && pestana_metal(ui, false, "Laboratorio", 0.0).clicked() {
                self.alternar_lab();
            }
            if compact && pestana_metal(ui, false, "Video", 0.0).clicked() {
                self.alternar_video();
            }
        });
    }

    /// Pestaña o tecla F1/F2/F3/F4: si esa vista ya está abierta abajo, se cierra la zona (en la PC);
    /// si no, se abre con esa vista.
    fn alternar_vista(&mut self, v: View) {
        // con las teclas el cambio es instantáneo (sin animación)
        self.vista_por_tecla = true;
        let actual = if self.view == View::Playlist { View::Rack } else { self.view };
        if !self.plat.mobile && self.ver_vista && actual == v {
            self.ver_vista = false;
        } else {
            if v == View::Roll && self.view != View::Roll {
                self.vista_antes_roll = self.view;
            }
            self.view = v;
            self.ver_vista = true;
            if v == View::Roll {
                self.roll_center = true;
            }
        }
        self.vista_prev = self.view;
    }

    fn show_view(&mut self, ui: &mut Ui, v: View) {
        match v {
            View::Playlist => self.playlist(ui),
            View::Rack => self.rack(ui),
            View::Roll => self.roll(ui),
            View::Mixer => self.mixer(ui),
            View::Pads => self.pads(ui),
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        let chica = self.plat.mobile || ui.available_width() < 1100.0;
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(6.0);
                // la marca siempre a la vista, en la esquina
                ui.label(RichText::new(concat!("NoName Studio ", env!("CARGO_PKG_VERSION"))).size(11.5).strong().color(Color32::from_gray(207)));
                if let Some(t) = &self.logo {
                    ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::splat(15.0)));
                }
                ui.add_space(10.0);
                // en pantallas chicas solo lo esencial
                if !chica {
                    if let Some(a) = &self.audio {
                        ui.label(RichText::new(format!("Audio: {} · {} Hz", a.device, a.sr)).size(11.0).color(DIM));
                    }
                }
                let bars = self.p.song_bars();
                let secs = bars as f64 * spb() as f64 * self.p.step_secs();
                let info = if chica { format!("{}:{:02} · {}", secs as u32 / 60, secs as u32 % 60, self.p.key_label()) } else { format!("Patrón: {} · Canción: {} compases ({}:{:02}) · {}", self.cur_pat().name, bars, secs as u32 / 60, secs as u32 % 60, self.p.key_label()) };
                ui.label(RichText::new(info).size(12.0).color(ACCENT2));
                #[cfg(not(target_os = "android"))]
                if !chica {
                    if let Some(m) = &self.midi_conn {
                        ui.label(RichText::new(format!("MIDI: {}", m.name)).size(11.0).color(DIM));
                    }
                }
                // el mensaje usa lo que queda y se corta con «…» si no entra
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&self.msg).size(12.0).color(DIM)).truncate());
                });
            });
        });
    }

    fn run_autotest(&mut self, ctx: &egui::Context) {
        let Some(t) = &mut self.autotest else { return };
        t.frame += 1;
        let f = t.frame;
        if f == 1 {
            self.tut = None;
            if self.p.song_bars() == 0 {
                self.p = Project::demo();
                self.fix_selection();
                self.send();
            }
        }
        match f {
            5 => self.play(0),
            40 => self.view = View::Roll,
            70 => self.view = View::Mixer,
            100 => {
                self.stop();
                self.start_export(Format::Mp3);
            }
            _ => {}
        }
        if f > 100 && self.job.is_none() {
            let log = self.autotest.as_ref().map(|t| t.log.join("\n")).unwrap_or_default();
            let _ = std::fs::write(self.plat.data_dir.join("autotest.log"), format!("ok frames={f}\naudio={}\n{log}\n", self.audio.as_ref().map(|a| a.device.clone()).unwrap_or_else(|| format!("ERROR {:?}", self.audio_err))));
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for StudioApp {
    /// Prueba: NN_CLICS="x,y@segundos;x,y@segundos" hace clics de mentira (sin mover el mouse real) en
    /// esos puntos de la ventana cuando pasan esos segundos desde que abrió la app. «r» delante
    /// (r300,200@5) es clic derecho; «x,y>x2,y2@s» arrastra de un punto al otro.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        use std::sync::{Mutex, OnceLock};
        type Clic = (Pos2, f64, bool, Pos2);
        static CLICS: OnceLock<Option<Mutex<(Instant, Vec<Clic>, usize, u8)>>> = OnceLock::new();
        let Some(m) = CLICS.get_or_init(|| {
            let t = std::env::var("NN_CLICS").ok()?;
            let v = t
                .split(';')
                .filter_map(|c| {
                    let (p, s) = c.split_once('@')?;
                    let p = p.trim();
                    let (der, p) = match p.strip_prefix('r') {
                        Some(r) => (true, r),
                        None => (false, p),
                    };
                    let punto = |q: &str| -> Option<Pos2> {
                        let (x, y) = q.split_once(',')?;
                        Some(Pos2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
                    };
                    let (a, b) = match p.split_once('>') {
                        Some((a, b)) => (punto(a)?, punto(b)?),
                        None => (punto(p)?, punto(p)?),
                    };
                    Some((a, s.trim().parse().ok()?, der, b))
                })
                .collect();
            Some(Mutex::new((Instant::now(), v, 0, 0)))
        }) else {
            return;
        };
        let Ok(mut g) = m.lock() else { return };
        let (t0, lista, i, paso) = &mut *g;
        let Some(&(pos, s, der, hasta)) = lista.get(*i) else { return };
        // la app se queda quieta sin eventos: un hilo la despierta mientras falten clics
        static DESPERTAR: std::sync::Once = std::sync::Once::new();
        DESPERTAR.call_once(|| {
            let c = _ctx.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(40));
                c.request_repaint();
            });
        });
        if t0.elapsed().as_secs_f64() < s {
            return;
        }
        // un paso por cuadro: llegar, apretar, ir hasta el destino (si es arrastre) y soltar
        let boton = if der { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
        let ev = match *paso {
            0 => egui::Event::PointerMoved(pos),
            1 => egui::Event::PointerButton { pos, button: boton, pressed: true, modifiers: Default::default() },
            2..=9 => egui::Event::PointerMoved(pos + (hasta - pos) * ((*paso - 1) as f32 / 8.0)),
            _ => egui::Event::PointerButton { pos: hasta, button: boton, pressed: false, modifiers: Default::default() },
        };
        raw.events.push(ev);
        *paso += 1;
        if *paso > 10 {
            *paso = 0;
            *i += 1;
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.maximized && !self.plat.mobile {
            self.maximized = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        self.poll_export();
        self.vigilar_toma();
        self.compartir_paso(&ctx);
        self.actualizacion_paso();
        self.poll_tune();
        self.autosave();
        self.files_poll();
        self.teclas_int_paso(&ctx);
        self.teclado_pc_paso(&ctx);
        self.progresion_paso(&ctx);
        self.zoom_sync();
        self.instrumento_sync();
        self.auto_vivo_paso();
        // el compás activo es el del proyecto abierto (al abrir, deshacer o cambiar de proyecto)
        if medidas_compas(self.p.compas.0, self.p.compas.1) != (spb(), spt()) {
            self.p.aplicar_compas();
        }
        // el micrófono del afinador y de la prueba de latencia se suelta al cerrar su ventana
        if self.afinador.is_some() && !self.wins.contains(&Win::Afinador) {
            self.afinador = None;
        }
        if self.latencia.is_some() && !self.wins.contains(&Win::Latencia) {
            self.latencia = None;
        }
        self.files_sync();
        self.midi_poll();
        self.poll_master();
        self.version_tick();
        self.handle_dropped(&ctx);
        if self.plugins_poll() || self.master_job.is_some() || !self.pending.is_empty() || self.rec_track.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        let lu = self.status.lufs();
        for k in 0..3 {
            if self.playing() {
                self.lufs_hold[k] = lu[k];
            }
        }
        if self.playing() {
            self.tpeak_hold = f32::from_bits(self.status.tpeak.load(Ordering::Relaxed));
        }
        self.load_hold = f32::from_bits(self.status.load.load(Ordering::Relaxed));
        // reconectar solo si el audio o el micrófono se cortaron (como mucho una vez por segundo)
        if self.reconexion.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            if self.status.audio_caido.swap(false, Ordering::Relaxed) {
                self.reconexion = Some(Instant::now());
                self.reiniciar_audio();
                self.msg = "Se reconectó el audio.".into();
            }
            if self.status.mic_caido.swap(false, Ordering::Relaxed) {
                self.reconexion = Some(Instant::now());
                self.mic_mon = None;
                self.escucha_sync();
            }
        }
        if self.reconexion.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        self.status.metro_vol.store(self.settings.metro_vol.to_bits(), Ordering::Relaxed);
        self.status.metro_sonido.store(self.settings.metro_sonido as u32, Ordering::Relaxed);
        self.status.metro_acento.store(self.settings.metro_acento, Ordering::Relaxed);
        self.status.metro_sub.store(self.settings.metro_sub as u32, Ordering::Relaxed);
        // Android: pedir los permisos (micrófono y archivos de audio) al abrir la app
        // (cuando la app está en pantalla: si se pide con el teléfono bloqueado, el aviso se pierde)
        #[cfg(target_os = "android")]
        if !self.permisos_pedidos && self.inicio.elapsed() < Duration::from_millis(1500) {
            // la app solo se redibuja cuando pasa algo: se pide un redibujo para llegar al momento de pedir permisos
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        #[cfg(target_os = "android")]
        if !self.permisos_pedidos && self.inicio.elapsed() >= Duration::from_millis(1500) {
            self.permisos_pedidos = true;
            // al abrir solo el micrófono; el de los archivos se pide al buscar un sonido en el teléfono
            // y las notificaciones (aviso de versiones nuevas; Android 13 o más nuevo)
            let r = audio::pedir_permisos(&["android.permission.RECORD_AUDIO", "android.permission.POST_NOTIFICATIONS"]);
            if r.starts_with("error") {
                self.msg = format!("No se pudieron pedir los permisos: {r}");
            } else {
                self.mic_esperando = Some(Instant::now());
            }
        }
        // sin el permiso del micrófono la app no sigue
        #[cfg(target_os = "android")]
        if let Some(t0) = self.mic_esperando {
            ctx.request_repaint_after(Duration::from_millis(400));
            if audio::permiso_concedido("android.permission.RECORD_AUDIO") {
                self.mic_esperando = None;
            } else if t0.elapsed() > Duration::from_millis(1200) && audio::ventana_con_foco() {
                // el aviso ya se cerró y no se concedió
                audio::cerrar_app();
            }
        }
        let inp = f32::from_bits(self.status.input.swap(0, Ordering::Relaxed));
        self.in_meter = inp.max(self.in_meter * 0.9);
        self.rec_update();
        if let Some(r) = &self.rec {
            if r.started.elapsed().as_secs_f32() >= r.max_s + 0.1 {
                self.rec_stop();
            }
        }
        if self.rec.is_some() || self.tune_busy > 0 {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        self.mix_prueba();
        self.shortcuts(&ctx);
        self.run_autotest(&ctx);
        // vúmetros con caída suave
        for i in 0..self.p.channels.len().min(self.meters.len()) {
            let pk = self.status.meter(i);
            self.meters[i] = pk.max(self.meters[i] * 0.88);
        }
        for k in 0..2 {
            let g = f32::from_bits(self.status.gr[k].load(Ordering::Relaxed)).max(0.0);
            self.gr_hold[k] = g.max(self.gr_hold[k] * 0.93);
        }
        let mp = self.status.master();
        for k in 0..2 {
            self.mmeter[k] = mp[k].max(self.mmeter[k] * 0.88);
        }
        // teléfono: mientras suena o graba la pantalla no se apaga (si se apaga, Android pausa la app y se corta)
        let activo = self.playing() || self.rec_track.is_some() || self.rec.is_some();
        if activo != self.pantalla_on {
            self.pantalla_on = activo;
            #[cfg(target_os = "android")]
            audio::pantalla_encendida(activo);
        }
        // mientras suena: 30 cuadros por segundo (el cabezal y los vúmetros se ven fluidos y gasta la mitad que a 60)
        if self.song_mode && self.playing() {
            // la playlist sigue a la canción: a la tasa de la pantalla se ve fluido (a 30 cuadros, a saltos)
            ctx.request_repaint();
        } else if self.playing() || self.job.is_some() || self.meters.iter().any(|m| *m > 0.001) {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        let compact = self.plat.mobile || ui.available_width() < 900.0;
        if self.view != self.vista_prev {
            if self.view == View::Roll {
                // para el botón «Volver» del Piano Roll
                self.vista_antes_roll = self.vista_prev;
            }
            self.vista_prev = self.view;
            self.ver_vista = true;
        }
        let roll_full = self.roll_es_completo();
        // PC: las pestañas de las vistas siempre en el mismo lugar, arriba de todo
        if !compact {
            egui::Panel::top("vistas").frame(Frame::new().fill(Color32::from_gray(13)).inner_margin(Margin::symmetric(0, 5))).show(ui, |ui| self.barra_vistas(ui));
        }
        let opacidad = self.opacidad_vista(&ctx);
        if self.lab.abierto || self.video.abierto {
            // Laboratorio y Video usan toda la ventana, como MixEngine
            egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(if compact { 4 } else { 8 }))).show(ui, |ui| {
                ui.multiply_opacity(opacidad);
                if self.lab.abierto {
                    self.laboratorio(ui)
                } else {
                    self.video_ui(ui)
                }
            });
        } else if self.mix.abierto {
            // MixEngine usa toda la ventana (en la PC queda la franja de las vistas arriba)
            egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(if compact { 4 } else { 8 }))).show(ui, |ui| {
                ui.multiply_opacity(opacidad);
                self.mixengine(ui)
            });
        } else if roll_full {
            egui::CentralPanel::default().frame(Frame::new().fill(PANEL)).show(ui, |ui| {
                ui.multiply_opacity(opacidad);
                self.roll(ui)
            });
        } else {

        egui::Panel::top("top").frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(10, 7))).show(ui, |ui| {
            // barra de arriba en forma de píldora, gris muy oscuro con borde sutil
            Frame::new().fill(Color32::from_gray(20)).stroke(Stroke::new(1.0, Color32::from_gray(38))).corner_radius(99).inner_margin(Margin::symmetric(14, 4)).show(ui, |ui| self.top_bar(ui, compact));
        });
        egui::Panel::bottom("status").frame(Frame::new().fill(Color32::from_gray(15)).inner_margin(Margin::symmetric(4, 3))).show(ui, |ui| self.status_bar(ui));
        // en el teléfono el micrófono usa toda la pantalla y el masterizado va a la derecha: uno a la vez
        // (si quedan los dos abiertos, se cierra el que ya estaba y queda el que acabas de abrir)
        if compact && self.mic_panel && self.mast_panel {
            if self.mic_antes_que_mast {
                self.mic_panel = false;
            } else {
                self.mast_panel = false;
            }
        }
        self.mic_antes_que_mast = self.mic_panel;
        // el masterizado va a la derecha y primero (todo el alto); en la PC el micrófono queda abajo, a su lado
        {
            let mut ver_mast = self.mast_panel;
            let (def, min) = if compact { (300.0, 260.0) } else { (330.0, 290.0) };
            egui::Panel::right("masterizado").default_size(def).min_size(min).frame(Frame::new().fill(PANEL).inner_margin(Margin::same(if compact { 10 } else { 12 })).stroke(Stroke::new(1.0, LINE))).show_collapsible(ui, &mut ver_mast, |ui| self.panel_masterizado(ui));
        }
        if !compact {
            let mut abierto = self.mic_panel;
            egui::Panel::bottom("micro").frame(Frame::new().fill(PANEL).inner_margin(Margin::symmetric(14, 10)).stroke(Stroke::new(1.0, LINE))).show_collapsible(ui, &mut abierto, |ui| {
                // si no entra a lo ancho, se desliza de lado en vez de montarse
                egui::ScrollArea::horizontal().id_salt("micro_pc").auto_shrink([false, true]).show(ui, |ui| self.micro_panel(ui));
            });
            self.mic_panel = abierto && self.mic_panel;
        }
        let mut ver_letras = self.letras_panel;
        egui::Panel::right("letras").default_size(300.0).frame(Frame::new().fill(PANEL).inner_margin(Margin::same(12)).stroke(Stroke::new(1.0, LINE))).show_collapsible(ui, &mut ver_letras, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Letras y notas").strong().size(14.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, Ic::Close, Vec2::new(26.0, 24.0), false, None).on_hover_text("Cerrar").clicked() {
                        self.letras_panel = false;
                    }
                });
            });
            ui.add_space(6.0);
            // arriba: Notas o Letra
            ui.horizontal(|ui| {
                for (i, n) in ["Notas", "Letra"].into_iter().enumerate() {
                    if ui.add(egui::Button::selectable(self.letras_tab == i as u8, n).min_size(Vec2::new(64.0, 26.0))).clicked() {
                        self.letras_tab = i as u8;
                    }
                }
            });
            ui.add_space(6.0);
            if self.letras_tab == 1 {
                self.letra_view(ui);
                return;
            }
            let antes = self.p.letras.len();
            egui::ScrollArea::vertical().show(ui, |ui| {
                let r = ui.add_sized([ui.available_width(), (ui.available_height()).max(200.0)], egui::TextEdit::multiline(&mut self.p.letras).hint_text("Escribe aquí tus ideas o notas…").font(FontId::proportional(14.5)).frame(Frame::NONE));
                if r.gained_focus() {
                    // punto de deshacer antes de escribir: así deshacer otro cambio no borra lo nuevo
                    self.snap();
                }
                if r.changed() || self.p.letras.len() != antes {
                    self.cambios = true;
                }
            });
        });
        self.letras_panel = ver_letras && self.letras_panel;
        if compact && self.mic_panel {
            // en el teléfono el micrófono y NN Tune usan toda la pantalla (se desplaza con el dedo)
            egui::CentralPanel::default().frame(Frame::new().fill(PANEL).inner_margin(Margin::symmetric(10, 8))).show(ui, |ui| {
                egui::ScrollArea::both().id_salt("micro_movil").auto_shrink([false, false]).show(ui, |ui| self.micro_panel(ui));
            });
        } else if compact {
            egui::Panel::top("tabs").frame(Frame::new().fill(Color32::from_gray(18)).inner_margin(Margin::symmetric(0, 4))).show(ui, |ui| self.view_tabs(ui, true));
            let v = self.view;
            egui::CentralPanel::default().frame(Frame::new().fill(PANEL)).show(ui, |ui| self.show_view(ui, v));
        } else if !self.ver_vista {
            // zona de abajo cerrada: la Playlist usa todo el alto
            egui::CentralPanel::default().frame(Frame::new().fill(PANEL)).show(ui, |ui| {
                ui.multiply_opacity(opacidad);
                if self.show_playlist {
                    self.playlist(ui);
                }
            });
        } else {
            if self.show_playlist {
                egui::Panel::top("playlist").resizable(true).default_size(ui.available_height() * 0.4).min_size(120.0).frame(Frame::new().fill(PANEL)).show(ui, |ui| self.playlist(ui));
            }
            let v = if self.view == View::Playlist { View::Rack } else { self.view };
            egui::CentralPanel::default().frame(Frame::new().fill(PANEL)).show(ui, |ui| {
                ui.multiply_opacity(opacidad);
                self.show_view(ui, v)
            });
        }

        }
        self.plugin_windows(&ctx);
        self.avisos_actualizacion(&ctx);
        self.roll_menu_nota(&ctx);
        self.playlist_menu(&ctx);
        self.barra_clip(&ctx);
        self.menu_pista(&ctx);
        self.menu_nueva_pista(&ctx);
        self.prueba_animaciones(&ctx);
        self.aviso_exportado(&ctx);
        self.tarjeta_carga(&ctx);
        self.ventana_renombrar(&ctx);
        self.dialogo_guardar(&ctx);
        self.dialogo_rescate(&ctx);
        self.selector_audio(&ctx);
        if ctx.input(|i| i.viewport().close_requested()) && !self.cerrar_ok && self.cambios && self.settings.preguntar && self.autotest.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pendiente = Some(Pend::Cerrar);
        }
        let nombre = self.proj_path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().trim_end_matches(".json").trim_end_matches(".nns").to_string()).unwrap_or_else(|| self.p.name.clone());
        let titulo = format!("{}{} - NoName Studio", nombre, if self.cambios { " *" } else { "" });
        if titulo != self.titulo {
            self.titulo = titulo.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(titulo));
        }
        // tamaño de la interfaz: se revisa en cada cuadro porque Android lo reinicia al volver a la app
        // en el teléfono la escala nativa (≈2,75) deja todo enorme: se usa el 60 %
        // teléfono: «Normal» es lo que antes era «Muy grande» (0,6 × 1,3); la PC no cambia
        let base = if self.plat.mobile { 0.6 * 1.3 } else { 1.0 };
        let deseado = (self.settings.zoom * base).clamp(0.5, 2.0);
        if (ctx.zoom_factor() - deseado).abs() > 0.001 {
            self.zoom_puesto = self.settings.zoom;
            ctx.set_zoom_factor(deseado);
        }
        // primero se contesta si se recupera el trabajo; el tutorial espera
        if !self.rescate {
            self.tutorial(&ctx);
        }

        // abrir proyecto (Android)
        if let Some(list) = self.open_list.clone() {
            let mut open = true;
            let mut pick = None;
            egui::Window::new("Abrir proyecto").id(egui::Id::new("dlg_abrir")).open(&mut open).collapsible(false).pivot(Align2::CENTER_CENTER).current_pos(pos_dialogo(&ctx, egui::Id::new("dlg_abrir"))).show(&ctx, |ui| {
                if list.is_empty() {
                    ui.label(format!("No hay proyectos guardados en\n{}", self.plat.export_dir.display()));
                }
                for p in &list {
                    if ui.button(p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).clicked() {
                        pick = Some(p.clone());
                    }
                }
            });
            if let Some(p) = pick {
                self.open_path(p);
                open = false;
            }
            if !open {
                self.open_list = None;
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // no perder una toma si se cierra mientras se graba
        if self.rec_track.is_some() {
            self.rec_track_stop();
        }
        if self.rec.is_some() {
            self.rec_stop();
        }
        self.plugins_store_state();
        self.save_settings();
        // cierre normal: la copia de rescate ya no hace falta (si no se contestó la pregunta, se guarda para la próxima)
        if !self.rescate {
            self.borrar_rescate();
        }
        if !self.settings.abrir_ultimo {
            if let Some(j) = &self.job {
                j.cancel.store(true, Ordering::Relaxed);
            }
            return;
        }
        if let Ok(s) = serde_json::to_string(&self.p) {
            let _ = std::fs::write(self.plat.data_dir.join("autosave.json"), s);
        }
        if let Some(j) = &self.job {
            j.cancel.store(true, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy)]
enum Ic {
    Play,
    Pause,
    Stop,
    Metro,
    Gear,
    Close,
    Undo,
    Rec,
    Campana,
}

/// Botón con icono vectorial (no depende de fuentes; se ve igual en Windows y Android).
fn icon_button(ui: &mut Ui, ic: Ic, size: Vec2, selected: bool, fill: Option<Color32>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let base = fill.unwrap_or(if selected { ACCENT } else { PANEL2 });
    let hover = if fill.is_some() || selected { base.gamma_multiply(1.15) } else { Color32::from_gray(56) };
    let bg = lerp_col(base, hover, t);
    let p = ui.painter();
    p.rect_filled(rect, size.y * 0.5, bg);
    // sobre fondo claro (plateado) el ícono va oscuro; sobre fondo oscuro, blanco
    let claro = (bg.r() as u32 * 299 + bg.g() as u32 * 587 + bg.b() as u32 * 114) / 1000 > 150;
    let col = if claro { Color32::from_gray(20) } else if selected || fill.is_some() { Color32::WHITE } else { lerp_col(Color32::from_gray(220), Color32::WHITE, t) };
    draw_icon(p, ic, rect.center(), rect.height().min(rect.width()) * 0.3, col);
    resp
}

/// Mezcla de dos colores (t = 0 → a, t = 1 → b).
fn lerp_col(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

fn draw_icon(p: &egui::Painter, ic: Ic, c: Pos2, s: f32, col: Color32) {
    let st = Stroke::new(1.8, col);
    match ic {
        Ic::Play => {
            p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-s * 0.7, -s), c + Vec2::new(s, 0.0), c + Vec2::new(-s * 0.7, s)], col, Stroke::NONE));
        }
        Ic::Pause => {
            p.rect_filled(Rect::from_center_size(c - Vec2::new(s * 0.45, 0.0), Vec2::new(s * 0.55, s * 1.9)), 1, col);
            p.rect_filled(Rect::from_center_size(c + Vec2::new(s * 0.45, 0.0), Vec2::new(s * 0.55, s * 1.9)), 1, col);
        }
        Ic::Stop => {
            p.rect_filled(Rect::from_center_size(c, Vec2::splat(s * 1.7)), 2, col);
        }
        Ic::Metro => {
            let pts = vec![c + Vec2::new(-s * 0.45, -s), c + Vec2::new(s * 0.45, -s), c + Vec2::new(s * 0.85, s), c + Vec2::new(-s * 0.85, s), c + Vec2::new(-s * 0.45, -s)];
            p.add(egui::Shape::line(pts, st));
            p.line_segment([c + Vec2::new(0.0, s * 0.6), c + Vec2::new(s * 0.55, -s * 0.9)], st);
        }
        Ic::Gear => {
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment([c + d * s * 0.7, c + d * s * 1.05], Stroke::new(2.2, col));
            }
            p.circle_stroke(c, s * 0.62, st);
            p.circle_filled(c, s * 0.22, col);
        }
        Ic::Rec => {
            p.circle_filled(c, s * 0.75, Color32::from_rgb(220, 60, 60));
        }
        Ic::Campana => {
            // cúpula, costados que se abren abajo, borde y badajo
            let mut pts = vec![Pos2::new(c.x - s * 0.95, c.y + s * 0.6), Pos2::new(c.x - s * 0.7, c.y + s * 0.35), Pos2::new(c.x - s * 0.62, c.y - s * 0.15)];
            for k in 0..=10 {
                let a = std::f32::consts::PI * (1.0 + k as f32 / 10.0);
                pts.push(c + Vec2::new(a.cos() * s * 0.62, -s * 0.15 + a.sin() * s * 0.72));
            }
            pts.extend([Pos2::new(c.x + s * 0.62, c.y - s * 0.15), Pos2::new(c.x + s * 0.7, c.y + s * 0.35), Pos2::new(c.x + s * 0.95, c.y + s * 0.6)]);
            pts.push(pts[0]);
            p.add(egui::Shape::line(pts, st));
            p.circle_filled(c + Vec2::new(0.0, s * 0.92), s * 0.22, col);
            p.circle_filled(c + Vec2::new(0.0, -s * 0.98), s * 0.12, col);
        }
        Ic::Close => {
            p.line_segment([c + Vec2::new(-s * 0.7, -s * 0.7), c + Vec2::new(s * 0.7, s * 0.7)], st);
            p.line_segment([c + Vec2::new(-s * 0.7, s * 0.7), c + Vec2::new(s * 0.7, -s * 0.7)], st);
        }
        Ic::Undo => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 + 1.25 * i as f32 / 20.0);
                    c + Vec2::new(a.cos(), a.sin()) * s * 0.85 + Vec2::new(0.0, s * 0.2)
                })
                .collect();
            let tip = pts[0];
            p.add(egui::Shape::line(pts, st));
            p.add(egui::Shape::convex_polygon(vec![tip + Vec2::new(-s * 0.45, -s * 0.1), tip + Vec2::new(s * 0.45, -s * 0.1), tip + Vec2::new(0.0, s * 0.55)], col, Stroke::NONE));
        }
    }
}

fn pan_txt(p: f32) -> String {
    if p.abs() < 0.01 { "C".into() } else if p < 0.0 { format!("I{:.0}", -p * 100.0) } else { format!("D{:.0}", p * 100.0) }
}

/// Perilla giratoria: arrastrar arriba/abajo, doble clic para valor por defecto.
fn knob(ui: &mut Ui, val: &mut f32, min: f32, max: f32, def: f32, label: &str, fmt: impl Fn(f32) -> String) -> Response {
    ui.allocate_ui_with_layout(Vec2::new(46.0, 66.0), Layout::top_down(Align::Center), |ui| {
        ui.set_width(46.0);
        ui.label(RichText::new(label).size(9.5).color(DIM));
        let (rect, mut resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click_and_drag());
        if resp.dragged() {
            let d = resp.drag_delta();
            let nv = (*val + (d.x - d.y) * (max - min) / 160.0).clamp(min, max);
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
        let c = rect.center();
        let r = 12.0;
        p.circle_filled(c, r, Color32::from_gray(19));
        let a0 = std::f32::consts::PI * 0.75;
        let span = std::f32::consts::PI * 1.5;
        let frac = ((*val - min) / (max - min)).clamp(0.0, 1.0);
        let arc = |from: f32, to: f32, col: Color32| {
            let n = 24;
            let pts: Vec<Pos2> = (0..=n).map(|i| {
                let a = from + (to - from) * i as f32 / n as f32;
                c + Vec2::new(a.cos(), a.sin()) * (r - 1.5)
            }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(3.0, col)));
        };
        arc(a0, a0 + span, Color32::from_gray(43));
        // los controles bipolares se pintan desde el centro
        let zero = if min < 0.0 && max > 0.0 { (0.0 - min) / (max - min) } else { 0.0 };
        let (fa, fb) = if frac >= zero { (zero, frac) } else { (frac, zero) };
        if fb - fa > 0.002 {
            arc(a0 + span * fa, a0 + span * fb, ACCENT);
        }
        let a = a0 + span * frac;
        p.line_segment([c, c + Vec2::new(a.cos(), a.sin()) * (r - 4.0)], Stroke::new(2.0, Color32::WHITE));
        ui.label(RichText::new(fmt(*val)).size(9.5).color(ACCENT2));
        resp.on_hover_text(format!("{label} — arrastra para ajustar, doble clic para restablecer"))
    })
    .inner
}

fn meter(ui: &mut Ui, size: Vec2, peak: f32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3, Color32::from_gray(10));
    let db = if peak > 0.0 { 20.0 * peak.log10() } else { -99.0 };
    let f = ((db + 48.0) / 48.0).clamp(0.0, 1.0);
    if f > 0.0 {
        let top = rect.bottom() - rect.height() * f;
        // degradado verde → amarillo → rojo por tramos
        let segs = [(0.0, 0.62, Color32::from_rgb(95, 200, 95)), (0.62, 0.82, Color32::from_rgb(200, 210, 74)), (0.82, 1.0, Color32::from_rgb(224, 90, 74))];
        for (a, b, col) in segs {
            let y0 = rect.bottom() - rect.height() * a;
            let y1 = (rect.bottom() - rect.height() * b).max(top);
            if y1 < y0 {
                p.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), y1), Pos2::new(rect.right(), y0)), 1, col);
            }
        }
    }
}

fn draw_pattern_preview(p: &egui::Painter, r: Rect, pat: &Pattern) {
    let steps = pat.len_steps() as f32;
    let sw = r.width() / steps;
    let col = lerp_col(c32(pat.color), Color32::WHITE, 0.25);
    let all: Vec<&Note> = pat.notes.values().flatten().collect();
    if !all.is_empty() {
        let lo = all.iter().map(|n| n.m).min().unwrap() as f32;
        let hi = all.iter().map(|n| n.m).max().unwrap() as f32;
        let rg = (hi - lo).max(6.0);
        for n in all {
            let y = r.bottom() - 3.0 - (n.m as f32 - lo) / rg * (r.height() - 6.0);
            p.rect_filled(Rect::from_min_size(Pos2::new(r.left() + n.s as f32 * sw, y - 1.0), Vec2::new((n.l as f32 * sw - 1.0).max(2.0), 3.0)), 1, col);
        }
    } else {
        let filas = pat.steps.len().max(1) as f32;
        let alto = ((r.height() - 4.0) / filas).clamp(2.0, 6.0);
        for (row, a) in pat.steps.values().enumerate() {
            for (i, v) in a.iter().enumerate() {
                if *v > 0.0 {
                    p.rect_filled(Rect::from_min_size(Pos2::new(r.left() + i as f32 * sw, r.top() + 2.0 + row as f32 * (alto + 1.0)), Vec2::new((sw - 1.0).max(2.0), alto)), 1, col.gamma_multiply(0.5 + 0.5 * v));
                }
            }
        }
    }
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    // el diamante de NoName Studio, con su fondo transparente, tal cual
    let img = image::load_from_memory(crate::ICON_PNG).ok()?.to_rgba8();
    let img = image::imageops::resize(&img, 128, 128, image::imageops::FilterType::Lanczos3);
    let ci = egui::ColorImage::from_rgba_unmultiplied([128, 128], &img.into_raw());
    Some(ctx.load_texture("logo", ci, egui::TextureOptions::LINEAR))
}

fn setup_style(ctx: &egui::Context, mobile: bool) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.faint_bg_color = PANEL;
    v.extreme_bg_color = Color32::from_gray(13);
    // lo elegido: píldora blanca con letra oscura
    v.selection.bg_fill = Color32::from_gray(244);
    v.selection.stroke = Stroke::new(1.0, Color32::from_gray(21));
    v.hyperlink_color = ACCENT2;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_gray(213));
    v.widgets.inactive.bg_fill = PANEL2;
    v.widgets.inactive.weak_bg_fill = PANEL2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(37));
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::from_gray(213));
    v.widgets.hovered.weak_bg_fill = Color32::from_gray(40);
    v.widgets.hovered.bg_fill = Color32::from_gray(40);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_gray(85));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    // sin crecer al pasar el mouse ni al apretar: ese medio píxel de golpe se veía como un tic
    v.widgets.hovered.expansion = 0.0;
    v.widgets.active.expansion = 0.0;
    v.widgets.open.expansion = 0.0;
    v.widgets.active.weak_bg_fill = Color32::from_gray(65);
    v.widgets.active.bg_fill = Color32::from_gray(65);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.open.weak_bg_fill = Color32::from_gray(40);
    // botones, menús y campos en forma de píldora
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(99);
    }
    v.widgets.noninteractive.corner_radius = CornerRadius::same(10);
    v.window_corner_radius = CornerRadius::same(16);
    v.menu_corner_radius = CornerRadius::same(14);
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_shadow = egui::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(150) };
    v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) };
    v.slider_trailing_fill = true;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(7.0, 5.0);
        s.spacing.button_padding = Vec2::new(11.0, 5.0);
        s.spacing.slider_rail_height = 5.0;
        // transiciones suaves (paneles, hover, menús)
        s.animation_time = 0.16;
        if mobile {
            s.spacing.interact_size.y = 30.0;
        }
    });
}

// ============================ metal líquido ============================

/// Contorno de una píldora (rectángulo con extremos redondos) como puntos, en orden.
fn contorno_pildora(r: Rect, n: usize) -> Vec<Pos2> {
    let rad = (r.height() * 0.5).min(r.width() * 0.5);
    let (cd, ci) = (Pos2::new(r.right() - rad, r.center().y), Pos2::new(r.left() + rad, r.center().y));
    let mut v = Vec::with_capacity(2 * n + 2);
    for i in 0..=n {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / n as f32;
        v.push(cd + Vec2::new(a.cos(), a.sin()) * rad);
    }
    for i in 0..=n {
        let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / n as f32;
        v.push(ci + Vec2::new(a.cos(), a.sin()) * rad);
    }
    v
}

/// Píldora rellena con un color por punto (abanico desde el centro).
fn pildora_mesh(p: &egui::Painter, r: Rect, centro: Color32, color: impl Fn(Pos2) -> Color32) {
    let pts = contorno_pildora(r, 20);
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.center(), centro);
    for q in &pts {
        m.colored_vertex(*q, color(*q));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(m));
}

/// Brillo del metal líquido en un punto: bandas diagonales que se mueven con el tiempo.
fn brillo_metal(q: Pos2, r: Rect, t: f32) -> Color32 {
    let u = ((q.x - r.left()) + (q.y - r.top()) * 1.6) / r.width().max(1.0);
    let b = 0.5 + 0.5 * (u * std::f32::consts::TAU * 1.6 - t * 1.7).sin();
    let b2 = 0.5 + 0.5 * (u * std::f32::consts::TAU * 3.3 + t * 1.1 + 1.3).sin();
    let v = (b * 0.7 + b2 * 0.3).powf(1.6);
    let g = 70.0 + 185.0 * v;
    // un toque de rojo y azul en los brillos, como el reflejo del metal
    let rojo = if v > 0.65 { 14.0 * (v - 0.65) / 0.35 } else { 0.0 };
    let azul = if v < 0.35 { 12.0 * (0.35 - v) / 0.35 } else { 0.0 };
    Color32::from_rgb((g + rojo).min(255.0) as u8, g as u8, (g + azul).min(255.0) as u8)
}

/// Botón principal de metal líquido: borde cromado animado, interior negro y onda al hacer clic.
fn boton_metal(ui: &mut Ui, texto: &str, tam: Vec2) -> Response {
    let (r, resp) = ui.allocate_exact_size(tam, Sense::click());
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let ctx = ui.ctx().clone();
    let ahora = ui.input(|i| i.time);
    let hover = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.25);
    // el metal corre más rápido al pasar el ratón y da un empujón al hacer clic
    let id_clic = resp.id.with("clic");
    if resp.clicked() {
        let pos = resp.interact_pointer_pos().unwrap_or(r.center());
        ctx.data_mut(|d| d.insert_temp(id_clic, (ahora, pos)));
    }
    let clic: Option<(f64, Pos2)> = ctx.data(|d| d.get_temp(id_clic));
    let empuje = clic.map(|(t0, _)| (1.0 - ((ahora - t0) / 0.3) as f32).clamp(0.0, 1.0)).unwrap_or(0.0);
    let id_fase = resp.id.with("fase");
    let (fase_ant, t_ant): (f32, f64) = ctx.data(|d| d.get_temp(id_fase)).unwrap_or((0.0, ahora));
    let vel = 1.0 * hover + 2.4 * empuje;
    let fase = fase_ant + ((ahora - t_ant) as f32).min(0.1) * vel;
    ctx.data_mut(|d| d.insert_temp(id_fase, (fase, ahora)));
    let apretado = resp.is_pointer_button_down_on();
    let r = if apretado { r.shrink(1.0).translate(Vec2::new(0.0, 1.0)) } else { r };
    let p = ui.painter();
    // sombra suave
    p.rect_filled(r.translate(Vec2::new(0.0, 3.0)).expand(1.0), 99, Color32::from_black_alpha(if apretado { 40 } else { 90 }));
    // borde de metal y el interior negro con degradado
    pildora_mesh(p, r, Color32::from_gray(150), |q| brillo_metal(q, r, fase));
    let dentro = r.shrink(2.5);
    let (arriba, alto) = (dentro.top(), dentro.height().max(1.0));
    pildora_mesh(p, dentro, Color32::from_gray(14), |q| lerp_col(Color32::from_gray(34), Color32::from_gray(0), ((q.y - arriba) / alto).clamp(0.0, 1.0)));
    // onda del clic
    if let Some((t0, pos)) = clic {
        let k = ((ahora - t0) / 0.6) as f32;
        if k < 1.0 {
            let pc = p.with_clip_rect(dentro);
            pc.circle_filled(pos, 10.0 + 50.0 * k, Color32::from_white_alpha((70.0 * (1.0 - k)) as u8));
        }
    }
    let tinta = lerp_col(Color32::from_gray(176), Color32::WHITE, hover);
    p.text(r.center() + Vec2::new(0.0, 0.5), Align2::CENTER_CENTER, texto, FontId::proportional(14.0), tinta);
    let activo = hover > 0.0 || empuje > 0.0 || apretado || clic.is_some_and(|(t0, _)| ahora - t0 < 0.7);
    if activo {
        ctx.request_repaint_after(Duration::from_millis(16));
    }
    // en reposo el metal queda quieto: redibujar toda la ventana solo para moverlo gastaría procesador
    resp
}

/// Pestaña con el estilo metálico: la elegida en degradado plateado, las otras gris oscuro.
fn pestana_metal(ui: &mut Ui, sel: bool, texto: &str, ancho_min: f32) -> Response {
    let galley = ui.painter().layout_no_wrap(texto.to_string(), FontId::proportional(13.5), Color32::WHITE);
    let tam = Vec2::new((galley.size().x + 28.0).max(ancho_min), 30.0);
    let (r, resp) = ui.allocate_exact_size(tam, Sense::click());
    let t = ui.ctx().animate_bool_with_time(resp.id.with("sel"), sel, 0.3);
    let p = ui.painter();
    let base = if resp.hovered() { Color32::from_gray(40) } else { Color32::from_gray(30) };
    p.rect_filled(r, 99, base);
    if t > 0.01 {
        // degradado plateado en diagonal (claro arriba a la izquierda, oscuro abajo a la derecha)
        let w = r.width() + r.height();
        pildora_mesh(p, r, Color32::from_gray(130).gamma_multiply(t), |q| {
            let u = (((q.x - r.left()) + (q.y - r.top())) / w).clamp(0.0, 1.0);
            let g = if u < 0.5 { 180.0 - 120.0 * u } else { 120.0 - 80.0 * (u - 0.5) };
            Color32::from_gray(g as u8).gamma_multiply(t)
        });
    }
    p.text(r.center(), Align2::CENTER_CENTER, texto, FontId::proportional(13.5), lerp_col(Color32::from_gray(200), Color32::WHITE, t));
    resp
}

/// Posición de un cuadro de diálogo: siempre al centro real de la pantalla (en el teléfono el tamaño de
/// la interfaz cambia después de abrir, por eso no basta con calcularlo una vez) hasta que lo arrastras;
/// desde ahí se queda donde lo dejaste.
pub(super) fn pos_dialogo(ctx: &egui::Context, id: egui::Id) -> Pos2 {
    let movido = id.with("movido_por_usuario");
    if ctx.is_being_dragged(id.with("move")) {
        ctx.data_mut(|d| d.insert_temp(movido, true));
    }
    let centro = ctx.content_rect().center();
    if ctx.data(|d| d.get_temp::<bool>(movido)).unwrap_or(false) {
        ctx.memory(|m| m.area_rect(id)).map(|r| r.center()).unwrap_or(centro)
    } else {
        centro
    }
}

/// Contenido de un menú que se puede deslizar (con el dedo o la rueda) si no entra en la pantalla.
fn desplazable<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    let alto = (ui.ctx().content_rect().height() - 70.0).max(140.0);
    egui::ScrollArea::vertical().max_height(alto).auto_shrink([true, true]).show(ui, f).inner
}

/// Abre el Explorador de Windows en la carpeta de `ruta`, con el archivo ya marcado; si es una
/// carpeta (stems), la abre. La ruta va entre comillas *después* de «/select,»: si se pasa todo
/// como un solo argumento, Rust lo encierra entero entre comillas cuando la ruta tiene espacios y
/// el Explorador no lo entiende (abría Documentos en vez de la carpeta de la canción).
#[cfg(windows)]
fn abrir_en_explorador(ruta: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let ruta = std::path::absolute(ruta).unwrap_or_else(|_| ruta.to_path_buf());
    let texto = ruta.display().to_string().replace('/', "\\");
    let mut cmd = std::process::Command::new("explorer");
    if ruta.is_dir() {
        cmd.raw_arg(format!("\"{texto}\""));
    } else if ruta.exists() {
        cmd.raw_arg(format!("/select,\"{texto}\""));
    } else if let Some(padre) = ruta.parent() {
        cmd.raw_arg(format!("\"{}\"", padre.display().to_string().replace('/', "\\")));
    }
    let _ = cmd.spawn();
}

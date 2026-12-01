//! Separar una canción y recrearla en el proyecto.
//!
//! Motores (del mejor al más liviano):
//! - **Máxima calidad (PC)**: la voz con Mel-Band RoFormer (`vocals_mel_band_roformer`, el modelo de
//!   voz con mejor SDR de la lista de audio-separator) y después los instrumentos del instrumental
//!   con Demucs `htdemucs_ft` (o `htdemucs_6s` para 6 pistas). Corre en tu PC con Python y el paquete
//!   `audio-separator`; los modelos se bajan la primera vez.
//! - **Rápida (PC)**: un solo paso de Demucs (`htdemucs` o `htdemucs_6s`).
//! - **Clásica (PC y teléfono)**: el Splitter sin inteligencia artificial de `analisis::separar`.
//!
//! Al terminar, con «Recrear la canción»: el proyecto toma el tempo exacto y la tonalidad de la
//! canción, cada pista separada queda en su propia pista de la Playlist alineada al compás, y
//! (opcional) se arma un patrón «Recreación» con la batería, el bajo, los acordes y la melodía de
//! la voz tocados por los instrumentos del estudio.
use super::*;
use crate::analisis::{self, Separar};
use crate::media::{self, Buf};
use crate::recrear::{self, Recreacion};
use std::io::{BufRead, Read};
use std::sync::atomic::AtomicU8;
use std::sync::Mutex;

/// Script de Python que corre audio-separator (se escribe en la carpeta de datos).
const SCRIPT: &str = r#"
import sys, os, re, logging, traceback
entrada, salida, modelos, calidad, pistas = sys.argv[1:6]
# si NoName Studio se cierra (aunque sea de golpe), este proceso también termina
if len(sys.argv) > 6 and os.name == "nt":
    import threading, time, ctypes
    def vigilar(pid):
        k = ctypes.windll.kernel32
        h = k.OpenProcess(0x00100000, False, pid)
        if not h:
            os._exit(3)
        k.WaitForSingleObject(h, 0xFFFFFFFF)
        os._exit(3)
    threading.Thread(target=vigilar, args=(int(sys.argv[6]),), daemon=True).start()
os.makedirs(salida, exist_ok=True)
os.makedirs(modelos, exist_ok=True)
try:
    from audio_separator.separator import Separator
except Exception as e:
    print("ERROR No se pudo cargar audio-separator: %s" % e, flush=True)
    sys.exit(2)
CONOCIDOS = ["vocals", "instrumental", "drums", "bass", "guitar", "piano", "other"]
def tipo(f):
    # la segunda etapa repite el nombre de la primera: vale el último que aparece
    for t in reversed(re.findall(r"\(([^()]+)\)", os.path.basename(f))):
        t = t.strip().lower()
        if t in CONOCIDOS:
            return t
    return None
def correr(modelo, archivo, etapa, total, texto):
    partes = 4 if modelo == "htdemucs_ft.yaml" else 1
    print("ETAPA %d %d %d %s" % (etapa, total, partes, texto), flush=True)
    sep = Separator(log_level=logging.WARNING, model_file_dir=modelos, output_dir=salida, output_format="WAV")
    sep.load_model(model_filename=modelo)
    res = {}
    for f in sep.separate(archivo):
        p = f if os.path.isabs(f) else os.path.join(salida, f)
        t = tipo(p)
        if t:
            res[t] = p
    return res
try:
    seis = pistas == "6"
    if calidad in ("max", "alta"):
        total = 1 if pistas == "2" else 2
        r = correr("vocals_mel_band_roformer.ckpt", entrada, 1, total, "Separando la voz con Mel-Band RoFormer")
        voz = r.get("vocals")
        inst = r.get("other") or r.get("instrumental")
        if not voz or not inst:
            raise RuntimeError("el modelo de voz no devolvió las dos pistas")
        print("ARCHIVO vocals %s" % voz, flush=True)
        if pistas == "2":
            print("ARCHIVO instrumental %s" % inst, flush=True)
        else:
            modelo = "htdemucs_6s.yaml" if seis else ("htdemucs_ft.yaml" if calidad == "max" else "htdemucs.yaml")
            r2 = correr(modelo, inst, 2, 2, "Separando los instrumentos con Demucs")
            for t, p in r2.items():
                if t != "vocals":
                    print("ARCHIVO %s %s" % (t, p), flush=True)
    else:
        modelo = "htdemucs_6s.yaml" if seis else "htdemucs.yaml"
        r = correr(modelo, entrada, 1, 1, "Separando con Demucs")
        for t, p in r.items():
            print("ARCHIVO %s %s" % (t, p), flush=True)
    print("LISTO", flush=True)
except Exception as e:
    traceback.print_exc()
    print("ERROR %s" % e, flush=True)
    sys.exit(1)
"#;

/// Nombre en español de cada pista.
fn nombre_pista(t: &str) -> &'static str {
    match t {
        "vocals" => "Voz",
        "instrumental" => "Instrumental",
        "drums" => "Batería",
        "bass" => "Bajo",
        "guitar" => "Guitarra",
        "piano" => "Piano",
        _ => "Otros",
    }
}

/// Un trabajo en marcha.
pub(super) struct Trabajo {
    pub progreso: Arc<AtomicU32>,
    pub etapa: Arc<Mutex<String>>,
    pub cancelar: Arc<AtomicBool>,
    pub inicio: Instant,
}

/// Lo que vuelve del hilo.
pub(super) struct Separado {
    pub cancion: String,
    /// (tipo, archivo guardado, audio)
    pub pistas: Vec<(String, String, Buf)>,
    /// pistas casi en silencio que se saltaron
    pub vacias: Vec<String>,
    pub recreacion: Option<Recreacion>,
    pub motor: String,
}

/// Pistas que dejó la última separación (para escuchar las separadas o la recreación).
#[derive(Clone, Default)]
pub(super) struct Resumen {
    pub pistas: Vec<u32>,
    pub recreacion: Option<u32>,
    pub texto: String,
}

/// Estado de la ventana.
pub(super) struct Separador {
    pub archivo: Option<PathBuf>,
    pub clip: Option<u32>,
    /// 2, 4 o 6 pistas
    pub pistas: u8,
    /// 0 = máxima, 1 = alta, 2 = rápida (las tres con IA), 3 = clásica
    pub calidad: u8,
    /// duración de la canción elegida (para calcular cuánto tarda)
    pub duracion: Option<f32>,
    pub recrear: bool,
    pub instrumentos: bool,
    /// 0 = revisando, 1 = instalado, 2 = falta audio-separator, 3 = no hay Python
    pub ia: Arc<AtomicU8>,
    pub revisado: bool,
    pub trabajo: Option<Trabajo>,
    /// instalación en marcha: última línea y si terminó (Some(true) = bien)
    pub instalando: Option<(Arc<Mutex<String>>, Arc<Mutex<Option<bool>>>)>,
    pub resumen: Option<Resumen>,
}

impl Default for Separador {
    fn default() -> Self {
        Separador {
            archivo: None,
            clip: None,
            pistas: 4,
            calidad: if cfg!(target_os = "android") { 3 } else { 1 },
            duracion: None,
            recrear: true,
            instrumentos: true,
            ia: Arc::new(AtomicU8::new(0)),
            revisado: false,
            trabajo: None,
            instalando: None,
            resumen: None,
        }
    }
}

/// Comando de Python sin ventana negra.
#[cfg(not(target_os = "android"))]
fn python() -> std::process::Command {
    let mut c = std::process::Command::new("python");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Volumen medio en dB.
fn rms_db(b: &Buf) -> f32 {
    let n = b.data.len().max(1) as f32;
    let r = (b.data.iter().map(|v| v * v).sum::<f32>() / n).sqrt();
    20.0 * r.max(1e-9).log10()
}

/// Suma varias pistas (para la armonía o el instrumental).
fn sumar(bufs: &[&Buf]) -> Option<Buf> {
    let primero = bufs.first()?;
    let mut data = vec![0f32; bufs.iter().map(|b| b.data.len()).max().unwrap_or(0)];
    for b in bufs {
        if b.ch != primero.ch {
            continue;
        }
        for (a, v) in data.iter_mut().zip(&b.data) {
            *a += v;
        }
    }
    Some(Buf { ch: primero.ch, sr: primero.sr, data })
}

/// Corre la separación con IA. Devuelve (tipo, ruta) de cada pista.
#[cfg(not(target_os = "android"))]
fn separar_ia(datos: &Path, entrada: &Path, calidad: &str, pistas: u8, t: &Trabajo) -> Result<Vec<(String, PathBuf)>, String> {
    let carpeta = datos.join("separador");
    let _ = std::fs::create_dir_all(&carpeta);
    let script = carpeta.join("separar.py");
    std::fs::write(&script, SCRIPT).map_err(|e| e.to_string())?;
    let salida = carpeta.join("salida");
    let _ = std::fs::remove_dir_all(&salida);
    // los modelos pesan más de 1 GB: van en la carpeta local (no en la que se sincroniza con el perfil)
    let modelos = std::env::var("NN_MODELOS")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("LOCALAPPDATA").map(|l| PathBuf::from(l).join("NoName Studio").join("modelos")))
        .unwrap_or_else(|_| datos.join("modelos"));
    let mut hijo = python()
        .arg("-u")
        .arg(&script)
        .arg(entrada)
        .arg(&salida)
        .arg(&modelos)
        .arg(calidad)
        .arg(pistas.to_string())
        .arg(std::process::id().to_string())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("no se pudo abrir Python: {e}"))?;
    // la barrita de avance de cada etapa llega por stderr (« 45%|████»)
    let etapa_n = Arc::new(AtomicU32::new(1));
    let etapa_total = Arc::new(AtomicU32::new(1));
    // cada etapa puede tener varias barritas (htdemucs_ft corre 4 modelos): se cuentan
    let partes = Arc::new(AtomicU32::new(1));
    let barra = Arc::new(AtomicU32::new(0));
    let (pa, ba) = (partes.clone(), barra.clone());
    let mut err = hijo.stderr.take().ok_or("sin stderr")?;
    let (prog, en, et) = (t.progreso.clone(), etapa_n.clone(), etapa_total.clone());
    let errores = Arc::new(Mutex::new(String::new()));
    let errores2 = errores.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut linea = String::new();
        let mut ultimo = 0u32;
        while let Ok(n) = err.read(&mut buf) {
            if n == 0 {
                break;
            }
            for ch in String::from_utf8_lossy(&buf[..n]).chars() {
                if ch == '\r' || ch == '\n' {
                    if let Some(i) = linea.find('%') {
                        let num: String = linea[..i].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
                        if let Ok(p) = num.parse::<u32>() {
                            if p + 50 < ultimo {
                                ba.fetch_add(1, Ordering::Relaxed);
                            }
                            ultimo = p;
                            let (a, b) = (en.load(Ordering::Relaxed).max(1), et.load(Ordering::Relaxed).max(1));
                            let (k, n) = (ba.load(Ordering::Relaxed), pa.load(Ordering::Relaxed).max(1));
                            let en_etapa = ((k.min(n - 1) * 1000 + p.min(100) * 10) / n).min(999);
                            let total = ((a - 1) * 1000 + en_etapa) / b;
                            prog.store(total.min(999), Ordering::Relaxed);
                        }
                    } else if !linea.trim().is_empty() {
                        if let Ok(mut e) = errores2.lock() {
                            e.push_str(&linea);
                            e.push('\n');
                            let largo = e.len();
                            if largo > 4000 {
                                e.drain(..largo - 4000);
                            }
                        }
                    }
                    linea.clear();
                } else {
                    linea.push(ch);
                }
            }
        }
    });
    let out = hijo.stdout.take().ok_or("sin stdout")?;
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for l in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            let _ = tx.send(l);
        }
    });
    let mut archivos = vec![];
    let mut error = None;
    loop {
        while let Ok(l) = rx.try_recv() {
            if let Some(r) = l.strip_prefix("ETAPA ") {
                let mut it = r.splitn(4, ' ');
                let a: u32 = it.next().and_then(|x| x.parse().ok()).unwrap_or(1);
                let b: u32 = it.next().and_then(|x| x.parse().ok()).unwrap_or(1);
                let c: u32 = it.next().and_then(|x| x.parse().ok()).unwrap_or(1);
                etapa_n.store(a, Ordering::Relaxed);
                etapa_total.store(b, Ordering::Relaxed);
                partes.store(c, Ordering::Relaxed);
                barra.store(0, Ordering::Relaxed);
                t.progreso.store((a - 1) * 1000 / b.max(1), Ordering::Relaxed);
                if let Ok(mut e) = t.etapa.lock() {
                    *e = format!("{} ({a} de {b}) · la primera vez baja el modelo", it.next().unwrap_or(""));
                }
            } else if let Some(r) = l.strip_prefix("ARCHIVO ") {
                if let Some((tipo, ruta)) = r.split_once(' ') {
                    archivos.push((tipo.to_string(), PathBuf::from(ruta)));
                }
            } else if let Some(r) = l.strip_prefix("ERROR ") {
                error = Some(r.to_string());
            }
        }
        if t.cancelar.load(Ordering::Relaxed) {
            let _ = hijo.kill();
            let _ = hijo.wait();
            return Err("cancelado".into());
        }
        match hijo.try_wait() {
            Ok(Some(estado)) => {
                // lo último que quedó en el canal
                std::thread::sleep(Duration::from_millis(100));
                while let Ok(l) = rx.try_recv() {
                    if let Some(r) = l.strip_prefix("ARCHIVO ") {
                        if let Some((tipo, ruta)) = r.split_once(' ') {
                            archivos.push((tipo.to_string(), PathBuf::from(ruta)));
                        }
                    } else if let Some(r) = l.strip_prefix("ERROR ") {
                        error = Some(r.to_string());
                    }
                }
                if !estado.success() || archivos.is_empty() {
                    let detalle = errores.lock().map(|e| e.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").to_string()).unwrap_or_default();
                    return Err(error.unwrap_or(detalle));
                }
                return Ok(archivos);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

impl StudioApp {
    /// Abre la ventana (con un clip ya elegido, si viene del menú del clip).
    pub(super) fn abrir_separador(&mut self, clip: Option<u32>) {
        if let Some(id) = clip {
            self.separador.clip = clip;
            self.separador.archivo = None;
            self.separador.duracion = self.p.audio_clip(id).and_then(|c| self.wave_peaks.get(c.file()).map(|w| w.1));
        }
        self.open_win(Win::Separador);
    }

    /// Revisa (en otro hilo) si audio-separator está instalado.
    fn separador_revisar(&mut self) {
        self.separador.revisado = true;
        #[cfg(not(target_os = "android"))]
        {
            let ia = self.separador.ia.clone();
            ia.store(0, Ordering::Relaxed);
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                let r = python().args(["-c", "import importlib.util,sys;sys.exit(0 if importlib.util.find_spec('audio_separator') else 1)"]).status();
                ia.store(
                    match r {
                        Ok(s) if s.success() => 1,
                        Ok(_) => 2,
                        Err(_) => 3,
                    },
                    Ordering::Relaxed,
                );
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            });
        }
        #[cfg(target_os = "android")]
        self.separador.ia.store(3, Ordering::Relaxed);
    }

    /// Instala audio-separator con pip (lo pide el usuario con el botón).
    #[cfg(not(target_os = "android"))]
    fn separador_instalar(&mut self) {
        let linea = Arc::new(Mutex::new("Empezando…".to_string()));
        let fin = Arc::new(Mutex::new(None));
        self.separador.instalando = Some((linea.clone(), fin.clone()));
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let hijo = python().args(["-m", "pip", "install", "audio-separator[cpu]", "audioread"]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn();
            let ok = match hijo {
                Ok(mut h) => {
                    if let Some(out) = h.stdout.take() {
                        for l in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                            if let Ok(mut x) = linea.lock() {
                                *x = l.chars().take(90).collect();
                            }
                            if let Some(c) = &ctx {
                                c.request_repaint();
                            }
                        }
                    }
                    h.wait().map(|s| s.success()).unwrap_or(false)
                }
                Err(_) => false,
            };
            if let Ok(mut f) = fin.lock() {
                *f = Some(ok);
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    /// Empieza a separar.
    pub(super) fn separador_empezar(&mut self) {
        let datos = self.plat.data_dir.clone();
        let ruta = if let Some(a) = &self.separador.archivo {
            Some(a.clone())
        } else {
            self.separador.clip.and_then(|id| self.p.audio_clip(id)).and_then(|c| media::resolve(&datos, c.file()))
        };
        let Some(ruta) = ruta else {
            self.msg = "Elige primero una canción.".into();
            return;
        };
        let t = Trabajo { progreso: Arc::new(AtomicU32::new(0)), etapa: Arc::new(Mutex::new("Leyendo la canción…".into())), cancelar: Arc::new(AtomicBool::new(false)), inicio: Instant::now() };
        let hilo = Trabajo { progreso: t.progreso.clone(), etapa: t.etapa.clone(), cancelar: t.cancelar.clone(), inicio: t.inicio };
        self.separador.trabajo = Some(t);
        self.separador.resumen = None;
        let (calidad, pistas, recrear) = (self.separador.calidad, self.separador.pistas, self.separador.recrear);
        let tx = self.file_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = separar_todo(&datos, &ruta, calidad, pistas, recrear, &hilo);
            let _ = tx.send(FileMsg::Separado(r));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    /// Llegó el resultado: pistas a la Playlist, tempo y tono, y la recreación.
    pub(super) fn separado_listo(&mut self, r: Result<Separado, String>) {
        self.separador.trabajo = None;
        let s = match r {
            Ok(s) => s,
            Err(e) => {
                self.msg = if e == "cancelado" { "Separación cancelada.".into() } else { format!("No se pudo separar: {e}") };
                return;
            }
        };
        self.snap();
        let alinear = self.separador.recrear && s.recreacion.as_ref().and_then(|r| r.pulso).is_some();
        let mut off = 0.0;
        let mut extra = String::new();
        if alinear {
            let rec = s.recreacion.as_ref().unwrap();
            let p = rec.pulso.unwrap();
            if self.p.compas != (4, 4) {
                self.p.cambiar_compas(4, 4);
            }
            self.p.bpm = p.bpm;
            off = p.inicio;
            if let Some((k, menor)) = rec.tono {
                self.p.key = k;
                self.p.scale = if menor { 1 } else { 0 };
            }
            extra = format!(" · {:.2} bpm · {}", p.bpm, self.p.key_label());
        }
        let ss = self.p.step_secs() as f32;
        // las pistas nuevas van debajo de todo lo que ya hay
        let usada = self
            .p
            .playlist
            .iter()
            .map(|c| c.track + 1)
            .chain(self.p.audio_clips.iter().map(|c| c.track + 1))
            .chain(self.p.autos.iter().map(|c| c.track + 1))
            .max()
            .unwrap_or(0);
        let mut resumen = Resumen::default();
        let mut track = usada;
        for (tipo, archivo, buf) in s.pistas.into_iter() {
            let secs = buf.secs();
            self.registrar(&archivo, buf);
            let ch = self.p.new_id();
            let mut canal = Channel::new(ch, Inst::Audio);
            canal.name = nombre_pista(&tipo).to_string();
            let canal_id = if self.p.channels.len() < crate::engine::MAX_CH {
                self.p.channels.push(canal);
                ch
            } else {
                self.p.channels.iter().find(|c| c.inst == Inst::Audio).map(|c| c.id).unwrap_or(ch)
            };
            self.ensure_tracks(track + 1);
            self.p.tracks[track as usize] = nombre_pista(&tipo).to_string();
            let len = (((secs - off).max(0.1)) / ss).ceil().max(1.0) as u32;
            let id = self.p.new_id();
            self.p.audio_clips.push(AudioClip { id, ch: canal_id, track, start: 0, len, off, takes: vec![archivo], active: 0, gain: 1.0, pitch: 0.0, bpm: 0.0, fade_in: 0.0, fade_out: 0.0, reverse: false });
            resumen.pistas.push(track);
            track += 1;
        }
        // recreación con los instrumentos del estudio
        if alinear && self.separador.instrumentos {
            if let Some(rec) = &s.recreacion {
                let t = track;
                if self.recreacion_a_patron(rec, t) {
                    self.p.pista_mut(t as usize).mute = true;
                    resumen.recreacion = Some(t);
                }
            }
        }
        let acordes = s.recreacion.as_ref().map(|r| r.nombres_acordes.iter().take(8).cloned().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        resumen.texto = format!(
            "«{}» separada con {}: {} pistas{}{}{}",
            s.cancion,
            s.motor,
            resumen.pistas.len(),
            extra,
            if s.vacias.is_empty() { String::new() } else { format!(" · sin sonido (no se pusieron): {}", s.vacias.join(", ")) },
            if acordes.is_empty() { String::new() } else { format!(" · acordes: {acordes}…") }
        );
        self.msg = resumen.texto.clone();
        self.separador.resumen = Some(resumen);
        self.song_mode = true;
        self.play_from = 0;
        self.send();
    }

    /// Arma el patrón «Recreación» (batería, bajo, acordes y melodía) en la pista `t`. false si no había nada.
    fn recreacion_a_patron(&mut self, rec: &Recreacion, t: u32) -> bool {
        if rec.bombo.iter().chain(&rec.caja).chain(&rec.hihat).all(|v| *v == 0.0) && rec.bajo.is_empty() && rec.acordes.is_empty() && rec.melodia.is_empty() {
            return false;
        }
        let pid = self.p.new_id();
        let bars = (rec.pasos / 16).max(1);
        let mut pat = Pattern { id: pid, name: "Recreación".into(), bars, color: [255, 160, 60], steps: Default::default(), notes: Default::default(), audio: Default::default() };
        let mut canal = |app: &mut StudioApp, inst: Inst, nombre: &str| -> Option<u32> {
            if app.p.channels.len() >= crate::engine::MAX_CH {
                return None;
            }
            let id = app.p.new_id();
            let mut c = Channel::new(id, inst);
            c.name = nombre.to_string();
            app.p.channels.push(c);
            Some(id)
        };
        let n = (bars * 16) as usize;
        for (golpes, inst, nombre) in [(&rec.bombo, Inst::Kick, "Bombo (recreado)"), (&rec.caja, Inst::Snare, "Caja (recreada)"), (&rec.hihat, Inst::Hat, "Hi-hat (recreado)")] {
            if golpes.iter().any(|v| *v > 0.0) {
                if let Some(id) = canal(self, inst, nombre) {
                    let mut v = golpes.clone();
                    v.resize(n, 0.0);
                    pat.steps.insert(id, v);
                }
            }
        }
        for (notas, inst, nombre) in [(&rec.bajo, Inst::Bass, "Bajo (recreado)"), (&rec.acordes, Inst::Rhodes, "Acordes (recreados)"), (&rec.melodia, Inst::Bell, "Melodía de la voz")] {
            if !notas.is_empty() {
                if let Some(id) = canal(self, inst, nombre) {
                    pat.notes.insert(id, notas.iter().filter(|x| (x.s as usize) < n).map(|x| Note { s: x.s, l: x.l.min(n as u32 - x.s).max(1), m: x.m, v: x.v, o: 0.0 }).collect());
                }
            }
        }
        // los canales de batería que no tocan en este patrón quedan con pasos vacíos
        for c in &self.p.channels {
            if c.inst.is_drum() && !pat.steps.contains_key(&c.id) {
                pat.steps.insert(c.id, vec![0.0; n]);
            }
        }
        self.p.patterns.push(pat);
        self.ensure_tracks(t + 1);
        self.p.tracks[t as usize] = "Recreación".into();
        self.p.playlist.push(Clip { track: t, bar: 0, pat: pid, off: 0 });
        true
    }

    /// Qué se escucha: 0 = las pistas separadas, 1 = la recreación, 2 = las dos.
    fn separador_escuchar(&mut self, modo: u8) {
        let Some(r) = self.separador.resumen.clone() else { return };
        for t in &r.pistas {
            self.p.pista_mut(*t as usize).mute = modo == 1;
        }
        if let Some(t) = r.recreacion {
            self.p.pista_mut(t as usize).mute = modo == 0;
        }
        self.send();
    }

    /// Ventana «Separar y recrear una canción».
    pub(super) fn separador_window(&mut self, ui: &mut Ui) {
        let movil = self.plat.mobile;
        ui.set_width(if movil { 340.0 } else { 460.0 });
        if !self.separador.revisado {
            self.separador_revisar();
        }
        let alto = if movil { 36.0 } else { 28.0 };
        // ---- trabajando
        if let Some(t) = &self.separador.trabajo {
            let p = t.progreso.load(Ordering::Relaxed) as f32 / 1000.0;
            let etapa = t.etapa.lock().map(|e| e.clone()).unwrap_or_default();
            let seg = t.inicio.elapsed().as_secs();
            ui.label(RichText::new(etapa).strong());
            ui.add(egui::ProgressBar::new(p).show_percentage().animate(true));
            ui.label(RichText::new(format!("{}:{:02} · en la PC sin tarjeta de video puede tardar varios minutos por canción; puedes seguir usando el estudio.", seg / 60, seg % 60)).small().color(DIM));
            if ui.add(egui::Button::new("Cancelar").min_size(Vec2::new(0.0, alto))).clicked() {
                t.cancelar.store(true, Ordering::Relaxed);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(250));
            return;
        }
        // ---- canción
        ui.label(RichText::new("CANCIÓN").small().color(DIM));
        let nombre = if let Some(a) = &self.separador.archivo {
            a.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
        } else if let Some(c) = self.separador.clip.and_then(|id| self.p.audio_clip(id)) {
            format!("Clip: {}", c.file())
        } else {
            "Ninguna elegida".into()
        };
        ui.label(RichText::new(nombre).strong());
        ui.horizontal_wrapped(|ui| {
            #[cfg(not(target_os = "android"))]
            if ui.add(egui::Button::new("Elegir archivo…").min_size(Vec2::new(0.0, alto))).clicked() {
                if let Some(p) = self.pick_audio() {
                    self.separador.duracion = media::decode(&p).ok().map(|b| b.secs());
                    self.separador.archivo = Some(p);
                    self.separador.clip = None;
                }
            }
            let clips: Vec<(u32, String)> = self.p.audio_clips.iter().map(|c| (c.id, c.file().to_string())).collect();
            if !clips.is_empty() {
                egui::ComboBox::from_id_salt("sep_clip").width(170.0).selected_text("…o un clip de la Playlist").show_ui(ui, |ui| {
                    for (id, f) in clips {
                        if ui.selectable_label(self.separador.clip == Some(id), f.clone()).clicked() {
                            self.separador.clip = Some(id);
                            self.separador.archivo = None;
                            self.separador.duracion = self.wave_peaks.get(&f).map(|w| w.1);
                        }
                    }
                });
            }
        });
        ui.add_space(6.0);
        // ---- calidad
        ui.label(RichText::new("MOTOR").small().color(DIM));
        let ia = self.separador.ia.load(Ordering::Relaxed);
        // veces la duración de la canción que tarda cada motor en esta PC (medido con un procesador
        // sin tarjeta de video)
        const VECES: [f32; 4] = [9.8, 5.3, 1.7, 0.05];
        let opciones: [(&str, &str); 4] = [
            ("Máxima", "Voz con Mel-Band RoFormer y los instrumentos con Demucs afinado (htdemucs_ft): lo más limpio, pero lo más lento"),
            ("Alta", "Voz con Mel-Band RoFormer y los instrumentos con Demucs: casi igual de limpia y tarda la mitad"),
            ("Rápida", "Un solo paso de Demucs: la voz queda un poco menos limpia"),
            ("Clásica", "Sin inteligencia artificial: al instante, pero con más mezcla entre pistas"),
        ];
        ui.horizontal_wrapped(|ui| {
            for (i, (n, a)) in opciones.iter().enumerate() {
                let disponible = i == 3 || (ia == 1 && !movil);
                let r = ui.add_enabled(disponible, egui::Button::selectable(self.separador.calidad == i as u8, *n).min_size(Vec2::new(0.0, alto))).on_hover_text(*a);
                if r.clicked() {
                    self.separador.calidad = i as u8;
                }
            }
        });
        if self.separador.calidad < 3 && ia != 1 {
            self.separador.calidad = 3;
        }
        if let Some(d) = self.separador.duracion {
            let min = (d * VECES[self.separador.calidad as usize] / 60.0).ceil().max(1.0);
            let txt = if self.separador.calidad == 3 { "Tarda unos segundos.".to_string() } else { format!("Para esta canción ({}:{:02}): unos {min:.0} minutos (la primera vez, más: baja el modelo).", d as u32 / 60, d as u32 % 60) };
            ui.label(RichText::new(txt).small().color(DIM));
        }
        #[cfg(not(target_os = "android"))]
        match ia {
            0 => {
                ui.label(RichText::new("Revisando si el separador con IA está instalado…").small().color(DIM));
                ui.ctx().request_repaint_after(Duration::from_millis(300));
            }
            1 => {}
            _ => {
                let txt = if ia == 3 { "Para la separación con IA hace falta Python (python.org) y el paquete audio-separator." } else { "El separador con IA (audio-separator) no está instalado." };
                ui.label(RichText::new(txt).small().color(ACCENT2));
                if let Some((linea, fin)) = self.separador.instalando.clone() {
                    let terminado = fin.lock().ok().and_then(|f| *f);
                    match terminado {
                        None => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new(linea.lock().map(|l| l.clone()).unwrap_or_default()).small());
                            });
                        }
                        Some(ok) => {
                            self.separador.instalando = None;
                            self.msg = if ok { "Separador con IA instalado.".into() } else { "No se pudo instalar el separador con IA (revisa tu conexión y que Python esté instalado).".into() };
                            self.separador_revisar();
                        }
                    }
                } else if ia == 2 && ui.add(egui::Button::new("Instalar el separador con IA (baja unos 300 MB de Internet)").min_size(Vec2::new(0.0, alto))).clicked() {
                    self.separador_instalar();
                }
            }
        }
        ui.add_space(6.0);
        ui.label(RichText::new("PISTAS").small().color(DIM));
        ui.horizontal_wrapped(|ui| {
            for (n, txt, ayuda) in [(2u8, "2: voz e instrumental", "Para karaoke o un a capela"), (4, "4: voz, batería, bajo y otros", "Lo más usado"), (6, "6: + guitarra y piano", "Solo con IA; la guitarra y el piano son las menos limpias")] {
                let ok = n != 6 || self.separador.calidad < 3;
                if ui.add_enabled(ok, egui::Button::selectable(self.separador.pistas == n, txt).min_size(Vec2::new(0.0, alto))).on_hover_text(ayuda).clicked() {
                    self.separador.pistas = n;
                }
            }
        });
        if self.separador.pistas == 6 && self.separador.calidad == 3 {
            self.separador.pistas = 4;
        }
        ui.add_space(6.0);
        ui.checkbox(&mut self.separador.recrear, "Recrear la canción en el proyecto").on_hover_text("Toma el tempo exacto y la tonalidad de la canción y deja cada pista alineada al compás");
        ui.add_enabled_ui(self.separador.recrear, |ui| {
            ui.checkbox(&mut self.separador.instrumentos, "Tocarla también con los instrumentos del estudio").on_hover_text("Arma un patrón «Recreación» con la batería en pasos, el bajo, los acordes y la melodía de la voz como notas que puedes editar");
        });
        ui.add_space(8.0);
        let hay = self.separador.archivo.is_some() || self.separador.clip.is_some();
        if ui.add_enabled(hay, egui::Button::new(RichText::new("Separar").strong()).min_size(Vec2::new(ui.available_width(), alto + 6.0))).clicked() {
            self.separador_empezar();
        }
        // ---- después de separar
        if let Some(r) = self.separador.resumen.clone() {
            ui.add_space(8.0);
            ui.separator();
            ui.label(RichText::new(&r.texto).small());
            if r.recreacion.is_some() {
                ui.label(RichText::new("ESCUCHAR").small().color(DIM));
                ui.horizontal_wrapped(|ui| {
                    if ui.add(egui::Button::new("Pistas separadas").min_size(Vec2::new(0.0, alto))).on_hover_text("La canción original, pista por pista").clicked() {
                        self.separador_escuchar(0);
                    }
                    if ui.add(egui::Button::new("Recreación").min_size(Vec2::new(0.0, alto))).on_hover_text("La canción tocada por los instrumentos del estudio").clicked() {
                        self.separador_escuchar(1);
                    }
                    if ui.add(egui::Button::new("Las dos").min_size(Vec2::new(0.0, alto))).clicked() {
                        self.separador_escuchar(2);
                    }
                });
            }
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Para práctica, estudio o uso personal: no publiques las pistas sin permiso de quien tiene los derechos de la canción.").small().color(DIM));
    }
}

/// Todo el trabajo pesado (en otro hilo).
fn separar_todo(datos: &Path, ruta: &Path, calidad: u8, pistas: u8, recrear: bool, t: &Trabajo) -> Result<Separado, String> {
    let set = |txt: &str| {
        if let Ok(mut e) = t.etapa.lock() {
            *e = txt.to_string();
        }
    };
    let mezcla = media::decode(ruta)?;
    let cancion = ruta.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Canción".into());
    let mut crudas: Vec<(String, Buf)> = vec![];
    let motor;
    if calidad < 3 {
        #[cfg(not(target_os = "android"))]
        {
            let carpeta = datos.join("separador");
            let _ = std::fs::create_dir_all(&carpeta);
            let entrada = carpeta.join("entrada.wav");
            media::write_wav(&entrada, &mezcla).map_err(|e| e.to_string())?;
            let archivos = separar_ia(datos, &entrada, ["max", "alta", "rapida"][calidad as usize], pistas, t)?;
            set("Leyendo las pistas separadas…");
            for (tipo, p) in archivos {
                crudas.push((tipo, media::decode(&p)?));
            }
            // rápida con 2 pistas: el instrumental es la suma de lo que no es voz
            if pistas == 2 && !crudas.iter().any(|c| c.0 == "instrumental") {
                let resto: Vec<&Buf> = crudas.iter().filter(|c| c.0 != "vocals").map(|c| &c.1).collect();
                if let Some(s) = sumar(&resto) {
                    crudas.retain(|c| c.0 == "vocals");
                    crudas.push(("instrumental".into(), s));
                }
            }
            motor = ["IA (Mel-Band RoFormer + Demucs ft)", "IA (Mel-Band RoFormer + Demucs)", "IA (Demucs)"][calidad as usize];
        }
        #[cfg(target_os = "android")]
        {
            return Err("la separación con IA es solo para la PC".into());
        }
    } else {
        set("Separando (clásico, sin IA)…");
        let modo = if pistas == 2 { Separar::Dos } else { Separar::Cuatro };
        let prog = t.progreso.clone();
        let res = analisis::separar(&mezcla, modo, &mut |f| prog.store((f * 1000.0) as u32, Ordering::Relaxed));
        let tipos: &[&str] = if pistas == 2 { &["vocals", "instrumental"] } else { &["vocals", "drums", "bass", "other"] };
        for (tp, b) in tipos.iter().zip(res) {
            crudas.push((tp.to_string(), b));
        }
        motor = "el separador clásico";
    }
    if t.cancelar.load(Ordering::Relaxed) {
        return Err("cancelado".into());
    }
    // orden de siempre y fuera las que no suenan
    let orden = ["vocals", "drums", "bass", "guitar", "piano", "other", "instrumental"];
    crudas.sort_by_key(|c| orden.iter().position(|o| *o == c.0).unwrap_or(9));
    let mut vacias = vec![];
    crudas.retain(|(tp, b)| {
        let vacia = rms_db(b) < -50.0;
        if vacia {
            vacias.push(nombre_pista(tp).to_string());
        }
        !vacia
    });
    // recreación
    let recreacion = if recrear {
        set("Escuchando el tempo, los acordes y las notas para recrear la canción…");
        let buscar = |tp: &str| crudas.iter().find(|c| c.0 == tp).map(|c| &c.1);
        let armonia_v: Vec<&Buf> = crudas.iter().filter(|c| matches!(c.0.as_str(), "other" | "guitar" | "piano" | "instrumental")).map(|c| &c.1).collect();
        let armonia = sumar(&armonia_v);
        recrear::recrear(&mezcla, buscar("vocals"), buscar("drums"), buscar("bass"), armonia.as_ref())
    } else {
        None
    };
    // guardar las pistas en la carpeta de audio del estudio
    set("Guardando las pistas…");
    let dir = datos.join("audio");
    let _ = std::fs::create_dir_all(&dir);
    let mut pistas_out = vec![];
    for (tp, b) in crudas {
        let name = super::herramientas_ui::nombre_libre(&dir, &format!("{cancion} - {}", nombre_pista(&tp)));
        media::write_wav(&dir.join(&name), &b).map_err(|e| e.to_string())?;
        pistas_out.push((tp, name, b));
    }
    Ok(Separado { cancion, pistas: pistas_out, vacias, recreacion, motor: motor.to_string() })
}

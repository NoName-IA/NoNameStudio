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
use crate::project::Palabra;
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
    # sin ffmpeg: las pistas se escriben con soundfile (WAV)
    Separator.check_ffmpeg_installed = lambda self: None
except Exception as e:
    print("ERROR No se pudo cargar audio-separator: %s" % e, flush=True)
    sys.exit(2)
# la descarga de cada modelo avisa su avance por stdout («MODELO nombre», «BAJANDO hecho total»)
try:
    import time
    import audio_separator.separator.separator as _modulo
    class _Avance:
        def __init__(self, total=0, **k):
            self.total, self.n, self.t = int(total or 0), 0, 0.0
            print("BAJANDO 0 %d" % self.total, flush=True)
        def update(self, n):
            self.n += n
            if time.time() - self.t > 0.2 or self.n >= self.total:
                self.t = time.time()
                print("BAJANDO %d %d" % (self.n, self.total), flush=True)
        def close(self):
            print("BAJADO", flush=True)
        def __enter__(self):
            return self
        def __exit__(self, *a):
            self.close()
    _modulo.tqdm = _Avance
    _original = Separator.download_file_if_not_exists
    def _bajar(self, url, output_path, *a, **k):
        if not os.path.isfile(output_path):
            print("MODELO %s" % os.path.basename(output_path), flush=True)
        return _original(self, url, output_path, *a, **k)
    Separator.download_file_if_not_exists = _bajar
except Exception:
    pass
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
    sep = Separator(log_level=logging.WARNING, model_file_dir=modelos, output_dir=salida, output_format="WAV", use_soundfile=True)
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

/// Script de Python que lee las notas de las pistas con Basic Pitch (Spotify), con onnxruntime.
const SCRIPT_NOTAS: &str = r#"
import sys, os, logging, warnings
warnings.filterwarnings("ignore")
logging.disable(logging.WARNING)
if os.name == "nt":
    import threading, ctypes
    def vigilar(pid):
        k = ctypes.windll.kernel32
        h = k.OpenProcess(0x00100000, False, pid)
        if not h:
            os._exit(3)
        k.WaitForSingleObject(h, 0xFFFFFFFF)
        os._exit(3)
    threading.Thread(target=vigilar, args=(int(sys.argv[1]),), daemon=True).start()
try:
    from basic_pitch.inference import predict, Model
    from basic_pitch import FilenameSuffix, build_icassp_2022_model_path
    modelo = Model(build_icassp_2022_model_path(FilenameSuffix.onnx))
except Exception as e:
    print("ERROR %s" % e, flush=True)
    sys.exit(2)
for par in sys.argv[2:]:
    tipo, ruta = par.split("=", 1)
    print("ETAPA %s" % tipo, flush=True)
    try:
        if tipo == "vocals":
            _, _, notas = predict(ruta, modelo, minimum_frequency=70.0, maximum_frequency=1200.0)
        else:
            _, _, notas = predict(ruta, modelo)
    except Exception as e:
        print("FALLO %s %s" % (tipo, e), flush=True)
        continue
    for n in notas:
        print("N %s %.4f %.4f %d %.3f" % (tipo, n[0], n[1], int(n[2]), float(n[3])), flush=True)
print("LISTO", flush=True)
"#;

/// Script de Python que escribe la letra de la voz separada con Whisper (faster-whisper) y después ubica
/// cada palabra en el audio con un alineador wav2vec2 del idioma (como WhisperX), para el karaoke. Los
/// modelos se bajan la primera vez.
const SCRIPT_LETRA: &str = include_str!("letra.py");

/// Idiomas que se pueden elegir para la letra (código de Whisper, nombre). Los que no son «Adivinar»
/// evitan que una voz con efectos al comienzo haga creer que la canción es de otro idioma. Español,
/// inglés, portugués, francés, italiano y alemán además tienen alineador (tiempos exactos).
pub(super) const IDIOMAS_LETRA: [(&str, &str); 7] = [
    ("auto", "Adivinar"),
    ("es", "Español"),
    ("en", "Inglés"),
    ("pt", "Portugués"),
    ("fr", "Francés"),
    ("it", "Italiano"),
    ("de", "Alemán"),
];

/// Modelo de Whisper para la letra: «large-v3-turbo» entiende el canto y el rap mucho mejor que «small»
/// (probado con rap en español); en una PC sin tarjeta de video tarda casi el doble de lo que dura la
/// canción. Pesa 1,6 GB y se baja la primera vez.
#[cfg(not(target_os = "android"))]
const MODELO_LETRA: &str = "large-v3-turbo";

/// Escribe la letra de la voz con Whisper. Devuelve el idioma y las líneas con sus palabras (segundos
/// desde el inicio de la canción). La descarga del modelo (la primera vez) se ve en `t.descarga`.
#[cfg(not(target_os = "android"))]
fn leer_letra(datos: &Path, voz: &Buf, idioma_pedido: &str, t: &Trabajo) -> Result<(String, Vec<Vec<Palabra>>), String> {
    let carpeta = datos.join("separador");
    let _ = std::fs::create_dir_all(&carpeta);
    let script = carpeta.join("letra.py");
    std::fs::write(&script, SCRIPT_LETRA).map_err(|e| e.to_string())?;
    let entrada = carpeta.join("letra_voz.wav");
    media::write_wav(&entrada, &Buf { ch: 1, sr: voz.sr, data: voz.mono() }).map_err(|e| e.to_string())?;
    let mut hijo = python()
        .arg("-u")
        .arg(&script)
        .arg(std::process::id().to_string())
        .arg(&entrada)
        .arg(carpeta_modelos(datos))
        .arg(MODELO_LETRA)
        .arg(idioma_pedido)
        .env("PYTHONIOENCODING", "utf-8")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo abrir Python: {e}"))?;
    let out = hijo.stdout.take().ok_or("sin stdout")?;
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for l in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            let _ = tx.send(l);
        }
    });
    let mut idioma = String::new();
    let mut lineas: Vec<Vec<Palabra>> = vec![];
    let mut error = None;
    let mut leer = |l: String| {
        if l == "ETAPA" {
            t.progreso.store(0, Ordering::Relaxed);
            if let Ok(mut e) = t.etapa.lock() {
                *e = "Sacando la letra de tu canción…".into();
            }
        } else if l == "ETAPA2" {
            if let Ok(mut e) = t.etapa.lock() {
                *e = "Afinando el momento exacto de cada palabra…".into();
            }
        } else if let Some(r) = l.strip_prefix("MODELO ") {
            if let Ok(mut d) = t.descarga.lock() {
                *d = Some((r.to_string(), 0, 0, Instant::now()));
            }
        } else if let Some(r) = l.strip_prefix("BAJANDO ") {
            let mut it = r.split(' ');
            let a: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
            let b: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
            if let Ok(mut d) = t.descarga.lock() {
                if let Some(x) = d.as_mut() {
                    x.1 = a;
                    x.2 = b;
                }
            }
        } else if l == "BAJADO" {
            if let Ok(mut d) = t.descarga.lock() {
                *d = None;
            }
        } else if let Some(r) = l.strip_prefix("IDIOMA ") {
            idioma = r.trim().to_string();
        } else if let Some(r) = l.strip_prefix("AVANCE ") {
            if let Ok(p) = r.trim().parse::<u32>() {
                t.progreso.store(p.min(999), Ordering::Relaxed);
            }
        } else if let Some(r) = l.strip_prefix("LINEA ") {
            if let Ok(v) = serde_json::from_str::<Vec<(f32, f32, String)>>(r) {
                let linea: Vec<Palabra> = v.into_iter().map(|(a, b, t)| Palabra { a, b: b.max(a), t }).collect();
                if !linea.is_empty() {
                    lineas.push(linea);
                }
            }
        } else if let Some(r) = l.strip_prefix("ERROR ") {
            error = Some(r.to_string());
        }
    };
    loop {
        while let Ok(l) = rx.try_recv() {
            leer(l);
        }
        if t.cancelar.load(Ordering::Relaxed) {
            let _ = hijo.kill();
            let _ = hijo.wait();
            return Err("cancelado".into());
        }
        match hijo.try_wait() {
            Ok(Some(estado)) => {
                // todo lo que quedó por leer (antes se esperaba 0,1 s y con una letra larga se perdían
                // las últimas líneas): hasta que el lector llegue al final de la salida
                let fin = Instant::now() + Duration::from_secs(5);
                while let Ok(l) = rx.recv_timeout(fin.saturating_duration_since(Instant::now())) {
                    leer(l);
                }
                if let Ok(mut d) = t.descarga.lock() {
                    *d = None;
                }
                if !estado.success() {
                    return Err(error.unwrap_or_else(|| "se cerró sin terminar".into()));
                }
                return Ok((idioma, lineas));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Texto de la letra (una línea por frase) para el panel «Letras y notas».
fn texto_letra(lineas: &[Vec<Palabra>]) -> String {
    lineas.iter().map(|l| l.iter().map(|p| p.t.as_str()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
}

/// Lee las notas de las pistas con Basic Pitch. Devuelve las notas por tipo de pista.
#[cfg(not(target_os = "android"))]
fn leer_notas_ia(datos: &Path, pistas: &[(&str, &Buf)], t: &Trabajo) -> Vec<(String, recrear::NotasIa)> {
    let carpeta = datos.join("separador");
    let _ = std::fs::create_dir_all(&carpeta);
    let script = carpeta.join("notas.py");
    if std::fs::write(&script, SCRIPT_NOTAS).is_err() {
        return vec![];
    }
    let mut c = python();
    c.arg("-u").arg(&script).arg(std::process::id().to_string());
    for (tipo, b) in pistas {
        let ruta = carpeta.join(format!("notas_{tipo}.wav"));
        if media::write_wav(&ruta, b).is_ok() {
            c.arg(format!("{tipo}={}", ruta.display()));
        }
    }
    let Ok(mut hijo) = c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn() else { return vec![] };
    let Some(out) = hijo.stdout.take() else { return vec![] };
    let mut notas: Vec<(String, recrear::NotasIa)> = vec![];
    let total = pistas.len().max(1) as u32;
    let mut hechas = 0u32;
    for l in std::io::BufReader::new(out).lines().map_while(Result::ok) {
        if t.cancelar.load(Ordering::Relaxed) {
            let _ = hijo.kill();
            break;
        }
        if let Some(tipo) = l.strip_prefix("ETAPA ") {
            if let Ok(mut e) = t.etapa.lock() {
                *e = format!("Leyendo las notas con IA (Basic Pitch): {}…", nombre_pista(tipo).to_lowercase());
            }
            t.progreso.store(hechas * 1000 / total, Ordering::Relaxed);
            hechas += 1;
        } else if let Some(r) = l.strip_prefix("N ") {
            let v: Vec<&str> = r.split(' ').collect();
            if v.len() == 5 {
                if let (Ok(a), Ok(b), Ok(m), Ok(f)) = (v[1].parse::<f32>(), v[2].parse::<f32>(), v[3].parse::<u8>(), v[4].parse::<f32>()) {
                    match notas.iter_mut().find(|n| n.0 == v[0]) {
                        Some(n) => n.1.push((a, b, m, f)),
                        None => notas.push((v[0].to_string(), vec![(a, b, m, f)])),
                    }
                }
            }
        }
    }
    let _ = hijo.wait();
    notas
}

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
    /// el modelo de IA que se está bajando (la primera vez): (nombre, bajado, total, cuándo empezó)
    pub descarga: Arc<Mutex<Option<(String, u64, u64, Instant)>>>,
}

/// Una instalación en marcha (Python, el separador con IA o el lector de notas), con lo que se va bajando.
#[derive(Default)]
pub(super) struct Instalacion {
    /// qué se hace ahora («Descargando Python», «Descargando el motor de IA»…)
    pub titulo: Mutex<String>,
    /// el archivo o paquete de ahora, o el error al final
    pub detalle: Mutex<String>,
    pub paso: AtomicU32,
    pub pasos: AtomicU32,
    /// bytes del archivo que se baja ahora y su tamaño (0 = no se sabe / no se baja nada)
    pub bajado: std::sync::atomic::AtomicU64,
    pub total: std::sync::atomic::AtomicU64,
    /// bytes de los archivos ya terminados en este paso, y cuánto se calcula que baja el paso entero
    pub acumulado: std::sync::atomic::AtomicU64,
    pub estimado: std::sync::atomic::AtomicU64,
    /// cuándo empezó el paso (para la velocidad)
    pub desde: Mutex<Option<Instant>>,
    pub fin: Mutex<Option<bool>>,
}

impl Instalacion {
    fn poner(&self, titulo: &str, detalle: &str) {
        if let Ok(mut t) = self.titulo.lock() {
            *t = titulo.to_string();
        }
        if let Ok(mut d) = self.detalle.lock() {
            *d = detalle.to_string();
        }
    }
    /// Empieza un paso nuevo que baja unos `estimado` bytes.
    fn paso_nuevo(&self, n: u32, titulo: &str, estimado: u64) {
        self.paso.store(n, Ordering::Relaxed);
        self.poner(titulo, "");
        for x in [&self.bajado, &self.total, &self.acumulado] {
            x.store(0, Ordering::Relaxed);
        }
        self.estimado.store(estimado, Ordering::Relaxed);
        if let Ok(mut d) = self.desde.lock() {
            *d = Some(Instant::now());
        }
    }
    /// Terminó de bajar el archivo de ahora.
    fn archivo_listo(&self) {
        let t = self.total.swap(0, Ordering::Relaxed).max(self.bajado.swap(0, Ordering::Relaxed));
        self.acumulado.fetch_add(t, Ordering::Relaxed);
    }
}

/// Una pista separada, guardada y lista para la Playlist (llega apenas sale, sin esperar a las demás).
pub(super) struct PistaLista {
    pub tipo: String,
    pub archivo: String,
    pub audio: Arc<Buf>,
}

/// Lo que vuelve del hilo al terminar (las pistas ya llegaron antes, una por una).
pub(super) struct Separado {
    pub cancion: String,
    /// pistas casi en silencio que se saltaron
    pub vacias: Vec<String>,
    pub recreacion: Option<Recreacion>,
    /// sonidos sacados de la canción: (bombo, caja, hihat o bajo; archivo guardado; audio)
    pub muestras: Vec<(String, String, Buf)>,
    /// ¿las notas las leyó la IA?
    pub notas_ia: bool,
    pub motor: String,
    /// letra sacada de la voz con Whisper: idioma y líneas con sus palabras (segundos de la canción original)
    pub letra: Option<(String, Vec<Vec<Palabra>>)>,
    /// por qué no se pudo sacar la letra (si se pidió)
    pub letra_error: Option<String>,
    /// lo que falló a mitad (una pista que no se pudo guardar, la IA que se cerró…): lo demás sí sigue
    pub fallo: Option<String>,
}

/// Pistas que dejó la última separación (para escuchar las separadas o la recreación).
#[derive(Clone, Default)]
pub(super) struct Resumen {
    pub pistas: Vec<u32>,
    /// clips de las pistas separadas y cuántos segundos dura cada audio (para alinearlos al final)
    pub clips: Vec<(u32, f32)>,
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
    /// lector de notas con IA (Basic Pitch): 0 = revisando, 1 = instalado, 2 = falta
    pub notas: Arc<AtomicU8>,
    /// leer las notas con IA al recrear
    pub usar_notas: bool,
    /// escritor de letras con IA (Whisper): 0 = revisando, 1 = instalado, 2 = falta
    pub letra: Arc<AtomicU8>,
    /// sacar la letra de la voz (con los tiempos de cada palabra, para el karaoke)
    pub sacar_letra: bool,
    /// idioma de la letra (índice de IDIOMAS_LETRA; 0 = lo adivina)
    pub idioma_letra: u8,
    pub revisado: bool,
    pub trabajo: Option<Trabajo>,
    /// instalación en marcha: última línea y si terminó (Some(true) = bien)
    pub instalando: Option<Arc<Instalacion>>,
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
            notas: Arc::new(AtomicU8::new(0)),
            usar_notas: true,
            letra: Arc::new(AtomicU8::new(0)),
            sacar_letra: true,
            idioma_letra: 0,
            revisado: false,
            trabajo: None,
            instalando: None,
            resumen: None,
        }
    }
}

/// Motor de separación que viene con la app (carpeta `motor` junto al .exe, con Python portátil y los
/// modelos). Al probar desde `target\debug` se busca en la carpeta del proyecto.
#[cfg(not(target_os = "android"))]
pub(super) fn motor_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let mut lugares = vec![dir.join("motor"), dir.join("..").join("..").join("motor"), dir.join("..").join("..").join("..").join("motor")];
    // el motor de una versión anterior que ya está en la PC (si esta versión se abrió desde otra carpeta,
    // p. ej. Descargas): el que se recordó, el del instalador y los de las carpetas de los accesos directos viejos
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        if let Ok(t) = std::fs::read_to_string(motor_recordado()?) {
            lugares.extend(t.lines().map(|l| PathBuf::from(l.trim())).filter(|p| !p.as_os_str().is_empty()));
        }
        lugares.push(local.join("Programs").join("NoName Studio").join("motor"));
    }
    lugares.into_iter().find(|m| m.join("python").join("python.exe").is_file())
}

/// Archivo donde se anota la carpeta del motor, para que otra copia de la app (una versión nueva abierta
/// desde otra carpeta) lo encuentre y no lo tenga que volver a bajar.
#[cfg(not(target_os = "android"))]
fn motor_recordado() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("NoName Studio").join("motor_ruta.txt"))
}

/// Anota dónde está el motor (si hay uno junto a esta copia o en `extra`, p. ej. la carpeta de una
/// versión anterior que apuntaban los accesos directos).
#[cfg(not(target_os = "android"))]
pub(crate) fn recordar_motor(extra: &[PathBuf]) {
    let Some(archivo) = motor_recordado() else { return };
    let hallado = extra.iter().map(|d| d.join("motor")).find(|m| m.join("python").join("python.exe").is_file()).or_else(motor_dir);
    if let Some(m) = hallado {
        let m = std::fs::canonicalize(&m).unwrap_or(m);
        let txt = m.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        if std::fs::read_to_string(&archivo).ok().as_deref().map(str::trim) != Some(txt.as_str()) {
            if let Some(d) = archivo.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(&archivo, txt);
        }
    }
}

/// Python portátil oficial de python.org (la misma versión que el motor de la app): la app lo baja y lo
/// deja en su carpeta si no viene con el motor. Se usa siempre este y no el Python que tenga la PC, porque
/// con otras versiones pip tiene que compilar paquetes y falla.
#[cfg(not(target_os = "android"))]
const PYTHON_PORTATIL: &str = "https://www.python.org/ftp/python/3.13.15/python-3.13.15-embed-amd64.zip";
/// Instalador oficial de pip (el Python portátil no lo trae).
#[cfg(not(target_os = "android"))]
const GET_PIP: &str = "https://bootstrap.pypa.io/get-pip.py";

/// Carpeta donde la app pone su propio Python (solo para este usuario, sin pedir permisos de administrador).
#[cfg(not(target_os = "android"))]
fn python_propio_dir() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").ok().map(|l| PathBuf::from(l).join("NoName Studio").join("python"))
}

/// Comando de Python sin ventana negra: el del motor de la app si está; si no, el que bajó la app.
#[cfg(not(target_os = "android"))]
fn python() -> std::process::Command {
    let propio = python_propio_dir().map(|d| d.join("python.exe")).filter(|p| p.is_file());
    let mut c = match (motor_dir(), propio) {
        (Some(m), _) => {
            let mut c = std::process::Command::new(m.join("python").join("python.exe"));
            // solo sus propios paquetes (nada del Python que la PC tenga instalado)
            c.arg("-s").env("PYTHONNOUSERSITE", "1").env_remove("PYTHONPATH").env_remove("PYTHONHOME");
            c
        }
        (None, Some(p)) => {
            let mut c = std::process::Command::new(p);
            c.arg("-s").env("PYTHONNOUSERSITE", "1").env_remove("PYTHONPATH").env_remove("PYTHONHOME");
            c
        }
        (None, None) => std::process::Command::new("python"),
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Baja un archivo a `ruta` y va anotando el avance en `inst`.
#[cfg(not(target_os = "android"))]
fn bajar_archivo(url: &str, ruta: &Path, nombre: &str, inst: &Instalacion, ctx: &Option<egui::Context>) -> Result<(), String> {
    if let Ok(mut d) = inst.detalle.lock() {
        *d = nombre.to_string();
    }
    let agente: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(15))).user_agent("NoNameStudio").build().into();
    let mut r = agente.get(url).call().map_err(|e| format!("no se pudo bajar {url} ({e}); revisa tu conexión"))?;
    let total: u64 = r.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    inst.total.store(total, Ordering::Relaxed);
    inst.bajado.store(0, Ordering::Relaxed);
    let mut lector = r.body_mut().with_config().limit(500_000_000).reader();
    let mut archivo = std::fs::File::create(ruta).map_err(|e| format!("no se pudo guardar {}: {e}", ruta.display()))?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut bajado = 0u64;
    let mut ultimo = Instant::now();
    loop {
        let n = lector.read(&mut buf).map_err(|e| format!("se cortó la descarga ({e}); revisa tu conexión"))?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut archivo, &buf[..n]).map_err(|e| format!("no se pudo guardar {}: {e}", ruta.display()))?;
        bajado += n as u64;
        inst.bajado.store(bajado, Ordering::Relaxed);
        if ultimo.elapsed() > Duration::from_millis(100) {
            ultimo = Instant::now();
            if let Some(c) = ctx {
                c.request_repaint();
            }
        }
    }
    if total > 0 && bajado < total {
        return Err("la descarga quedó incompleta; revisa tu conexión".into());
    }
    inst.archivo_listo();
    Ok(())
}

/// Corre un comando sin ventana y devuelve si salió bien; si no, las últimas líneas de error.
#[cfg(not(target_os = "android"))]
fn correr(mut c: std::process::Command) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    Err(ultimo_error(&String::from_utf8_lossy(&out.stderr)))
}

/// La línea más útil de un error de pip/Python (la última que dice «error», o la última que no esté vacía).
#[cfg(not(target_os = "android"))]
fn ultimo_error(txt: &str) -> String {
    let lineas: Vec<&str> = txt.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("[notice]")).collect();
    let l = lineas.iter().rev().find(|l| l.to_lowercase().contains("error")).or(lineas.last()).copied().unwrap_or("error desconocido");
    l.chars().take(160).collect()
}

/// Baja el Python portátil oficial de python.org y le pone pip, en la carpeta de la app (solo este usuario,
/// sin instalador, sin tocar el Python que tenga la PC). Va anotando el avance en `inst`.
#[cfg(not(target_os = "android"))]
fn instalar_python(inst: &Instalacion, ctx: &Option<egui::Context>) -> Result<(), String> {
    let destino = python_propio_dir().ok_or("no se encontró la carpeta de datos de Windows")?;
    // lo que haya quedado de un intento anterior a medias
    let _ = std::fs::remove_dir_all(&destino);
    std::fs::create_dir_all(destino.join("Lib").join("site-packages")).map_err(|e| format!("no se pudo crear {}: {e}", destino.display()))?;
    inst.paso_nuevo(1, "Descargando Python", 13_000_000);
    let zip = std::env::temp_dir().join("NoNameStudio-python.zip");
    bajar_archivo(PYTHON_PORTATIL, &zip, "Python 3.13 de python.org", inst, ctx)?;
    inst.poner("Preparando Python", "");
    // tar.exe viene con Windows 10/11 y abre .zip
    let tar = std::env::var("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("tar.exe")).unwrap_or_else(|_| PathBuf::from("tar"));
    let mut c = std::process::Command::new(tar);
    c.arg("-xf").arg(&zip).arg("-C").arg(&destino);
    let r = correr(c);
    let _ = std::fs::remove_file(&zip);
    r.map_err(|e| format!("no se pudo abrir el Python bajado: {e}"))?;
    // que lea sus paquetes de Lib\site-packages (como el motor de la app)
    std::fs::write(destino.join("python313._pth"), "python313.zip\r\n.\r\nLib\\site-packages\r\nimport site\r\n").map_err(|e| e.to_string())?;
    let get_pip = destino.join("get-pip.py");
    bajar_archivo(GET_PIP, &get_pip, "pip (instalador de paquetes)", inst, ctx)?;
    inst.poner("Preparando Python", "preparando pip");
    let mut c = std::process::Command::new(destino.join("python.exe"));
    c.arg("-s").arg(&get_pip).args(["--no-warn-script-location", "--disable-pip-version-check"]).env("PYTHONNOUSERSITE", "1").env_remove("PYTHONPATH").env_remove("PYTHONHOME");
    let r = correr(c);
    let _ = std::fs::remove_file(&get_pip);
    r.map_err(|e| format!("no se pudo instalar pip: {e}"))?;
    Ok(())
}

/// Si el Python que usa la app no tiene pip (el del motor viene sin él), se lo pone con get-pip.py.
#[cfg(not(target_os = "android"))]
fn asegurar_pip(inst: &Instalacion, ctx: &Option<egui::Context>) -> Result<(), String> {
    if python().args(["-m", "pip", "--version"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success()) {
        return Ok(());
    }
    let get_pip = std::env::temp_dir().join("NoNameStudio-get-pip.py");
    bajar_archivo(GET_PIP, &get_pip, "pip (instalador de paquetes)", inst, ctx)?;
    inst.poner("Preparando Python", "preparando pip");
    let mut c = python();
    c.arg(&get_pip).args(["--no-warn-script-location", "--disable-pip-version-check"]);
    let r = correr(c);
    let _ = std::fs::remove_file(&get_pip);
    r.map_err(|e| format!("no se pudo instalar pip: {e}"))
}

/// Corre un `pip install` y va anotando en `inst` qué paquete baja y cuánto lleva (pip con
/// `--progress-bar raw` escribe «Downloading paquete (12.6 MB)» y luego «Progress hecho of total»).
#[cfg(not(target_os = "android"))]
fn pip_con_avance(args: &[&str], inst: &Instalacion, ctx: &Option<egui::Context>) -> Result<(), String> {
    let mut h = python().args(args).arg("--progress-bar").arg("raw").stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().map_err(|e| format!("no se pudo abrir Python: {e}"))?;
    // el error de pip llega por stderr: se guarda para mostrarlo
    let errores = h.stderr.take().map(|mut e| {
        std::thread::spawn(move || {
            let mut t = String::new();
            let _ = e.read_to_string(&mut t);
            t
        })
    });
    let mut ultimo = Instant::now();
    if let Some(out) = h.stdout.take() {
        for l in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            let l = l.trim();
            if let Some(r) = l.strip_prefix("Progress ") {
                let mut it = r.split(" of ");
                let a: u64 = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(0);
                let b: u64 = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(0);
                inst.bajado.store(a, Ordering::Relaxed);
                inst.total.store(b, Ordering::Relaxed);
                if b > 0 && a >= b {
                    inst.archivo_listo();
                }
            } else if let Some(r) = l.strip_prefix("Downloading ") {
                // «numpy-2.5.5-cp313-cp313-win_amd64.whl (12.6 MB)» → «numpy»; los .metadata no cuentan
                if !r.contains(".metadata") {
                    let archivo = r.split(' ').next().unwrap_or(r);
                    let paquete = archivo.split('-').next().unwrap_or(archivo).replace('_', "-");
                    if let Ok(mut d) = inst.detalle.lock() {
                        *d = paquete;
                    }
                }
            } else if l.starts_with("Installing collected packages") {
                inst.archivo_listo();
                inst.poner("Dejando listo lo que se bajó", "puede tardar un par de minutos");
                let hecho = inst.acumulado.load(Ordering::Relaxed);
                inst.estimado.store(hecho, Ordering::Relaxed);
            }
            if ultimo.elapsed() > Duration::from_millis(100) {
                ultimo = Instant::now();
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            }
        }
    }
    let bien = h.wait().map(|s| s.success()).unwrap_or(false);
    let err = errores.and_then(|t| t.join().ok()).unwrap_or_default();
    if bien {
        Ok(())
    } else {
        Err(ultimo_error(&err))
    }
}

/// Volumen medio en dB.
fn rms_db(b: &Buf) -> f32 {
    let n = b.data.len().max(1) as f32;
    let r = (b.data.iter().map(|v| v * v).sum::<f32>() / n).sqrt();
    20.0 * r.max(1e-9).log10()
}

use recrear::sumar;

/// Carpeta de los modelos de IA. Pesan más de 1 GB: van en la carpeta local (no en la que se
/// sincroniza con el perfil).
#[cfg(not(target_os = "android"))]
fn carpeta_modelos(datos: &Path) -> PathBuf {
    std::env::var("NN_MODELOS")
        .map(PathBuf::from)
        .or_else(|_| motor_dir().map(|m| m.join("modelos")).ok_or(()))
        .or_else(|_| std::env::var("LOCALAPPDATA").map(|l| PathBuf::from(l).join("NoName Studio").join("modelos")))
        .unwrap_or_else(|_| datos.join("modelos"))
}

/// Corre la separación con IA. Devuelve (tipo, ruta) de cada pista.
#[cfg(not(target_os = "android"))]
/// `listo` recibe cada archivo apenas el script lo termina (la voz sale antes que los instrumentos).
fn separar_ia(datos: &Path, entrada: &Path, calidad: &str, pistas: u8, t: &Trabajo, listo: &mut dyn FnMut(&str, &Path)) -> Result<Vec<(String, PathBuf)>, String> {
    let carpeta = datos.join("separador");
    let _ = std::fs::create_dir_all(&carpeta);
    let script = carpeta.join("separar.py");
    std::fs::write(&script, SCRIPT).map_err(|e| e.to_string())?;
    let salida = carpeta.join("salida");
    let _ = std::fs::remove_dir_all(&salida);
    let modelos = carpeta_modelos(datos);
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
    let bajando = t.descarga.clone();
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
                        let en_descarga = bajando.lock().map(|d| d.is_some()).unwrap_or(false);
                        if let Ok(p) = num.parse::<u32>().map_err(|_| ()).and_then(|p| if en_descarga { Err(()) } else { Ok(p) }) {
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
                    *e = format!("{} ({a} de {b})", it.next().unwrap_or(""));
                }
            } else if let Some(r) = l.strip_prefix("MODELO ") {
                if let Ok(mut d) = t.descarga.lock() {
                    *d = Some((r.to_string(), 0, 0, Instant::now()));
                }
            } else if let Some(r) = l.strip_prefix("BAJANDO ") {
                let mut it = r.split(' ');
                let a: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                let b: u64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                if let Ok(mut d) = t.descarga.lock() {
                    if let Some(x) = d.as_mut() {
                        x.1 = a;
                        x.2 = b;
                    }
                }
            } else if l == "BAJADO" {
                if let Ok(mut d) = t.descarga.lock() {
                    *d = None;
                }
                // lo que siga por stderr ya es la separación
                barra.store(0, Ordering::Relaxed);
            } else if let Some(r) = l.strip_prefix("ARCHIVO ") {
                if let Some((tipo, ruta)) = r.split_once(' ') {
                    listo(tipo, Path::new(ruta));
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
                // lo último que quedó en el canal (hasta que el lector llegue al final de la salida)
                let fin = Instant::now() + Duration::from_secs(5);
                while let Ok(l) = rx.recv_timeout(fin.saturating_duration_since(Instant::now())) {
                    if let Some(r) = l.strip_prefix("ARCHIVO ") {
                        if let Some((tipo, ruta)) = r.split_once(' ') {
                            listo(tipo, Path::new(ruta));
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
            let notas = self.separador.notas.clone();
            notas.store(0, Ordering::Relaxed);
            let letra = self.separador.letra.clone();
            letra.store(0, Ordering::Relaxed);
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                // que otra copia de la app (una versión nueva abierta desde otra carpeta) encuentre este motor
                recordar_motor(&[]);
                // solo cuenta el Python de la app (motor o el que bajó): el de la PC puede ser de otra versión
                if motor_dir().is_none() && !python_propio_dir().is_some_and(|d| d.join("python.exe").is_file()) {
                    notas.store(2, Ordering::Relaxed);
                    letra.store(2, Ordering::Relaxed);
                    ia.store(3, Ordering::Relaxed);
                    if let Some(c) = ctx {
                        c.request_repaint();
                    }
                    return;
                }
                let r = python().args(["-c", "import importlib.util as u,sys;sys.exit(0 if u.find_spec('basic_pitch') and u.find_spec('onnxruntime') else 1)"]).status();
                notas.store(if r.is_ok_and(|s| s.success()) { 1 } else { 2 }, Ordering::Relaxed);
                let r = python().args(["-c", "import importlib.util as u,sys;sys.exit(0 if u.find_spec('faster_whisper') and u.find_spec('transformers') else 1)"]).status();
                letra.store(if r.is_ok_and(|s| s.success()) { 1 } else { 2 }, Ordering::Relaxed);
                let r = python().args(["-c", "import importlib.util,sys;sys.exit(0 if importlib.util.find_spec('audio_separator') else 1)"]).status();
                ia.store(
                    match r {
                        Ok(s) if s.success() => 1,
                        // 1 = sys.exit(1): hay Python pero falta el paquete; otro código (p. ej. el acceso
                        // falso de la Microsoft Store, 9009) = no hay Python de verdad
                        Ok(s) if s.code() == Some(1) => 2,
                        _ => 3,
                    },
                    Ordering::Relaxed,
                );
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            });
        }
        #[cfg(target_os = "android")]
        {
            self.separador.ia.store(3, Ordering::Relaxed);
            self.separador.notas.store(2, Ordering::Relaxed);
            self.separador.letra.store(2, Ordering::Relaxed);
        }
    }

    /// Instala con pip lo que pide el usuario con el botón: `que` 0 = todo (motor de IA, lector de notas
    /// y escritor de letras), 1 = solo el lector de notas, 2 = solo el escritor de letras. Si no hay
    /// Python, primero baja el Python portátil de python.org. Todo va anotando su avance para la animación.
    #[cfg(not(target_os = "android"))]
    fn separador_instalar(&mut self, que: u8) {
        let inst = Arc::new(Instalacion::default());
        let falta_python = self.separador.ia.load(Ordering::Relaxed) == 3;
        let pasos = falta_python as u32 + if que == 0 { 3 } else { 1 };
        inst.pasos.store(pasos, Ordering::Relaxed);
        inst.paso_nuevo(1, "Empezando", 0);
        self.separador.instalando = Some(inst.clone());
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let terminar = |ok: bool, error: Option<String>| {
                if let Some(e) = error {
                    if let Ok(mut d) = inst.detalle.lock() {
                        *d = e;
                    }
                }
                if let Ok(mut f) = inst.fin.lock() {
                    *f = Some(ok);
                }
                if let Some(c) = &ctx {
                    c.request_repaint();
                }
            };
            let mut n = 0;
            if falta_python {
                n += 1;
                if let Err(e) = instalar_python(&inst, &ctx) {
                    return terminar(false, Some(e));
                }
            }
            // el Python del motor de la app viene sin pip: se le pone antes de instalar
            if !falta_python {
                if let Err(e) = asegurar_pip(&inst, &ctx) {
                    return terminar(false, Some(e));
                }
            }
            let pip = ["-m", "pip", "install", "--prefer-binary", "--disable-pip-version-check", "--no-warn-script-location"];
            if que == 0 {
                n += 1;
                inst.paso_nuevo(n, "Descargando el motor de IA", 300_000_000);
                if let Err(e) = pip_con_avance(&[&pip[..], &["audio-separator[cpu]", "audioread"]].concat(), &inst, &ctx) {
                    return terminar(false, Some(e));
                }
            }
            // Basic Pitch pide versiones viejas de numpy y tensorflow: se instala sin ellas y corre con onnxruntime
            if que != 2 {
                n += 1;
                inst.paso_nuevo(n, "Descargando el lector de notas", 60_000_000);
                for args in [[&pip[..], &["onnxruntime", "pretty_midi", "mir_eval", "resampy", "librosa", "scikit-learn"]].concat(), [&pip[..], &["--no-deps", "basic-pitch"]].concat()] {
                    if let Err(e) = pip_con_avance(&args, &inst, &ctx) {
                        return terminar(false, Some(e));
                    }
                }
            }
            // Whisper (faster-whisper con CTranslate2): escribe la letra de la voz
            if que != 1 {
                n += 1;
                inst.paso_nuevo(n, "Descargando lo que saca la letra", 90_000_000);
                if let Err(e) = pip_con_avance(&[&pip[..], &["faster-whisper", "transformers"]].concat(), &inst, &ctx) {
                    return terminar(false, Some(e));
                }
            }
            terminar(true, None);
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
        let t = Trabajo { progreso: Arc::new(AtomicU32::new(0)), etapa: Arc::new(Mutex::new("Leyendo la canción…".into())), cancelar: Arc::new(AtomicBool::new(false)), inicio: Instant::now(), descarga: Arc::new(Mutex::new(None)) };
        let hilo = Trabajo { progreso: t.progreso.clone(), etapa: t.etapa.clone(), cancelar: t.cancelar.clone(), inicio: t.inicio, descarga: t.descarga.clone() };
        self.separador.trabajo = Some(t);
        self.separador.resumen = None;
        let (calidad, pistas, recrear) = (self.separador.calidad, self.separador.pistas, self.separador.recrear);
        let notas_ia = recrear && self.separador.instrumentos && self.separador.usar_notas && self.separador.notas.load(Ordering::Relaxed) == 1;
        // la letra se pide aunque todavía se esté revisando si está instalado: el hilo espera la respuesta
        // (antes, separar apenas abierta la ventana salía sin letra y sin avisar)
        let letra = (self.separador.sacar_letra && self.separador.letra.load(Ordering::Relaxed) != 2).then(|| ("auto", self.separador.letra.clone()));
        let tx = self.file_tx.clone();
        let ctx = self.ctx.clone();
        let (tx2, ctx2) = (tx.clone(), ctx.clone());
        let avisar = move |p: PistaLista| {
            let _ = tx2.send(FileMsg::SepPista(p));
            if let Some(c) = &ctx2 {
                c.request_repaint();
            }
        };
        std::thread::spawn(move || {
            let r = separar_todo(&datos, &ruta, calidad, pistas, recrear, notas_ia, letra, &hilo, &avisar);
            let _ = tx.send(FileMsg::Separado(r));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    /// Clip de la voz separada que ya está en la Playlist (id del clip y nombre del canal).
    pub(super) fn clip_de_voz(&self) -> Option<(u32, String)> {
        let voz = nombre_pista("vocals");
        self.p.audio_clips.iter().find_map(|c| {
            let canal = self.p.channels.iter().find(|ch| ch.id == c.ch)?;
            (canal.name == voz || c.file().contains(" - Voz")).then(|| (c.id, canal.name.clone()))
        })
    }

    /// Vuelve a sacar solo la letra, de la voz que ya está en la Playlist (sin separar otra vez).
    pub(super) fn separador_solo_letra(&mut self, clip: u32) {
        #[cfg(target_os = "android")]
        let _ = clip;
        #[cfg(not(target_os = "android"))]
        {
            let datos = self.plat.data_dir.clone();
            let Some(c) = self.p.audio_clip(clip) else { return };
            let Some(ruta) = media::resolve(&datos, c.file()) else {
                self.msg = "No se encontró el audio de la voz.".into();
                return;
            };
            // del segundo del archivo de la voz al segundo de la canción en la Playlist
            let corrido = c.off - c.start as f32 * self.p.step_secs() as f32;
            let idioma = "auto";
            let t = Trabajo { progreso: Arc::new(AtomicU32::new(0)), etapa: Arc::new(Mutex::new("Leyendo la voz…".into())), cancelar: Arc::new(AtomicBool::new(false)), inicio: Instant::now(), descarga: Arc::new(Mutex::new(None)) };
            let hilo = Trabajo { progreso: t.progreso.clone(), etapa: t.etapa.clone(), cancelar: t.cancelar.clone(), inicio: t.inicio, descarga: t.descarga.clone() };
            self.separador.trabajo = Some(t);
            self.separador.resumen = None;
            let tx = self.file_tx.clone();
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                let r = media::decode(&ruta).and_then(|b| leer_letra(&datos, &b, idioma, &hilo));
                let _ = tx.send(FileMsg::LetraSola(r, corrido));
                if let Some(c) = ctx {
                    c.request_repaint();
                }
            });
        }
    }

    /// Llegó la letra sacada otra vez: reemplaza la de antes (se puede deshacer).
    pub(super) fn letra_sola_lista(&mut self, r: Result<(String, Vec<Vec<Palabra>>), String>, corrido: f32) {
        self.separador.trabajo = None;
        match r {
            Ok((_, l)) if l.is_empty() => self.msg = "No se entendió ninguna palabra en la voz.".into(),
            Ok((idioma, lineas)) => {
                self.snap();
                let lineas: Vec<Vec<Palabra>> = lineas.iter().map(|l| l.iter().map(|p| Palabra { a: p.a - corrido, b: p.b - corrido, t: p.t.clone() }).collect()).collect();
                self.p.letra = texto_letra(&lineas);
                self.p.karaoke = lineas;
                self.cambios = true;
                self.letra_llego();
                let nombre = IDIOMAS_LETRA.iter().find(|i| i.0 == idioma).map(|i| i.1.to_lowercase()).unwrap_or(idioma);
                self.msg = format!("Letra lista ({nombre}): está en el panel Letras{}.", if self.letras_panel { "" } else { " (ábrelo con el botón «Letras»)" });
                self.separador.resumen = None;
            }
            Err(e) if e == "cancelado" => self.msg = "Cancelado.".into(),
            Err(e) => self.msg = format!("No se pudo sacar la letra: {e}"),
        }
    }

    /// Llegó el resultado: pistas a la Playlist, tempo y tono, y la recreación.
    /// Primera fila libre de la Playlist (debajo de todo lo que ya hay).
    fn fila_libre(&self) -> u32 {
        self.p
            .playlist
            .iter()
            .map(|c| c.track + 1)
            .chain(self.p.audio_clips.iter().map(|c| c.track + 1))
            .chain(self.p.autos.iter().map(|c| c.track + 1))
            .max()
            .unwrap_or(0)
    }

    /// Una pista separada que acaba de salir: va a la Playlist enseguida, sin esperar a las demás
    /// (al final, si se recrea, se alinea al compás).
    pub(super) fn pista_separada(&mut self, p: PistaLista) {
        if self.separador.resumen.is_none() {
            // un solo «deshacer» para lo que deje esta separación
            self.snap();
            self.separador.resumen = Some(Resumen::default());
        }
        let secs = p.audio.secs();
        self.registrar_arc(&p.archivo, p.audio);
        let ch = self.p.new_id();
        let mut canal = Channel::new(ch, Inst::Audio);
        canal.name = nombre_pista(&p.tipo).to_string();
        let canal_id = if self.p.channels.len() < crate::engine::MAX_CH {
            self.p.channels.push(canal);
            ch
        } else {
            self.p.channels.iter().find(|c| c.inst == Inst::Audio).map(|c| c.id).unwrap_or(ch)
        };
        let track = self.fila_libre();
        self.ensure_tracks(track + 1);
        self.p.tracks[track as usize] = nombre_pista(&p.tipo).to_string();
        let len = (secs.max(0.1) / self.p.step_secs() as f32).ceil().max(1.0) as u32;
        let id = self.p.new_id();
        self.p.audio_clips.push(AudioClip { id, ch: canal_id, track, start: 0, len, off: 0.0, takes: vec![p.archivo], active: 0, gain: 1.0, pitch: 0.0, bpm: 0.0, fade_in: 0.0, fade_out: 0.0, reverse: false });
        if let Some(r) = self.separador.resumen.as_mut() {
            r.pistas.push(track);
            r.clips.push((id, secs));
        }
        self.cambios = true;
        self.song_mode = true;
        self.msg = format!("«{}» ya está en la Playlist; se sigue separando lo demás…", nombre_pista(&p.tipo));
        self.send();
    }

    pub(super) fn separado_listo(&mut self, r: Result<Separado, String>) {
        self.separador.trabajo = None;
        let s = match r {
            Ok(s) => s,
            Err(e) => {
                let quedaron = if self.separador.resumen.as_ref().is_some_and(|r| !r.pistas.is_empty()) { " Las pistas que ya estaban listas quedaron en la Playlist." } else { "" };
                self.msg = if e == "cancelado" { format!("Separación cancelada.{quedaron}") } else { format!("No se pudo separar: {e}.{quedaron}") };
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
        // las pistas separadas ya están en la Playlist: con el tempo nuevo se alinean al compás
        let ss = self.p.step_secs() as f32;
        let mut resumen = self.separador.resumen.take().unwrap_or_default();
        for &(id, secs) in &resumen.clips {
            if let Some(c) = self.p.audio_clips.iter_mut().find(|c| c.id == id) {
                c.off = off;
                c.len = (((secs - off).max(0.1)) / ss).ceil().max(1.0) as u32;
            }
        }
        let track = self.fila_libre();
        // sonidos sacados de la canción
        let mut sonidos: Vec<(String, String)> = vec![];
        for (tp, archivo, buf) in s.muestras.into_iter() {
            self.registrar(&archivo, buf);
            sonidos.push((tp, archivo));
        }
        // recreación con los instrumentos del estudio
        let mut instrumentos = String::new();
        if alinear && self.separador.instrumentos {
            if let Some(rec) = &s.recreacion {
                let t = track;
                instrumentos = rec.partes.iter().filter(|p| !(p.tipo == "bass" && sonidos.iter().any(|x| x.0 == "bajo"))).map(|p| crate::banco::nombre(p.prog)).collect::<Vec<_>>().join(", ");
                if self.recreacion_a_patron(rec, t, &sonidos) {
                    self.p.pista_mut(t as usize).mute = true;
                    resumen.recreacion = Some(t);
                }
            }
        }
        // la letra: al panel «Letras y notas» y al karaoke, con los tiempos corridos igual que las pistas
        let mut letra_txt = String::new();
        if let Some((_, lineas)) = &s.letra {
            let corrido = if alinear { off } else { 0.0 };
            let lineas: Vec<Vec<Palabra>> = lineas.iter().map(|l| l.iter().map(|p| Palabra { a: p.a - corrido, b: p.b - corrido, t: p.t.clone() }).collect()).collect();
            self.p.letra = texto_letra(&lineas);
            self.p.karaoke = lineas;
            self.letra_llego();
            letra_txt = if self.letras_panel { " · la letra está en el panel Letras".to_string() } else { " · la letra está en el panel Letras (ábrelo con el botón «Letras»)".to_string() };
        } else if let Some(e) = &s.letra_error {
            letra_txt = format!(" · no se pudo sacar la letra: {e}");
        }
        let acordes = s.recreacion.as_ref().map(|r| r.nombres_acordes.iter().take(8).cloned().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        resumen.texto = format!(
            "«{}» separada con {}: {} pistas{}{}{}{}{}{}{}",
            s.cancion,
            s.motor,
            resumen.pistas.len(),
            extra,
            s.fallo.as_ref().map(|e| format!(" · ojo, {e}")).unwrap_or_default(),
            if s.vacias.is_empty() { String::new() } else { format!(" · sin sonido (no se pusieron): {}", s.vacias.join(", ")) },
            if acordes.is_empty() { String::new() } else { format!(" · acordes: {acordes}…") },
            if sonidos.is_empty() { String::new() } else { format!(" · sonidos sacados de la canción: {}", sonidos.iter().map(|x| match x.0.as_str() { "bombo" => "bombo", "caja" => "caja", "hihat" => "hi-hat", _ => "bajo" }).collect::<Vec<_>>().join(", ")) },
            if instrumentos.is_empty() { String::new() } else { format!(" · instrumentos: {instrumentos}{}", if s.notas_ia { " (notas leídas con IA)" } else { "" }) },
            letra_txt
        );
        self.msg = resumen.texto.clone();
        self.separador.resumen = Some(resumen);
        self.song_mode = true;
        self.play_from = 0;
        self.send();
    }

    /// Arma el patrón «Recreación» en la pista `t`: la batería y el bajo con los sonidos sacados de la
    /// canción (`sonidos`: tipo y archivo) y cada parte con su instrumento de NN Banco. false si no había nada.
    fn recreacion_a_patron(&mut self, rec: &Recreacion, t: u32, sonidos: &[(String, String)]) -> bool {
        if rec.bombo.iter().chain(&rec.caja).chain(&rec.hihat).all(|v| *v == 0.0) && rec.partes.iter().all(|p| p.notas.is_empty()) {
            return false;
        }
        crate::banco::cargar_de_fondo();
        let pid = self.p.new_id();
        let bars = (rec.pasos / 16).max(1);
        let mut pat = Pattern { id: pid, name: "Recreación".into(), bars, color: [255, 160, 60], steps: Default::default(), notes: Default::default(), audio: Default::default() };
        let sonido = |tp: &str| sonidos.iter().find(|x| x.0 == tp).map(|x| x.1.clone());
        let canal = |app: &mut StudioApp, c: Channel| -> Option<u32> {
            if app.p.channels.len() >= crate::engine::MAX_CH {
                return None;
            }
            let id = c.id;
            app.p.channels.push(c);
            Some(id)
        };
        let n = (bars * 16) as usize;
        for (golpes, tp, inst, nombre) in [(&rec.bombo, "bombo", Inst::Kick, "Bombo"), (&rec.caja, "caja", Inst::Snare, "Caja"), (&rec.hihat, "hihat", Inst::Hat, "Hi-hat")] {
            if !golpes.iter().any(|v| *v > 0.0) {
                continue;
            }
            let id = self.p.new_id();
            let c = match sonido(tp) {
                // el golpe de la canción en NN Sampler
                Some(f) => {
                    let mut c = Channel::new(id, Inst::Sampler);
                    c.name = format!("{nombre} (de la canción)");
                    c.smp.file = f;
                    c.smp.oneshot = true;
                    c
                }
                None => {
                    let mut c = Channel::new(id, inst);
                    c.name = format!("{nombre} (recreado)");
                    c
                }
            };
            if let Some(id) = canal(self, c) {
                let mut v = golpes.clone();
                v.resize(n, 0.0);
                pat.steps.insert(id, v);
            }
        }
        for parte in &rec.partes {
            if parte.notas.is_empty() {
                continue;
            }
            let id = self.p.new_id();
            let bajo = if parte.tipo == "bass" { sonido("bajo") } else { None };
            let c = match (bajo, rec.muestras.bajo.as_ref()) {
                // el bajo (o el 808) de la canción, afinado para tocar cualquier nota
                (Some(f), Some(m)) => {
                    let mut c = Channel::new(id, Inst::Sampler);
                    c.name = "Bajo (de la canción)".into();
                    let raiz = m.raiz.round().clamp(0.0, 127.0);
                    c.smp.file = f;
                    c.smp.root = raiz as u8;
                    c.tune = raiz - m.raiz;
                    c.smp.oneshot = false;
                    c.smp.attack = 0.002;
                    c.smp.release = 0.06;
                    c
                }
                _ => {
                    let mut c = Channel::new(id, Inst::Banco);
                    c.name = parte.nombre.clone();
                    c.gm = parte.prog;
                    c.vol = parte.vol;
                    // un poco de sala (sale seco del banco)
                    c.rev = 0.12;
                    c
                }
            };
            if let Some(id) = canal(self, c) {
                pat.notes.insert(id, parte.notas.iter().filter(|x| (x.s as usize) < n).map(|x| Note { s: x.s, l: x.l.min(n as u32 - x.s).max(1), m: x.m, v: x.v, o: 0.0 }).collect());
            }
        }
        // los canales de batería que no tocan en este patrón quedan con pasos vacíos
        for c in &self.p.channels {
            if c.inst.uses_steps() && !pat.steps.contains_key(&c.id) {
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
            let descarga = t.descarga.lock().ok().and_then(|d| d.clone());
            if let Some((nombre, hecho, total, desde)) = descarga {
                // la primera vez: se baja el modelo de IA antes de separar
                ui.horizontal(|ui| {
                    anim_descarga(ui, 44.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Descargando el modelo de IA").strong());
                        ui.label(RichText::new(format!("{nombre} · solo la primera vez")).small().color(DIM));
                    });
                });
                let frac = (total > 0).then(|| hecho as f32 / total as f32);
                barra_avance(ui, frac, &texto_bajado(hecho, total, desde.elapsed().as_secs_f32()));
            } else {
                anim_separar(ui, self.separador.pistas, p);
                ui.label(RichText::new(etapa).strong());
                barra_avance(ui, Some(p), &format!("{:.0} %", p * 100.0));
            }
            ui.label(RichText::new(format!("{}:{:02} · en la PC sin tarjeta de video puede tardar varios minutos por canción; puedes seguir usando el estudio.", seg / 60, seg % 60)).small().color(DIM));
            if ui.add(egui::Button::new("Cancelar").min_size(Vec2::new(0.0, alto))).clicked() {
                t.cancelar.store(true, Ordering::Relaxed);
            }
            // las animaciones necesitan cuadros seguidos
            ui.ctx().request_repaint_after(Duration::from_millis(16));
            return;
        }
        let ancho = ui.available_width();
        let gap = 6.0;
        let alto_tarjeta = if movil { 56.0 } else { 50.0 };
        // ---- 1. la canción
        paso(ui, 1, "Elige la canción");
        let (nombre, elegida) = if let Some(a) = &self.separador.archivo {
            (a.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), true)
        } else if let Some(c) = self.separador.clip.and_then(|id| self.p.audio_clip(id)) {
            (c.file().trim_end_matches(".wav").trim_end_matches(".mp3").to_string(), true)
        } else {
            (String::new(), false)
        };
        let dur = self.separador.duracion.map(|d| format!("{}:{:02}", d as u32 / 60, d as u32 % 60)).unwrap_or_default();
        let (titulo, sub) = if elegida {
            (nombre, if dur.is_empty() { "Toca para cambiarla".to_string() } else { format!("{dur} · toca para cambiarla") })
        } else if cfg!(target_os = "android") {
            ("Ninguna elegida".to_string(), "Elige un clip de la Playlist aquí abajo".to_string())
        } else {
            ("Toca para elegir una canción".to_string(), "MP3, WAV, FLAC, OGG o M4A".to_string())
        };
        let r = tarjeta(ui, Vec2::new(ancho, alto_tarjeta + 4.0), elegida, true, &titulo, &sub);
        #[cfg(not(target_os = "android"))]
        if r.clicked() {
            if let Some(p) = self.pick_audio() {
                self.separador.duracion = media::decode(&p).ok().map(|b| b.secs());
                self.separador.archivo = Some(p);
                self.separador.clip = None;
            }
        }
        #[cfg(target_os = "android")]
        let _ = r;
        let clips: Vec<(u32, String)> = self.p.audio_clips.iter().map(|c| (c.id, c.file().to_string())).collect();
        if !clips.is_empty() {
            ui.add_space(2.0);
            egui::ComboBox::from_id_salt("sep_clip").width(ancho - 8.0).selected_text("…o usa un audio que ya está en la Playlist").show_ui(ui, |ui| {
                for (id, f) in clips {
                    if ui.selectable_label(self.separador.clip == Some(id), f.clone()).clicked() {
                        self.separador.clip = Some(id);
                        self.separador.archivo = None;
                        self.separador.duracion = self.wave_peaks.get(&f).map(|w| w.1);
                    }
                }
            });
        }
        ui.add_space(10.0);
        // ---- 2. en cuántas pistas
        paso(ui, 2, "¿En cuántas pistas la separo?");
        if self.separador.calidad == 2 {
            self.separador.calidad = 1;
        }
        let ia = self.separador.ia.load(Ordering::Relaxed);
        // sin IA (no instalada): Clásica; mientras se revisa, se deja lo elegido
        if self.separador.calidad < 3 && ia >= 2 {
            self.separador.calidad = 3;
        }
        let w3 = (ancho - gap * 2.0) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (n, t, d, ayuda) in [
                (2u8, "2 pistas", "Voz e instrumental", "Para karaoke o para quedarte solo con la voz"),
                (4, "4 pistas", "Voz, batería, bajo y otros", "Lo más usado"),
                (6, "6 pistas", "+ guitarra y piano", "Solo con calidad Máxima o Alta; la guitarra y el piano son las menos limpias"),
            ] {
                let ok = n != 6 || self.separador.calidad < 3;
                if tarjeta(ui, Vec2::new(w3, alto_tarjeta), self.separador.pistas == n, ok, t, d).on_hover_text(ayuda).clicked() {
                    self.separador.pistas = n;
                }
            }
        });
        if self.separador.pistas == 6 && self.separador.calidad == 3 {
            self.separador.pistas = 4;
        }
        ui.add_space(10.0);
        // ---- 3. calidad
        paso(ui, 3, "Calidad");
        // veces la duración de la canción que tarda cada motor en esta PC (medido con un procesador
        // sin tarjeta de video)
        const VECES: [f32; 4] = [9.8, 5.3, 1.7, 0.05];
        let duracion = self.separador.duracion;
        let tiempo = move |c: usize| -> String {
            match duracion {
                _ if c == 3 => "Al instante".into(),
                Some(d) => format!("Unos {:.0} min", (d * VECES[c] / 60.0).ceil().max(1.0)),
                None => if c == 0 { "Lo más lento".into() } else { "La mitad de tiempo".into() },
            }
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (c, t, ayuda) in [
                (0usize, "Máxima", "Con IA: lo más limpio, pero lo más lento"),
                (1, "Alta", "Con IA: casi igual de limpia y tarda la mitad"),
                (3, "Rápida", "Sin IA: al instante, pero se cuela un poco de cada pista en las otras"),
            ] {
                let ok = c == 3 || (ia == 1 && !movil);
                if tarjeta(ui, Vec2::new(w3, alto_tarjeta), self.separador.calidad as usize == c, ok, t, &tiempo(c)).on_hover_text(ayuda).clicked() {
                    self.separador.calidad = c as u8;
                }
            }
        });
        #[cfg(not(target_os = "android"))]
        match ia {
            0 => {
                ui.label(RichText::new("Buscando el motor de IA…").small().color(DIM));
                ui.ctx().request_repaint_after(Duration::from_millis(300));
            }
            1 => {}
            _ => {
                if self.separador.instalando.is_none() {
                    ui.add_space(2.0);
                    ui.label(RichText::new("Máxima y Alta usan inteligencia artificial: hace falta bajarla una sola vez.").small().color(ACCENT2));
                    let boton = if ia == 3 { "Descargar la IA (unos 390 MB)" } else { "Descargar la IA (unos 370 MB)" };
                    if ui.add(egui::Button::new(boton).min_size(Vec2::new(0.0, alto))).on_hover_text(if ia == 3 { PYTHON_PORTATIL } else { "" }).clicked() {
                        self.separador_instalar(0);
                    }
                }
            }
        }
        // descarga e instalación en marcha (Python, motor de IA o lector de notas)
        #[cfg(not(target_os = "android"))]
        if let Some(inst) = self.separador.instalando.clone() {
            let terminado = inst.fin.lock().ok().and_then(|f| *f);
            match terminado {
                None => panel_instalacion(ui, &inst),
                Some(ok) => {
                    self.separador.instalando = None;
                    self.msg = if ok { "Separador con IA listo.".into() } else { format!("No se pudo preparar el separador con IA: {}", inst.detalle.lock().map(|l| l.clone()).unwrap_or_default()) };
                    self.separador_revisar();
                }
            }
        }
        ui.add_space(10.0);
        // ---- 4. extras
        paso(ui, 4, "Además (opcional)");
        opcion_extra(ui, &mut self.separador.recrear, "Armar el proyecto con la canción", "Pone el tempo y el tono de la canción y deja cada pista alineada al compás.");
        if self.separador.recrear {
            ui.indent("sep_recrear", |ui| {
                opcion_extra(ui, &mut self.separador.instrumentos, "Tocarla también con los instrumentos del estudio", "Un patrón «Recreación» con sonidos parecidos, todo editable.");
                #[cfg(not(target_os = "android"))]
                if self.separador.instrumentos {
                    match self.separador.notas.load(Ordering::Relaxed) {
                        1 => opcion_extra(ui, &mut self.separador.usar_notas, "Leer las notas reales con IA", "Más fiel a la canción (también acordes). Tarda unos segundos más."),
                        0 => {}
                        _ => {
                            ui.label(RichText::new("Para leer las notas reales de cada pista falta una descarga (una sola vez).").small().color(DIM));
                            if self.separador.instalando.is_none() && self.separador.ia.load(Ordering::Relaxed) != 3 && ui.add(egui::Button::new("Descargar el lector de notas (unos 60 MB)").min_size(Vec2::new(0.0, alto))).clicked() {
                                self.separador_instalar(1);
                            }
                        }
                    }
                }
            });
        }
        // ---- letra (el idioma siempre se adivina)
        #[cfg(not(target_os = "android"))]
        match self.separador.letra.load(Ordering::Relaxed) {
            1 => {
                opcion_extra(ui, &mut self.separador.sacar_letra, "Sacar la letra", "Queda en el panel Letras y se ilumina como karaoke mientras suena.");
                // volver a sacar solo la letra de una canción ya separada (sin separar de nuevo)
                if let Some((id, nombre)) = self.clip_de_voz() {
                    if ui
                        .add(egui::Button::new(format!("Sacar solo la letra de «{nombre}»")).min_size(Vec2::new(0.0, alto)))
                        .on_hover_text("Usa la voz que ya está en la Playlist: no separa la canción otra vez")
                        .clicked()
                    {
                        self.separador_solo_letra(id);
                    }
                }
            }
            0 => {}
            _ => {
                ui.label(RichText::new("Para sacar la letra de la canción falta una descarga (una sola vez).").small().color(DIM));
                if self.separador.instalando.is_none() && self.separador.ia.load(Ordering::Relaxed) != 3 && ui.add(egui::Button::new("Descargar (unos 90 MB)").min_size(Vec2::new(0.0, alto))).clicked() {
                    self.separador_instalar(2);
                }
            }
        }
        ui.add_space(12.0);
        // ---- botón final, con lo que va a pasar
        let hay = self.separador.archivo.is_some() || self.separador.clip.is_some();
        let boton = egui::Button::new(RichText::new("Separar").strong().size(15.0).color(if hay { Color32::from_gray(15) } else { DIM }))
            .fill(if hay { ACCENT } else { Color32::from_gray(38) })
            .min_size(Vec2::new(ancho, alto + 10.0));
        if ui.add_enabled(hay, boton).clicked() {
            self.separador_empezar();
        }
        let resumen = if hay {
            let cal = match self.separador.calidad {
                0 => "calidad Máxima",
                1 => "calidad Alta",
                _ => "calidad Rápida",
            };
            let mut t = format!("{} pistas · {cal} · {}", self.separador.pistas, tiempo(self.separador.calidad as usize).to_lowercase());
            if self.separador.recrear {
                t.push_str(" · arma el proyecto");
            }
            if self.separador.sacar_letra && self.separador.letra.load(Ordering::Relaxed) == 1 && !cfg!(target_os = "android") {
                t.push_str(" · con la letra");
            }
            t
        } else {
            "Primero elige la canción (paso 1).".to_string()
        };
        ui.vertical_centered(|ui| ui.label(RichText::new(resumen).small().color(DIM)));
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
#[allow(unused_variables)]
#[allow(clippy::too_many_arguments)]
/// Texto corto de un error al guardar: el disco lleno se dice claro.
fn error_disco(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::StorageFull || matches!(e.raw_os_error(), Some(112) | Some(39) | Some(28)) {
        "el disco está lleno".into()
    } else {
        e.to_string()
    }
}

fn separar_todo(datos: &Path, ruta: &Path, calidad: u8, pistas: u8, recrear: bool, notas_ia: bool, letra: Option<(&'static str, Arc<AtomicU8>)>, t: &Trabajo, avisar: &dyn Fn(PistaLista)) -> Result<Separado, String> {
    let set = |txt: &str| {
        if let Ok(mut e) = t.etapa.lock() {
            *e = txt.to_string();
        }
    };
    let mezcla = media::decode(ruta)?;
    let cancion = ruta.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Canción".into());
    let dir = datos.join("audio");
    let _ = std::fs::create_dir_all(&dir);
    // cada pista se guarda y va a la Playlist apenas sale; las que casi no suenan se saltan
    let mut crudas: Vec<(String, Arc<Buf>)> = vec![];
    let mut vacias: Vec<String> = vec![];
    // pistas que no se pudieron guardar (p. ej. el disco lleno): su audio igual sirve para la letra y la recreación
    let mut sin_guardar: Vec<String> = vec![];
    let mut entregar = |tipo: &str, b: Buf, mostrar: bool, crudas: &mut Vec<(String, Arc<Buf>)>| -> Result<(), String> {
        if !mostrar {
            crudas.push((tipo.to_string(), Arc::new(b)));
            return Ok(());
        }
        if rms_db(&b) < -50.0 {
            vacias.push(nombre_pista(tipo).to_string());
            return Ok(());
        }
        let name = super::herramientas_ui::nombre_libre(&dir, &format!("{cancion} - {}", nombre_pista(tipo)));
        if let Err(e) = media::write_wav(&dir.join(&name), &b) {
            // antes esto cortaba todo lo que seguía (también la letra): ahora solo falta esa pista
            let _ = std::fs::remove_file(dir.join(&name));
            sin_guardar.push(format!("{} ({})", nombre_pista(tipo), error_disco(&e)));
            crudas.push((tipo.to_string(), Arc::new(b)));
            return Ok(());
        }
        let b = Arc::new(b);
        crudas.push((tipo.to_string(), b.clone()));
        avisar(PistaLista { tipo: tipo.to_string(), archivo: name, audio: b });
        Ok(())
    };
    let motor;
    #[cfg_attr(target_os = "android", allow(unused_mut))]
    let mut fallo_ia: Option<String> = None;
    if calidad < 3 {
        #[cfg(not(target_os = "android"))]
        {
            let carpeta = datos.join("separador");
            let _ = std::fs::create_dir_all(&carpeta);
            let entrada = carpeta.join("entrada.wav");
            media::write_wav(&entrada, &mezcla).map_err(|e| e.to_string())?;
            let mut fallo: Option<String> = None;
            {
                let mut listo = |tipo: &str, p: &Path| {
                    if fallo.is_some() {
                        return;
                    }
                    // con 2 pistas en «rápida» el instrumental se arma al final con lo que no es voz
                    let mostrar = pistas != 2 || matches!(tipo, "vocals" | "instrumental");
                    if let Err(e) = media::decode(p).and_then(|b| entregar(tipo, b, mostrar, &mut crudas)) {
                        fallo = Some(e);
                    }
                };
                // si la IA se cierra a mitad pero la voz ya salió, la letra se saca igual
                if let Err(e) = separar_ia(datos, &entrada, ["max", "alta", "rapida"][calidad as usize], pistas, t, &mut listo) {
                    if e == "cancelado" || fallo.is_some() || !crudas.iter().any(|c| c.0 == "vocals") {
                        return Err(fallo.unwrap_or(e));
                    }
                    fallo_ia = Some(if e.trim().is_empty() { "la IA se cerró antes de terminar".to_string() } else { e });
                }
            }
            if let Some(e) = fallo {
                return Err(e);
            }
            // rápida con 2 pistas: el instrumental es la suma de lo que no es voz
            if pistas == 2 && !crudas.iter().any(|c| c.0 == "instrumental") {
                let resto: Vec<&Buf> = crudas.iter().filter(|c| c.0 != "vocals").map(|c| &*c.1).collect();
                if let Some(suma) = sumar(&resto) {
                    crudas.retain(|c| c.0 == "vocals");
                    entregar("instrumental", suma, true, &mut crudas)?;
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
            entregar(tp, b, true, &mut crudas)?;
        }
        motor = "el separador clásico";
    }
    if t.cancelar.load(Ordering::Relaxed) {
        return Err("cancelado".into());
    }
    set("Las pistas ya están en la Playlist; sigue lo demás…");
    // recreación
    let mut leidas: Vec<(String, recrear::NotasIa)> = vec![];
    #[cfg(not(target_os = "android"))]
    if recrear && notas_ia {
        let con_notas: Vec<(&str, &Buf)> = crudas.iter().filter(|c| matches!(c.0.as_str(), "vocals" | "guitar" | "piano" | "other" | "instrumental")).map(|c| (c.0.as_str(), &*c.1)).collect();
        leidas = leer_notas_ia(datos, &con_notas, t);
        if t.cancelar.load(Ordering::Relaxed) {
            return Err("cancelado".into());
        }
    }
    // la letra, de la voz separada (con el tiempo de cada palabra)
    #[cfg_attr(target_os = "android", allow(unused_mut))]
    let (mut letra_out, mut letra_error) = (None, None);
    #[cfg(not(target_os = "android"))]
    if let Some((idioma, estado)) = letra {
        // si al empezar todavía se revisaba si está instalado, se espera la respuesta
        let desde = Instant::now();
        while estado.load(Ordering::Relaxed) == 0 && !t.cancelar.load(Ordering::Relaxed) && desde.elapsed() < Duration::from_secs(90) {
            std::thread::sleep(Duration::from_millis(200));
        }
        match crudas.iter().find(|c| c.0 == "vocals") {
            Some(_) if estado.load(Ordering::Relaxed) != 1 => letra_error = Some("falta la descarga para sacar la letra (está en esta ventana)".to_string()),
            Some(v) => match leer_letra(datos, &v.1, idioma, t) {
                Ok((_, l)) if l.is_empty() => letra_error = Some("no se entendió ninguna palabra".to_string()),
                Ok(r) => letra_out = Some(r),
                Err(e) if e == "cancelado" => return Err(e),
                Err(e) => letra_error = Some(e),
            },
            None => letra_error = Some("la canción no tiene voz".to_string()),
        }
    }
    let fallo = match (fallo_ia, sin_guardar.is_empty()) {
        (Some(e), _) => Some(e),
        (None, false) => Some(format!("no se pudieron guardar: {}", sin_guardar.join(", "))),
        _ => None,
    };
    // con la separación a medias no se recrea (faltarían instrumentos)
    let recreacion = if recrear && fallo.is_none() {
        set("Escuchando el tempo y las notas, y eligiendo los instrumentos que más se parecen…");
        let bateria = crudas.iter().find(|c| c.0 == "drums").map(|c| &*c.1);
        let fuentes: Vec<recrear::Fuente> = crudas
            .iter()
            .filter(|c| c.0 != "drums")
            .map(|c| recrear::Fuente { tipo: c.0.as_str(), audio: &*c.1, notas_ia: leidas.iter().find(|l| l.0 == c.0).map(|l| &l.1) })
            .collect();
        recrear::recrear(&mezcla, bateria, &fuentes)
    } else {
        None
    };
    // los sonidos sacados de la canción (bombo, caja, hi-hat y bajo) también quedan como archivos
    let mut muestras = vec![];
    if let Some(r) = &recreacion {
        for (tp, m, nombre) in [("bombo", &r.muestras.bombo, "Bombo"), ("caja", &r.muestras.caja, "Caja"), ("hihat", &r.muestras.hihat, "Hi-hat"), ("bajo", &r.muestras.bajo, "Bajo")] {
            let Some(m) = m else { continue };
            let b = Buf { ch: 1, sr: m.sr, data: m.audio.clone() };
            let name = super::herramientas_ui::nombre_libre(&dir, &format!("{cancion} - {nombre} (sonido)"));
            if media::write_wav(&dir.join(&name), &b).is_ok() {
                muestras.push((tp.to_string(), name, b));
            }
        }
    }
    Ok(Separado { cancion, vacias, recreacion, muestras, notas_ia: !leidas.is_empty(), motor: motor.to_string(), letra: letra_out, letra_error, fallo })
}

// ============================ partes de la ventana ============================

/// Encabezado de un paso: el número en un círculo y el título.
fn paso(ui: &mut Ui, n: u8, titulo: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 10.0, Color32::from_gray(225));
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, n.to_string(), egui::FontId::proportional(11.5), Color32::from_gray(20));
        ui.label(RichText::new(titulo).strong().size(14.0).color(Color32::WHITE));
    });
    ui.add_space(2.0);
}

/// Tarjeta que se elige con un toque: título y una línea de detalle. La elegida se ve clara.
fn tarjeta(ui: &mut Ui, tam: Vec2, elegida: bool, activa: bool, titulo: &str, detalle: &str) -> egui::Response {
    let sentido = if activa { egui::Sense::click() } else { egui::Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(tam, sentido);
    let encima = activa && resp.hovered();
    let (fondo, borde) = match (elegida, encima) {
        (true, _) => (Color32::from_gray(52), egui::Stroke::new(1.5, Color32::from_gray(235))),
        (false, true) => (Color32::from_gray(40), egui::Stroke::new(1.0, Color32::from_gray(90))),
        (false, false) => (Color32::from_gray(32), egui::Stroke::new(1.0, Color32::from_gray(52))),
    };
    let p = ui.painter_at(r.expand(1.0));
    p.rect(r, 9, fondo, borde, egui::StrokeKind::Inside);
    let tinte = if activa { 1.0 } else { 0.4 };
    let ancho_texto = r.width() - 16.0;
    let g1 = p.layout(titulo.to_string(), egui::FontId::proportional(13.5), Color32::WHITE.gamma_multiply(tinte), ancho_texto);
    let g2 = p.layout(detalle.to_string(), egui::FontId::proportional(11.0), Color32::from_gray(if elegida { 200 } else { 150 }).gamma_multiply(tinte), ancho_texto);
    let alto = g1.size().y + 2.0 + g2.size().y;
    let y = r.center().y - alto / 2.0;
    p.galley(Pos2::new(r.left() + 8.0, y), g1.clone(), Color32::WHITE);
    p.galley(Pos2::new(r.left() + 8.0, y + g1.size().y + 2.0), g2, Color32::from_gray(150));
    if activa {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Casilla con una explicación corta debajo, en gris.
fn opcion_extra(ui: &mut Ui, valor: &mut bool, titulo: &str, detalle: &str) {
    ui.checkbox(valor, RichText::new(titulo).strong());
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        ui.label(RichText::new(detalle).small().color(DIM));
    });
    ui.add_space(2.0);
}

// ============================ animaciones ============================

/// «4,2 MB de 12,6 MB · 3,1 MB/s» (o solo lo bajado si no se sabe el total).
fn texto_bajado(hecho: u64, total: u64, seg: f32) -> String {
    let mb = |b: u64| {
        let m = b as f32 / 1_000_000.0;
        if m < 10.0 {
            format!("{m:.1} MB").replace('.', ",")
        } else {
            format!("{m:.0} MB")
        }
    };
    let vel = if seg > 0.5 { format!(" · {}/s", mb((hecho as f32 / seg) as u64)) } else { String::new() };
    // algunos servidores dan el tamaño comprimido: nunca más del 100 %
    let total = if total > 0 { total.max(hecho) } else { 0 };
    if total > 0 {
        format!("{} % · {} de {}{vel}", hecho * 100 / total, mb(hecho), mb(total))
    } else {
        format!("{}{vel}", mb(hecho))
    }
}

fn suave(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn gris(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

/// Barra de avance: el relleno con un brillo que lo recorre y el texto encima (oscuro sobre lo lleno,
/// claro sobre lo vacío). Si no se sabe cuánto falta (`None`), un tramo que va y viene.
fn barra_avance(ui: &mut Ui, frac: Option<f32>, texto: &str) {
    let alto = 20.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), alto), egui::Sense::hover());
    let t = ui.input(|i| i.time) as f32;
    let radio = (alto / 2.0) as u8;
    let p = ui.painter_at(rect);
    p.rect_filled(rect, radio, Color32::from_gray(38));
    let lleno = match frac {
        // sin avance todavía: solo el fondo (un relleno mínimo parecería una perilla)
        Some(f) if f < 0.01 => Rect::from_min_size(rect.min, Vec2::new(0.0, alto)),
        Some(f) => Rect::from_min_size(rect.min, Vec2::new((rect.width() * f.clamp(0.0, 1.0)).max(alto), alto)),
        None => {
            let ancho = rect.width() * 0.3;
            let x = rect.left() + (rect.width() - ancho) * (0.5 - 0.5 * (t * 2.2).cos());
            Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(ancho, alto))
        }
    };
    if lleno.width() > 0.5 {
        p.rect_filled(lleno, radio, ACCENT2);
    }
    // brillo que cruza el relleno
    let pl = ui.painter_at(lleno);
    let x = lleno.left() - 40.0 + (t * 0.7).fract() * (lleno.width() + 80.0);
    for k in 0..8 {
        let d = k as f32 * 4.0;
        let a = (60 - k * 7) as u8;
        pl.rect_filled(Rect::from_min_max(Pos2::new(x - d - 4.0, lleno.top()), Pos2::new(x - d, lleno.bottom())), 0, Color32::from_white_alpha(a));
        pl.rect_filled(Rect::from_min_max(Pos2::new(x + d, lleno.top()), Pos2::new(x + d + 4.0, lleno.bottom())), 0, Color32::from_white_alpha(a));
    }
    let fuente = egui::FontId::proportional(11.5);
    pl.text(rect.center(), egui::Align2::CENTER_CENTER, texto, fuente.clone(), Color32::from_gray(15));
    for vacio in [Rect::from_min_max(rect.min, Pos2::new(lleno.left(), rect.bottom())), Rect::from_min_max(Pos2::new(lleno.right(), rect.top()), rect.max)] {
        if vacio.width() > 0.5 {
            ui.painter_at(vacio).text(rect.center(), egui::Align2::CENTER_CENTER, texto, fuente.clone(), Color32::from_gray(220));
        }
    }
}

/// Una flecha que cae una y otra vez en una bandeja (algo se está bajando).
fn anim_descarga(ui: &mut Ui, lado: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(lado), egui::Sense::hover());
    let p = ui.painter_at(rect.expand(2.0));
    let t = ui.input(|i| i.time) as f32;
    let c = rect.center();
    p.circle_filled(c, lado / 2.0, Color32::from_gray(34));
    let fase = (t * 0.9).fract();
    // la bandeja se hunde un poco cuando cae la flecha
    let golpe = if fase > 0.68 { ((fase - 0.68) / 0.32 * std::f32::consts::PI).sin() * 2.5 } else { 0.0 };
    let (w, yb) = (lado * 0.46, rect.top() + lado * 0.72 + golpe);
    let trazo = egui::Stroke::new(2.5, ACCENT);
    p.line(vec![Pos2::new(c.x - w / 2.0, yb - 7.0), Pos2::new(c.x - w / 2.0, yb), Pos2::new(c.x + w / 2.0, yb), Pos2::new(c.x + w / 2.0, yb - 7.0)], trazo);
    // la flecha: entra arriba, acelera al caer y se apaga al llegar
    let caida = (fase / 0.7).min(1.0);
    let y = rect.top() + lado * 0.2 + (yb - 5.0 - rect.top() - lado * 0.2) * caida * caida;
    let alfa = (suave(0.0, 0.12, fase) * (1.0 - suave(0.6, 0.72, fase)) * 255.0) as u8;
    let col = Color32::from_white_alpha(alfa).gamma_multiply(0.9);
    let flecha = egui::Stroke::new(2.5, col);
    p.line_segment([Pos2::new(c.x, y - lado * 0.24), Pos2::new(c.x, y)], flecha);
    p.line(vec![Pos2::new(c.x - 5.5, y - 5.5), Pos2::new(c.x, y), Pos2::new(c.x + 5.5, y - 5.5)], flecha);
}

/// Una onda que corre de izquierda a derecha y se abre en las pistas que se están separando
/// (voz, batería, bajo…), cada una con su propio movimiento.
fn anim_separar(ui: &mut Ui, pistas: u8, avance: f32) {
    let n = pistas.clamp(2, 6) as usize;
    let nombres: &[&str] = match n {
        2 => &["voz", "instrumental"],
        6 => &["voz", "batería", "bajo", "guitarra", "piano", "otros"],
        _ => &["voz", "batería", "bajo", "otros"],
    };
    let alto = 84.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), alto), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 10, Color32::from_gray(22));
    let t = ui.input(|i| i.time) as f32;
    let area = rect.shrink2(Vec2::new(10.0, 8.0));
    let carril = area.height() / n as f32;
    let tonos = [235u8, 200, 170, 215, 150, 185];
    let cols = (area.width() / 4.0) as usize;
    for i in 0..cols {
        let u = i as f32 / cols as f32;
        let x = area.left() + u * area.width();
        // a la izquierda es una sola mezcla; entre el 30 % y el 65 % se abre en pistas
        let s = suave(0.3, 0.65, u);
        // lo ya separado brilla un poco más
        let luz = if u < 0.3 + 0.7 * avance { 1.0 } else { 0.72 };
        let mezcla = ((u * 21.0 - t * 4.2).sin() * 0.5 + 0.5) * ((u * 7.7 - t * 1.9).sin() * 0.3 + 0.7);
        for k in 0..n {
            let fk = k as f32;
            let y = area.center().y + (fk - (n as f32 - 1.0) / 2.0) * carril * s;
            let propia = (u * (11.0 + fk * 6.0) - t * (3.0 + fk * 0.8) + fk).sin() * 0.5 + 0.5;
            let a = mezcla + (propia - mezcla) * s;
            let h_max = area.height() * 0.9 + (carril * 0.8 - area.height() * 0.9) * s;
            let h = h_max * (0.12 + 0.88 * a);
            let g = gris(225, tonos[k % tonos.len()], s);
            let col = Color32::from_gray(g).gamma_multiply(luz * (0.55 + 0.45 * s));
            p.line_segment([Pos2::new(x, y - h / 2.0), Pos2::new(x, y + h / 2.0)], egui::Stroke::new(2.0, col));
        }
    }
    // el nombre de cada pista a la derecha
    let fuente = egui::FontId::proportional(10.5);
    for (k, nombre) in nombres.iter().enumerate() {
        let y = area.center().y + (k as f32 - (n as f32 - 1.0) / 2.0) * carril;
        let pos = Pos2::new(area.right(), y);
        let g = p.layout_no_wrap(nombre.to_string(), fuente.clone(), Color32::from_gray(235));
        let fondo = Rect::from_min_size(Pos2::new(pos.x - g.size().x - 6.0, y - g.size().y / 2.0 - 1.0), g.size() + Vec2::new(6.0, 2.0));
        p.rect_filled(fondo, 4, Color32::from_black_alpha(170));
        p.galley(Pos2::new(fondo.left() + 3.0, fondo.top() + 1.0), g, Color32::from_gray(235));
    }
}

/// Lo que se ve mientras se baja e instala Python, el motor de IA o el lector de notas.
fn panel_instalacion(ui: &mut Ui, inst: &Instalacion) {
    let titulo = inst.titulo.lock().map(|x| x.clone()).unwrap_or_default();
    let detalle = inst.detalle.lock().map(|x| x.clone()).unwrap_or_default();
    let (paso, pasos) = (inst.paso.load(Ordering::Relaxed), inst.pasos.load(Ordering::Relaxed));
    let (bajado, total) = (inst.bajado.load(Ordering::Relaxed), inst.total.load(Ordering::Relaxed));
    let (acum, estimado) = (inst.acumulado.load(Ordering::Relaxed), inst.estimado.load(Ordering::Relaxed));
    let seg = inst.desde.lock().ok().and_then(|d| *d).map(|d| d.elapsed().as_secs_f32()).unwrap_or(0.0);
    egui::Frame::new().fill(Color32::from_gray(26)).corner_radius(10).inner_margin(10.0).show(ui, |ui| {
        ui.horizontal(|ui| {
            anim_descarga(ui, 44.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(&titulo).strong());
                let mut linea = format!("Paso {paso} de {pasos}");
                if !detalle.is_empty() {
                    linea += &format!(" · {detalle}");
                }
                ui.label(RichText::new(linea).small().color(DIM));
            });
        });
        ui.add_space(4.0);
        // el archivo de ahora
        if total > 0 {
            barra_avance(ui, Some(bajado as f32 / total as f32), &texto_bajado(bajado, total, 0.0));
        } else {
            barra_avance(ui, None, "");
        }
        // todo el paso
        if estimado > 0 {
            let hecho = acum + bajado;
            ui.add_space(2.0);
            let f = (hecho as f32 / estimado as f32).min(1.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 2, Color32::from_gray(45));
            ui.painter().rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width() * f, r.height())), 2, ACCENT);
            ui.label(RichText::new(format!("En total: {} (de unos {})", texto_bajado(hecho, 0, seg), texto_bajado(estimado.max(hecho), 0, 0.0))).small().color(DIM));
        }
    });
    ui.ctx().request_repaint_after(Duration::from_millis(16));
}

/// Una descarga a medias, para ver la animación en las pruebas (`--plugins separador` con NN_SEP_INSTALANDO).
#[cfg(not(target_os = "android"))]
pub(super) fn instalacion_de_muestra() -> Arc<Instalacion> {
    let i = Instalacion::default();
    i.pasos.store(3, Ordering::Relaxed);
    i.paso_nuevo(2, "Descargando el motor de IA", 300_000_000);
    i.poner("Descargando el motor de IA", "torch");
    i.acumulado.store(96_000_000, Ordering::Relaxed);
    i.bajado.store(41_500_000, Ordering::Relaxed);
    i.total.store(115_000_000, Ordering::Relaxed);
    if let Ok(mut d) = i.desde.lock() {
        *d = Some(Instant::now() - Duration::from_secs(52));
    }
    Arc::new(i)
}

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
    # sin ffmpeg: las pistas se escriben con soundfile (WAV)
    Separator.check_ffmpeg_installed = lambda self: None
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
}

/// Lo que vuelve del hilo.
pub(super) struct Separado {
    pub cancion: String,
    /// (tipo, archivo guardado, audio)
    pub pistas: Vec<(String, String, Buf)>,
    /// pistas casi en silencio que se saltaron
    pub vacias: Vec<String>,
    pub recreacion: Option<Recreacion>,
    /// sonidos sacados de la canción: (bombo, caja, hihat o bajo; archivo guardado; audio)
    pub muestras: Vec<(String, String, Buf)>,
    /// ¿las notas las leyó la IA?
    pub notas_ia: bool,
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
    /// lector de notas con IA (Basic Pitch): 0 = revisando, 1 = instalado, 2 = falta
    pub notas: Arc<AtomicU8>,
    /// leer las notas con IA al recrear
    pub usar_notas: bool,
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
            notas: Arc::new(AtomicU8::new(0)),
            usar_notas: true,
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
    [dir.join("motor"), dir.join("..").join("..").join("motor"), dir.join("..").join("..").join("..").join("motor")]
        .into_iter()
        .find(|m| m.join("python").join("python.exe").is_file())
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

/// Baja un archivo a `ruta` mostrando el avance en `linea`.
#[cfg(not(target_os = "android"))]
fn bajar_archivo(url: &str, ruta: &Path, texto: &str, avisar: &dyn Fn(String)) -> Result<(), String> {
    avisar(format!("{texto}…"));
    let agente: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(15))).user_agent("NoNameStudio").build().into();
    let mut r = agente.get(url).call().map_err(|e| format!("no se pudo bajar {url} ({e}); revisa tu conexión"))?;
    let total: u64 = r.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut lector = r.body_mut().with_config().limit(500_000_000).reader();
    let mut archivo = std::fs::File::create(ruta).map_err(|e| format!("no se pudo guardar {}: {e}", ruta.display()))?;
    let mut buf = vec![0u8; 64 * 1024];
    let (mut bajado, mut ultimo) = (0u64, u64::MAX);
    loop {
        let n = lector.read(&mut buf).map_err(|e| format!("se cortó la descarga ({e}); revisa tu conexión"))?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut archivo, &buf[..n]).map_err(|e| format!("no se pudo guardar {}: {e}", ruta.display()))?;
        bajado += n as u64;
        let paso = if total > 0 { bajado * 100 / total } else { bajado / 1_000_000 };
        if paso != ultimo {
            ultimo = paso;
            avisar(if total > 0 { format!("{texto}… {paso}%") } else { format!("{texto}… {paso} MB") });
        }
    }
    if total > 0 && bajado < total {
        return Err("la descarga quedó incompleta; revisa tu conexión".into());
    }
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
/// sin instalador, sin tocar el Python que tenga la PC). Va escribiendo el avance en `linea`.
#[cfg(not(target_os = "android"))]
fn instalar_python(linea: &Mutex<String>, ctx: &Option<egui::Context>) -> Result<(), String> {
    let avisar = |t: String| {
        if let Ok(mut x) = linea.lock() {
            *x = t;
        }
        if let Some(c) = ctx {
            c.request_repaint();
        }
    };
    let destino = python_propio_dir().ok_or("no se encontró la carpeta de datos de Windows")?;
    // lo que haya quedado de un intento anterior a medias
    let _ = std::fs::remove_dir_all(&destino);
    std::fs::create_dir_all(destino.join("Lib").join("site-packages")).map_err(|e| format!("no se pudo crear {}: {e}", destino.display()))?;
    let zip = std::env::temp_dir().join("NoNameStudio-python.zip");
    bajar_archivo(PYTHON_PORTATIL, &zip, "Bajando Python de python.org", &avisar)?;
    avisar("Preparando Python…".into());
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
    bajar_archivo(GET_PIP, &get_pip, "Bajando pip", &avisar)?;
    avisar("Instalando pip…".into());
    let mut c = std::process::Command::new(destino.join("python.exe"));
    c.arg("-s").arg(&get_pip).args(["--no-warn-script-location", "--disable-pip-version-check"]).env("PYTHONNOUSERSITE", "1").env_remove("PYTHONPATH").env_remove("PYTHONHOME");
    let r = correr(c);
    let _ = std::fs::remove_file(&get_pip);
    r.map_err(|e| format!("no se pudo instalar pip: {e}"))?;
    avisar("Python listo. Ahora el separador con IA…".into());
    Ok(())
}

/// Volumen medio en dB.
fn rms_db(b: &Buf) -> f32 {
    let n = b.data.len().max(1) as f32;
    let r = (b.data.iter().map(|v| v * v).sum::<f32>() / n).sqrt();
    20.0 * r.max(1e-9).log10()
}

use recrear::sumar;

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
        .or_else(|_| motor_dir().map(|m| m.join("modelos")).ok_or(()))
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
            let notas = self.separador.notas.clone();
            notas.store(0, Ordering::Relaxed);
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                // solo cuenta el Python de la app (motor o el que bajó): el de la PC puede ser de otra versión
                if motor_dir().is_none() && !python_propio_dir().is_some_and(|d| d.join("python.exe").is_file()) {
                    notas.store(2, Ordering::Relaxed);
                    ia.store(3, Ordering::Relaxed);
                    if let Some(c) = ctx {
                        c.request_repaint();
                    }
                    return;
                }
                let r = python().args(["-c", "import importlib.util as u,sys;sys.exit(0 if u.find_spec('basic_pitch') and u.find_spec('onnxruntime') else 1)"]).status();
                notas.store(if r.is_ok_and(|s| s.success()) { 1 } else { 2 }, Ordering::Relaxed);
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
        }
    }

    /// Instala audio-separator con pip (lo pide el usuario con el botón). Si no hay Python, primero baja
    /// el instalador oficial de python.org y lo instala solo, sin ventanas.
    #[cfg(not(target_os = "android"))]
    fn separador_instalar(&mut self, solo_notas: bool) {
        let linea = Arc::new(Mutex::new("Empezando…".to_string()));
        let fin = Arc::new(Mutex::new(None));
        self.separador.instalando = Some((linea.clone(), fin.clone()));
        let ctx = self.ctx.clone();
        let falta_python = self.separador.ia.load(Ordering::Relaxed) == 3;
        std::thread::spawn(move || {
            if falta_python {
                if let Err(e) = instalar_python(&linea, &ctx) {
                    if let Ok(mut x) = linea.lock() {
                        *x = e;
                    }
                    if let Ok(mut f) = fin.lock() {
                        *f = Some(false);
                    }
                    if let Some(c) = ctx {
                        c.request_repaint();
                    }
                    return;
                }
            }
            // Basic Pitch pide versiones viejas de numpy y tensorflow: se instala sin ellas y corre con onnxruntime
            let mut pasos: Vec<Vec<&str>> = vec![];
            let pip = ["-m", "pip", "install", "--prefer-binary", "--disable-pip-version-check", "--no-warn-script-location"];
            if !solo_notas {
                pasos.push([&pip[..], &["audio-separator[cpu]", "audioread"]].concat());
            }
            pasos.push([&pip[..], &["onnxruntime", "pretty_midi", "mir_eval", "resampy", "librosa", "scikit-learn"]].concat());
            pasos.push([&pip[..], &["--no-deps", "basic-pitch"]].concat());
            let mut ok = true;
            for args in pasos {
                let hijo = python().args(&args).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn();
                ok &= match hijo {
                    Ok(mut h) => {
                        // el error de pip llega por stderr: se guarda para mostrarlo
                        let errores = h.stderr.take().map(|mut e| {
                            std::thread::spawn(move || {
                                let mut t = String::new();
                                let _ = e.read_to_string(&mut t);
                                t
                            })
                        });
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
                        let bien = h.wait().map(|s| s.success()).unwrap_or(false);
                        let err = errores.and_then(|t| t.join().ok()).unwrap_or_default();
                        if !bien {
                            if let Ok(mut x) = linea.lock() {
                                *x = ultimo_error(&err);
                            }
                        }
                        bien
                    }
                    Err(e) => {
                        if let Ok(mut x) = linea.lock() {
                            *x = format!("no se pudo abrir Python: {e}");
                        }
                        false
                    }
                };
                if !ok {
                    break;
                }
            }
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
        let notas_ia = recrear && self.separador.instrumentos && self.separador.usar_notas && self.separador.notas.load(Ordering::Relaxed) == 1;
        let tx = self.file_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = separar_todo(&datos, &ruta, calidad, pistas, recrear, notas_ia, &hilo);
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
        let acordes = s.recreacion.as_ref().map(|r| r.nombres_acordes.iter().take(8).cloned().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        resumen.texto = format!(
            "«{}» separada con {}: {} pistas{}{}{}{}{}",
            s.cancion,
            s.motor,
            resumen.pistas.len(),
            extra,
            if s.vacias.is_empty() { String::new() } else { format!(" · sin sonido (no se pusieron): {}", s.vacias.join(", ")) },
            if acordes.is_empty() { String::new() } else { format!(" · acordes: {acordes}…") },
            if sonidos.is_empty() { String::new() } else { format!(" · sonidos sacados de la canción: {}", sonidos.iter().map(|x| match x.0.as_str() { "bombo" => "bombo", "caja" => "caja", "hihat" => "hi-hat", _ => "bajo" }).collect::<Vec<_>>().join(", ")) },
            if instrumentos.is_empty() { String::new() } else { format!(" · instrumentos: {instrumentos}{}", if s.notas_ia { " (notas leídas con IA)" } else { "" }) }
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
            ("Rápida", ""),
            ("Clásica", "Sin inteligencia artificial: al instante, pero con más mezcla entre pistas"),
        ];
        ui.horizontal_wrapped(|ui| {
            // solo tres motores: Máxima, Alta y Clásica
            for (i, (n, a)) in opciones.iter().enumerate().filter(|(i, _)| *i != 2) {
                let disponible = i == 3 || (ia == 1 && !movil);
                let r = ui.add_enabled(disponible, egui::Button::selectable(self.separador.calidad == i as u8, *n).min_size(Vec2::new(0.0, alto))).on_hover_text(*a);
                if r.clicked() {
                    self.separador.calidad = i as u8;
                }
            }
        });
        if self.separador.calidad == 2 {
            self.separador.calidad = 1;
        }
        // sin IA (no instalada): Clásica; mientras se revisa, se deja lo elegido
        if self.separador.calidad < 3 && ia >= 2 {
            self.separador.calidad = 3;
        }
        if let Some(d) = self.separador.duracion {
            let min = (d * VECES[self.separador.calidad as usize] / 60.0).ceil().max(1.0);
            let txt = if self.separador.calidad == 3 { "Tarda unos segundos.".to_string() } else { format!("Para esta canción ({}:{:02}): unos {min:.0} minutos.", d as u32 / 60, d as u32 % 60) };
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
                let txt = if ia == 3 { "Para la separación con IA hace falta Python y el paquete audio-separator: la app los baja e instala sola." } else { "El separador con IA (audio-separator) no está instalado." };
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
                            self.msg = if ok { "Separador con IA instalado.".into() } else { format!("No se pudo instalar el separador con IA: {}", linea.lock().map(|l| l.clone()).unwrap_or_default()) };
                            self.separador_revisar();
                        }
                    }
                } else {
                    let boton = if ia == 3 { "Instalar Python y el separador con IA (baja unos 320 MB de Internet)" } else { "Instalar el separador con IA (baja unos 300 MB de Internet)" };
                    if ui.add(egui::Button::new(boton).min_size(Vec2::new(0.0, alto))).on_hover_text(if ia == 3 { PYTHON_PORTATIL } else { "" }).clicked() {
                        self.separador_instalar(false);
                    }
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
            ui.checkbox(&mut self.separador.instrumentos, "Tocarla también con los instrumentos del estudio").on_hover_text("Arma un patrón «Recreación»: la batería y el bajo con sus mismos sonidos sacados de la canción, y cada pista con el instrumento de NN Banco que más se parece, todo editable");
            #[cfg(not(target_os = "android"))]
            ui.add_enabled_ui(self.separador.instrumentos, |ui| match self.separador.notas.load(Ordering::Relaxed) {
                1 => {
                    ui.checkbox(&mut self.separador.usar_notas, "Leer las notas reales con IA (Basic Pitch)").on_hover_text("Lee las notas de cada pista (también acordes y varias notas a la vez) en vez de adivinar los acordes. Tarda unos segundos más.");
                }
                0 => {}
                _ => {
                    ui.label(RichText::new("Para leer las notas reales de cada pista hace falta Basic Pitch (lector de notas con IA).").small().color(DIM));
                    if self.separador.instalando.is_none() && self.separador.ia.load(Ordering::Relaxed) != 3 && ui.add(egui::Button::new("Instalar el lector de notas (unos 60 MB)").min_size(Vec2::new(0.0, alto))).clicked() {
                        self.separador_instalar(true);
                    }
                }
            });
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
#[allow(unused_variables)]
fn separar_todo(datos: &Path, ruta: &Path, calidad: u8, pistas: u8, recrear: bool, notas_ia: bool, t: &Trabajo) -> Result<Separado, String> {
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
    let mut leidas: Vec<(String, recrear::NotasIa)> = vec![];
    #[cfg(not(target_os = "android"))]
    if recrear && notas_ia {
        let con_notas: Vec<(&str, &Buf)> = crudas.iter().filter(|c| matches!(c.0.as_str(), "vocals" | "guitar" | "piano" | "other" | "instrumental")).map(|c| (c.0.as_str(), &c.1)).collect();
        leidas = leer_notas_ia(datos, &con_notas, t);
        if t.cancelar.load(Ordering::Relaxed) {
            return Err("cancelado".into());
        }
    }
    let recreacion = if recrear {
        set("Escuchando el tempo y las notas, y eligiendo los instrumentos que más se parecen…");
        let bateria = crudas.iter().find(|c| c.0 == "drums").map(|c| &c.1);
        let fuentes: Vec<recrear::Fuente> = crudas
            .iter()
            .filter(|c| c.0 != "drums")
            .map(|c| recrear::Fuente { tipo: c.0.as_str(), audio: &c.1, notas_ia: leidas.iter().find(|l| l.0 == c.0).map(|l| &l.1) })
            .collect();
        recrear::recrear(&mezcla, bateria, &fuentes)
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
    Ok(Separado { cancion, pistas: pistas_out, vacias, recreacion, muestras, notas_ia: !leidas.is_empty(), motor: motor.to_string() })
}

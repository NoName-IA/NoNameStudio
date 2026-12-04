//! Actualizar la app sola desde el repositorio de GitHub (NoName-IA/NoNameStudio), sin Releases:
//! la versión publicada es la que está en la rama main. Se lee `Cargo.toml` (número de versión) y
//! `NOVEDADES.md` (qué trae), y se baja `dist/NoNameStudio.exe` o `dist/NoNameStudio.apk` de ese
//! mismo commit. Así, hacer commit + push con la versión nueva ya es publicarla.
//! - PC: baja el NoNameStudio.exe nuevo junto al actual, los cambia de nombre (Windows deja renombrar
//!   un .exe abierto) y abre el nuevo. El motor de separación (carpeta `motor`) no se toca.
//! - Android: lo baja el sistema (DownloadManager, a Descargas) y abre el instalador: Android siempre
//!   pide un toque en «Instalar» cuando la app no viene de la Play Store.
use std::time::Duration;

pub const REPO: &str = "NoName-IA/NoNameStudio";

/// Una versión publicada más nueva que la instalada.
#[derive(Clone, Debug, PartialEq)]
pub struct Nueva {
    pub version: String,
    pub notas: String,
    pub url: String,
    pub tam: u64,
}

pub fn version_actual() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn partes(v: &str) -> [u32; 3] {
    let mut r = [0; 3];
    for (i, p) in v.trim().trim_start_matches(['v', 'V']).split(['.', '-', '+']).take(3).enumerate() {
        r[i] = p.trim().parse().unwrap_or(0);
    }
    r
}

/// ¿`a` es más nueva que `b`? (1.10.0 > 1.9.0)
pub fn es_mas_nueva(a: &str, b: &str) -> bool {
    partes(a) > partes(b)
}

fn agente(limite: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(limite).timeout_connect(Some(Duration::from_secs(15))).user_agent("NoNameStudio-actualizador").build().into()
}

fn texto_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(c) => format!("GitHub respondió {c}"),
        ureq::Error::Io(_) | ureq::Error::ConnectionFailed | ureq::Error::HostNotFound => "sin conexión a Internet".into(),
        ureq::Error::Timeout(_) => "Internet muy lento (se agotó el tiempo)".into(),
        e => e.to_string(),
    }
}

/// Commit de main en este momento (para bajar todo del mismo commit aunque llegue otro mientras tanto).
fn commit_main() -> Option<String> {
    let url = format!("https://api.github.com/repos/{REPO}/commits/main");
    let mut r = agente(Some(Duration::from_secs(15))).get(&url).header("Accept", "application/vnd.github.sha").call().ok()?;
    let sha = r.body_mut().read_to_string().ok()?.trim().to_string();
    (sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit())).then_some(sha)
}

fn crudo(rama: &str, ruta: &str) -> String {
    format!("https://raw.githubusercontent.com/{REPO}/{rama}/{ruta}")
}

fn leer_texto(url: &str) -> Result<String, String> {
    let mut r = agente(Some(Duration::from_secs(20))).get(url).call().map_err(texto_error)?;
    r.body_mut().read_to_string().map_err(|e| e.to_string())
}

/// La sección `## <versión>` de NOVEDADES.md.
pub fn notas_de(novedades: &str, version: &str) -> String {
    let mut dentro = false;
    let mut out = vec![];
    for l in novedades.lines() {
        if let Some(v) = l.strip_prefix("## ") {
            if dentro {
                break;
            }
            dentro = v.trim() == version;
            continue;
        }
        if dentro {
            out.push(l);
        }
    }
    out.join("\n").trim().to_string()
}

/// Mira en GitHub (rama main) si hay una versión más nueva. `Ok(None)` = ya tienes la última.
pub fn buscar() -> Result<Option<Nueva>, String> {
    let rama = commit_main().unwrap_or_else(|| "main".into());
    let cargo = leer_texto(&crudo(&rama, "Cargo.toml"))?;
    let Some(version) = cargo.lines().find_map(|l| l.strip_prefix("version = \"").and_then(|x| x.strip_suffix('"'))).map(str::to_string) else {
        return Err("no se pudo leer la versión publicada".into());
    };
    // NN_VERSION_FINGIDA=1.0.0: hacer como si la app fuera más vieja (pruebas)
    let actual = std::env::var("NN_VERSION_FINGIDA").unwrap_or_else(|_| version_actual().to_string());
    if !es_mas_nueva(&version, &actual) {
        return Ok(None);
    }
    let notas = leer_texto(&crudo(&rama, "NOVEDADES.md")).map(|t| notas_de(&t, &version)).unwrap_or_default();
    let archivo = if cfg!(target_os = "android") { "dist/NoNameStudio.apk" } else { "dist/NoNameStudio.exe" };
    let url = crudo(&rama, archivo);
    // tamaño (para mostrarlo y comprobar que la descarga llegó completa)
    let tam = agente(Some(Duration::from_secs(15))).head(&url).call().ok().and_then(|r| r.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok())).unwrap_or(0);
    Ok(Some(Nueva { version, notas, url, tam }))
}

// ---------------------------------------------------------------- PC

/// Borra lo que quedó de una actualización anterior (el .exe viejo).
#[cfg(not(target_os = "android"))]
pub fn limpiar() {
    if let Ok(exe) = std::env::current_exe() {
        let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        for x in ["viejo", "nuevo"] {
            let _ = std::fs::remove_file(exe.with_file_name(format!("{stem}.{x}.exe")));
        }
    }
}

/// Script de los accesos directos de la app (escritorio, menú Inicio y barra de tareas).
/// - `NN_MODO=listar`: escribe «ANTES <destino>» por cada acceso directo de la app y las carpetas
///   «DESCARGAS <ruta>» y «ESCRITORIO <ruta>».
/// - `NN_MODO=aplicar`: el del escritorio se borra y se crea uno nuevo («NoName Studio») que abre `NN_EXE`
///   (también si había varios); los del menú Inicio y la barra de tareas pasan a abrir `NN_EXE`. Si no hay
///   ninguno y `NN_CREAR=1`, crea el del escritorio.
#[cfg(windows)]
const SCRIPT_ACCESOS: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$exe = $env:NN_EXE
$sh = New-Object -ComObject WScript.Shell
$esc = [Environment]::GetFolderPath('Desktop')
$lnks = @()
$lnks += Get-ChildItem -LiteralPath $esc -Filter *.lnk
$lnks += Get-ChildItem -LiteralPath ([Environment]::GetFolderPath('Programs')) -Recurse -Filter *.lnk
$lnks += Get-ChildItem -LiteralPath "$env:APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar" -Filter *.lnk
$mios = @($lnks | Where-Object { $_ } | Where-Object { [IO.Path]::GetFileName($sh.CreateShortcut($_.FullName).TargetPath) -match '^NoNameStudio( \(\d+\))?\.exe$' })
if ($env:NN_MODO -eq 'listar') {
    foreach ($l in $mios) { 'ANTES ' + $sh.CreateShortcut($l.FullName).TargetPath }
    'DESCARGAS ' + (New-Object -ComObject Shell.Application).Namespace('shell:Downloads').Self.Path
    'ESCRITORIO ' + $esc
    exit 0
}
function Poner($s) { $s.TargetPath = $exe; $s.WorkingDirectory = Split-Path $exe; $s.IconLocation = "$exe,0"; $s.Description = 'NoName Studio'; $s.Save() }
$cambios = 0
$enEsc = @($mios | Where-Object { $_.DirectoryName -eq $esc })
$nuevo = Join-Path $esc 'NoName Studio.lnk'
$malEsc = ($enEsc.Count -gt 1) -or @($enEsc | Where-Object { $_.FullName -ne $nuevo -or $sh.CreateShortcut($_.FullName).TargetPath -ne $exe -or $sh.CreateShortcut($_.FullName).IconLocation -ne "$exe,0" }).Count -gt 0
if ($malEsc -or ($mios.Count -eq 0 -and $env:NN_CREAR -eq '1')) {
    # el viejo se borra y queda uno nuevo
    foreach ($l in $enEsc) { Remove-Item -LiteralPath $l.FullName -Force }
    Poner ($sh.CreateShortcut($nuevo)); $cambios++
}
foreach ($l in @($mios | Where-Object { $_.DirectoryName -ne $esc })) {
    $s = $sh.CreateShortcut($l.FullName)
    if ($s.TargetPath -ne $exe -or $s.IconLocation -ne "$exe,0") { Poner $s; $cambios++ }
}
# que Windows vuelva a dibujar los iconos (si no, a veces queda el viejo)
if ($cambios -gt 0) { & "$env:SystemRoot\System32\ie4uinit.exe" -show }
"#;

#[cfg(windows)]
fn correr_accesos(modo: &str, exe: &str, crear: bool) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", SCRIPT_ACCESOS])
        .env("NN_MODO", modo)
        .env("NN_EXE", exe)
        .env("NN_CREAR", if crear { "1" } else { "0" })
        .stderr(std::process::Stdio::null())
        .creation_flags(0x0800_0000);
    let out = c.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

/// ¿La carpeta es una instalación de la app (la del instalador o una con el motor de IA)?
#[cfg(windows)]
fn es_instalacion(dir: &std::path::Path) -> bool {
    dir.join("motor").join("python").join("python.exe").is_file() || dir.join("unins000.exe").is_file()
}

/// Al abrir una versión nueva (en otro hilo):
/// - si la versión vieja estaba instalada (con su motor) en otra carpeta, el .exe nuevo se copia encima
///   del viejo, y así no hay que volver a bajar ni a copiar el motor;
/// - el acceso directo viejo del escritorio se borra y se crea uno nuevo; los del menú Inicio y la barra
///   de tareas pasan a abrir la versión nueva;
/// - se borran los instaladores y .exe viejos de NoName Studio que quedaron en Descargas y el escritorio.
///
/// `carpetas_viejas` recibe las carpetas de las versiones anteriores (para buscar ahí el motor).
/// Una versión más vieja que la última que hizo esto no toca nada, y tampoco las pruebas desde `target\`.
#[cfg(not(target_os = "android"))]
pub fn accesos_directos(carpetas_viejas: impl FnOnce(Vec<std::path::PathBuf>) + Send + 'static) {
    #[cfg(not(windows))]
    let _ = carpetas_viejas;
    #[cfg(windows)]
    std::thread::spawn(move || {
        use std::path::PathBuf;
        let Ok(exe) = std::env::current_exe() else { return };
        let ruta = exe.to_string_lossy().to_string();
        let nombre = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ruta.to_lowercase().contains("\\target\\") || !nombre.starts_with("nonamestudio") || nombre.contains("viejo") || nombre.contains("nuevo") || nombre.contains("piano") {
            return;
        }
        let Ok(local) = std::env::var("LOCALAPPDATA") else { return };
        let carpeta = PathBuf::from(local).join("NoName Studio");
        let marca = carpeta.join("acceso_directo.txt");
        let anterior = std::fs::read_to_string(&marca).ok().map(|t| t.trim().to_string());
        let actual = version_actual();
        if anterior.as_deref().is_some_and(|v| es_mas_nueva(v, actual)) {
            return;
        }
        let Some(lista) = correr_accesos("listar", &ruta, false) else { return };
        let mut viejos: Vec<PathBuf> = vec![];
        let mut limpiar_en: Vec<PathBuf> = vec![];
        for l in lista.lines().map(str::trim) {
            if let Some(r) = l.strip_prefix("ANTES ") {
                let p = PathBuf::from(r);
                if p != exe && !viejos.contains(&p) {
                    viejos.push(p);
                }
            } else if let Some(r) = l.strip_prefix("DESCARGAS ").or_else(|| l.strip_prefix("ESCRITORIO ")) {
                limpiar_en.push(PathBuf::from(r));
            }
        }
        // si la versión vieja está instalada en otra carpeta, esta toma su lugar
        let mut destino = exe.clone();
        if !exe.parent().is_some_and(es_instalacion) {
            if let Some(v) = viejos.iter().find(|v| v.is_file() && v.parent().is_some_and(es_instalacion)) {
                if std::fs::copy(&exe, v).is_ok() {
                    destino = v.clone();
                }
            }
        }
        let dest_txt = destino.to_string_lossy().to_string();
        if correr_accesos("aplicar", &dest_txt, anterior.is_none()).is_none() {
            return;
        }
        // instaladores y copias viejas en Descargas y el escritorio
        let fecha = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let mia = fecha(&exe);
        for dir in &limpiar_en {
            let Ok(entradas) = std::fs::read_dir(dir) else { continue };
            for e in entradas.flatten() {
                let p = e.path();
                if p == exe || p == destino || !p.is_file() {
                    continue;
                }
                let n = e.file_name().to_string_lossy().to_string();
                let Some(sin_ext) = n.strip_suffix(".exe").or_else(|| n.strip_suffix(".EXE")) else { continue };
                // «NoNameStudio (2)» → «NoNameStudio»
                let base = match sin_ext.rfind(" (") {
                    Some(i) if sin_ext.ends_with(')') && sin_ext[i + 2..sin_ext.len() - 1].chars().all(|c| c.is_ascii_digit()) => &sin_ext[..i],
                    _ => sin_ext,
                };
                let borrar = if let Some(v) = base.strip_prefix("NoNameStudio-Setup-") {
                    // instalador de esta versión o de una anterior
                    v.chars().all(|c| c.is_ascii_digit() || c == '.') && !es_mas_nueva(v, actual)
                } else if base == "NoNameStudio" {
                    // otra copia del programa que no es más nueva que esta
                    matches!((fecha(&p), mia), (Some(a), Some(b)) if a <= b)
                } else {
                    false
                };
                if borrar {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
        let _ = std::fs::create_dir_all(&carpeta);
        let _ = std::fs::write(&marca, actual);
        carpetas_viejas(viejos.iter().filter_map(|v| v.parent().map(|d| d.to_path_buf())).collect());
    });
}

/// Comienzo del aviso de que lo publicado no es más nuevo (para no volver a bajarlo).
pub const NO_ES_NUEVA: &str = "lo publicado en GitHub todavía es la versión";

/// Versión escrita en las propiedades de un .exe de Windows (la «ProductVersion» que pone build.rs).
pub fn version_de_exe(datos: &[u8]) -> Option<String> {
    let clave: Vec<u8> = "ProductVersion".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let i = datos.windows(clave.len()).rposition(|w| w == clave.as_slice())? + clave.len();
    // después de la clave: su cero final y el relleno, y luego el valor (UTF-16 hasta un cero)
    let mut j = i;
    while j + 1 < datos.len() && datos[j] == 0 && datos[j + 1] == 0 {
        j += 2;
    }
    let mut v = String::new();
    while j + 1 < datos.len() && v.len() < 32 {
        let c = u16::from_le_bytes([datos[j], datos[j + 1]]);
        if c == 0 {
            break;
        }
        v.push(char::from_u32(c as u32)?);
        j += 2;
    }
    (!v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.')).then_some(v)
}

/// Baja el .exe nuevo junto al actual. `avance` recibe 0..1.
#[cfg(not(target_os = "android"))]
pub fn bajar(n: &Nueva, avance: &dyn Fn(f32)) -> Result<std::path::PathBuf, String> {
    use std::io::{Read, Write};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let nuevo = exe.with_file_name(format!("{stem}.nuevo.exe"));
    // con límite: si la conexión se queda colgada no se queda «bajando» para siempre
    let mut r = agente(Some(Duration::from_secs(20 * 60))).get(&n.url).call().map_err(texto_error)?;
    let total = r.body().content_length().unwrap_or(n.tam).max(1);
    let mut lector = r.body_mut().with_config().limit(2_000_000_000).reader();
    let mut f = std::fs::File::create(&nuevo).map_err(|e| format!("no se pudo escribir en la carpeta de la app: {e}"))?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut hecho = 0u64;
    loop {
        let k = lector.read(&mut buf).map_err(|e| e.to_string())?;
        if k == 0 {
            break;
        }
        f.write_all(&buf[..k]).map_err(|e| e.to_string())?;
        hecho += k as u64;
        avance((hecho as f32 / total as f32).min(1.0));
    }
    drop(f);
    // que sea un programa de Windows completo
    let mut cab = [0u8; 2];
    let ok = std::fs::File::open(&nuevo).and_then(|mut f| f.read_exact(&mut cab)).is_ok() && &cab == b"MZ" && hecho >= total.min(n.tam.max(1)) && hecho > 1_000_000;
    if !ok {
        let _ = std::fs::remove_file(&nuevo);
        return Err("la descarga llegó incompleta; vuelve a intentarlo".into());
    }
    // que de verdad sea más nueva: si se publicó el número nuevo sin el .exe nuevo, instalarla dejaría
    // la misma versión y la app la volvería a bajar cada vez
    if let Some(v) = std::fs::read(&nuevo).ok().and_then(|d| version_de_exe(&d)) {
        if !es_mas_nueva(&v, version_actual()) {
            let _ = std::fs::remove_file(&nuevo);
            return Err(format!("{NO_ES_NUEVA} {v} (falta subir el programa de la {})", n.version));
        }
    }
    Ok(nuevo)
}

/// Pone el .exe nuevo en lugar del actual sin cerrar la app (actualización automática): la versión
/// nueva se usa la próxima vez que se abra.
#[cfg(not(target_os = "android"))]
pub fn instalar_para_despues(nuevo: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let viejo = exe.with_file_name(format!("{stem}.viejo.exe"));
    let _ = std::fs::remove_file(&viejo);
    std::fs::rename(&exe, &viejo).map_err(|e| format!("no se pudo cambiar el programa: {e}"))?;
    if let Err(e) = std::fs::rename(nuevo, &exe) {
        let _ = std::fs::rename(&viejo, &exe);
        return Err(format!("no se pudo cambiar el programa: {e}"));
    }
    Ok(())
}

/// Abre de nuevo la app (ya cambiada por la versión nueva) y cierra esta.
#[cfg(not(target_os = "android"))]
pub fn reiniciar() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // current_exe puede apuntar al .viejo.exe (renombrado): se abre el de nombre normal
    let s = exe.to_string_lossy().replace(".viejo.exe", ".exe");
    std::process::Command::new(s).spawn().map_err(|e| format!("no se pudo abrir la versión nueva: {e}"))?;
    std::process::exit(0);
}

/// Pone el .exe nuevo en lugar del actual y lo abre. Si sale bien, esta app se cierra.
#[cfg(not(target_os = "android"))]
pub fn instalar_y_reiniciar(nuevo: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let viejo = exe.with_file_name(format!("{stem}.viejo.exe"));
    let _ = std::fs::remove_file(&viejo);
    std::fs::rename(&exe, &viejo).map_err(|e| format!("no se pudo cambiar el programa: {e}"))?;
    if let Err(e) = std::fs::rename(nuevo, &exe) {
        let _ = std::fs::rename(&viejo, &exe);
        return Err(format!("no se pudo cambiar el programa: {e}"));
    }
    if let Err(e) = std::process::Command::new(&exe).spawn() {
        // no abrió: se vuelve a la versión de antes
        let _ = std::fs::rename(&exe, nuevo);
        let _ = std::fs::rename(&viejo, &exe);
        return Err(format!("no se pudo abrir la versión nueva: {e}"));
    }
    std::process::exit(0);
}

// ---------------------------------------------------------------- Android

/// Baja el APK con el DownloadManager del sistema. Devuelve la Uri (content://) del archivo bajado.
#[cfg(target_os = "android")]
pub fn bajar(n: &Nueva, avance: &dyn Fn(f32)) -> Result<String, String> {
    use jni::objects::{JObject, JValue};
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let app = unsafe { JObject::from_raw(ctx.context().cast()) };
    let r = (|| -> jni::errors::Result<Result<String, String>> {
        let servicio = env.new_string("download")?;
        let dm = env.call_method(&app, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&servicio)])?.l()?;
        let jurl = env.new_string(&n.url)?;
        let uri = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&jurl)])?.l()?;
        let pedido = env.new_object("android/app/DownloadManager$Request", "(Landroid/net/Uri;)V", &[JValue::Object(&uri)])?;
        let carpeta = env.new_string("Download")?;
        let nombre = env.new_string(format!("NoNameStudio-{}.apk", n.version))?;
        env.call_method(&pedido, "setDestinationInExternalPublicDir", "(Ljava/lang/String;Ljava/lang/String;)Landroid/app/DownloadManager$Request;", &[JValue::Object(&carpeta), JValue::Object(&nombre)])?;
        let tipo = env.new_string("application/vnd.android.package-archive")?;
        env.call_method(&pedido, "setMimeType", "(Ljava/lang/String;)Landroid/app/DownloadManager$Request;", &[JValue::Object(&tipo)])?;
        let titulo = env.new_string(format!("NoName Studio {}", n.version))?;
        env.call_method(&pedido, "setTitle", "(Ljava/lang/CharSequence;)Landroid/app/DownloadManager$Request;", &[JValue::Object(&titulo)])?;
        let id = env.call_method(&dm, "enqueue", "(Landroid/app/DownloadManager$Request;)J", &[JValue::Object(&pedido)])?.j()?;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let q = env.new_object("android/app/DownloadManager$Query", "()V", &[])?;
            let ids = env.new_long_array(1)?;
            env.set_long_array_region(&ids, 0, &[id])?;
            env.call_method(&q, "setFilterById", "([J)Landroid/app/DownloadManager$Query;", &[JValue::Object(&ids)])?;
            let c = env.call_method(&dm, "query", "(Landroid/app/DownloadManager$Query;)Landroid/database/Cursor;", &[JValue::Object(&q)])?.l()?;
            if c.is_null() || !env.call_method(&c, "moveToFirst", "()Z", &[])?.z()? {
                return Ok(Err("se canceló la descarga".into()));
            }
            let mut col = |env: &mut jni::JNIEnv, nombre: &str| -> jni::errors::Result<i32> {
                let s = env.new_string(nombre)?;
                env.call_method(&c, "getColumnIndex", "(Ljava/lang/String;)I", &[JValue::Object(&s)])?.i()
            };
            let (ce, cb, ct) = (col(&mut env, "status")?, col(&mut env, "bytes_so_far")?, col(&mut env, "total_size")?);
            let estado = env.call_method(&c, "getInt", "(I)I", &[JValue::Int(ce)])?.i()?;
            let bajado = env.call_method(&c, "getLong", "(I)J", &[JValue::Int(cb)])?.j()?;
            let total = env.call_method(&c, "getLong", "(I)J", &[JValue::Int(ct)])?.j()?;
            env.call_method(&c, "close", "()V", &[])?;
            if total > 0 {
                avance((bajado as f32 / total as f32).min(1.0));
            }
            match estado {
                8 => {
                    let u = env.call_method(&dm, "getUriForDownloadedFile", "(J)Landroid/net/Uri;", &[JValue::Long(id)])?.l()?;
                    if u.is_null() {
                        return Ok(Err("no se encontró el archivo bajado".into()));
                    }
                    let s = env.call_method(&u, "toString", "()Ljava/lang/String;", &[])?.l()?;
                    let s: String = env.get_string(&s.into())?.into();
                    return Ok(Ok(s));
                }
                16 => return Ok(Err("falló la descarga (revisa tu conexión)".into())),
                _ => {}
            }
        }
    })();
    match r {
        Ok(x) => x,
        Err(e) => {
            let _ = env.exception_clear();
            Err(format!("Android: {e}"))
        }
    }
}

/// Notificación del teléfono (la de la barra de arriba, con sonido): «Hay una versión nueva…».
/// Al tocarla se abre NoName Studio. Sin el permiso de notificaciones Android no la muestra.
#[cfg(target_os = "android")]
pub fn notificar(titulo: &str, texto: &str, largo: &str) -> Result<(), String> {
    use jni::objects::{JObject, JValue};
    const CANAL: &str = "actualizaciones";
    const PAQUETE: &str = "com.nonamestudio.app";
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let app = unsafe { JObject::from_raw(ctx.context().cast()) };
    let r = (|| -> jni::errors::Result<()> {
        let servicio = env.new_string("notification")?;
        let nm = env.call_method(&app, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&servicio)])?.l()?;
        // canal «Actualizaciones» (se puede apagar desde los ajustes de Android). Importancia 3 = con sonido.
        let id = env.new_string(CANAL)?;
        let nombre = env.new_string("Actualizaciones")?;
        let canal = env.new_object("android/app/NotificationChannel", "(Ljava/lang/String;Ljava/lang/CharSequence;I)V", &[JValue::Object(&id), JValue::Object(&nombre), JValue::Int(3)])?;
        let desc = env.new_string("Aviso cuando sale una versión nueva de NoName Studio")?;
        env.call_method(&canal, "setDescription", "(Ljava/lang/String;)V", &[JValue::Object(&desc)])?;
        env.call_method(&nm, "createNotificationChannel", "(Landroid/app/NotificationChannel;)V", &[JValue::Object(&canal)])?;
        // al tocarla: abrir la app (la que ya está abierta, no otra)
        let pm = env.call_method(&app, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])?.l()?;
        let paquete = env.new_string(PAQUETE)?;
        let abrir = env.call_method(&pm, "getLaunchIntentForPackage", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&paquete)])?.l()?;
        let mut pendiente = JObject::null();
        if !abrir.is_null() {
            // FLAG_ACTIVITY_SINGLE_TOP
            env.call_method(&abrir, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(0x2000_0000)])?;
            // FLAG_IMMUTABLE | FLAG_UPDATE_CURRENT
            pendiente = env.call_static_method("android/app/PendingIntent", "getActivity", "(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;", &[JValue::Object(&app), JValue::Int(0), JValue::Object(&abrir), JValue::Int(0x0400_0000 | 0x0800_0000)])?.l()?;
        }
        // ícono de la barra: la campana (res/drawable/ic_notif.xml); si no está, el de la app
        let res = env.call_method(&app, "getResources", "()Landroid/content/res/Resources;", &[])?.l()?;
        let (n_ic, n_tipo) = (env.new_string("ic_notif")?, env.new_string("drawable")?);
        let mut icono = env.call_method(&res, "getIdentifier", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I", &[JValue::Object(&n_ic), JValue::Object(&n_tipo), JValue::Object(&paquete)])?.i()?;
        if icono == 0 {
            let info = env.call_method(&app, "getApplicationInfo", "()Landroid/content/pm/ApplicationInfo;", &[])?.l()?;
            icono = env.get_field(&info, "icon", "I")?.i()?;
        }
        let b = env.new_object("android/app/Notification$Builder", "(Landroid/content/Context;Ljava/lang/String;)V", &[JValue::Object(&app), JValue::Object(&id)])?;
        let sig = |s: &str| format!("({s})Landroid/app/Notification$Builder;");
        env.call_method(&b, "setSmallIcon", sig("I"), &[JValue::Int(icono)])?;
        let t = env.new_string(titulo)?;
        env.call_method(&b, "setContentTitle", sig("Ljava/lang/CharSequence;"), &[JValue::Object(&t)])?;
        let x = env.new_string(texto)?;
        env.call_method(&b, "setContentText", sig("Ljava/lang/CharSequence;"), &[JValue::Object(&x)])?;
        if !largo.is_empty() {
            // al desplegarla se ven las novedades
            let estilo = env.new_object("android/app/Notification$BigTextStyle", "()V", &[])?;
            let l = env.new_string(largo)?;
            env.call_method(&estilo, "bigText", "(Ljava/lang/CharSequence;)Landroid/app/Notification$BigTextStyle;", &[JValue::Object(&l)])?;
            env.call_method(&b, "setStyle", sig("Landroid/app/Notification$Style;"), &[JValue::Object(&estilo)])?;
        }
        env.call_method(&b, "setAutoCancel", sig("Z"), &[JValue::Bool(1)])?;
        if !pendiente.is_null() {
            env.call_method(&b, "setContentIntent", sig("Landroid/app/PendingIntent;"), &[JValue::Object(&pendiente)])?;
        }
        let n = env.call_method(&b, "build", "()Landroid/app/Notification;", &[])?.l()?;
        // siempre el mismo número: una versión nueva reemplaza el aviso de la anterior
        env.call_method(&nm, "notify", "(ILandroid/app/Notification;)V", &[JValue::Int(4201), JValue::Object(&n)])?;
        Ok(())
    })();
    r.map_err(|e| {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
        format!("Android: {e}")
    })
}

/// Quita la notificación (ya se instaló o ya se vio la ventana).
#[cfg(target_os = "android")]
pub fn quitar_notificacion() {
    use jni::objects::{JObject, JValue};
    let ctx = ndk_context::android_context();
    let Ok(vm) = (unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }) else { return };
    let Ok(mut env) = vm.attach_current_thread() else { return };
    let app = unsafe { JObject::from_raw(ctx.context().cast()) };
    let r = (|| -> jni::errors::Result<()> {
        let servicio = env.new_string("notification")?;
        let nm = env.call_method(&app, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&servicio)])?.l()?;
        env.call_method(&nm, "cancel", "(I)V", &[JValue::Int(4201)])?;
        Ok(())
    })();
    if r.is_err() {
        let _ = env.exception_clear();
    }
}

/// Abre el instalador de Android con el APK bajado. La primera vez Android pide permitir
/// «Instalar apps desconocidas» para NoName Studio: se abre ese ajuste y devuelve false.
#[cfg(target_os = "android")]
pub fn instalar(uri: &str) -> bool {
    use jni::objects::JValue;
    let ctx = ndk_context::android_context();
    let Ok(vm) = (unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }) else { return false };
    let Ok(mut env) = vm.attach_current_thread() else { return false };
    let act = crate::audio::actividad_android(&ctx);
    let r = (|| -> jni::errors::Result<bool> {
        let pm = env.call_method(&act, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])?.l()?;
        let puede = env.call_method(&pm, "canRequestPackageInstalls", "()Z", &[])?.z()?;
        if !puede {
            let accion = env.new_string("android.settings.MANAGE_UNKNOWN_APP_SOURCES")?;
            let paquete = env.new_string("package:com.nonamestudio.app")?;
            let u = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&paquete)])?.l()?;
            let i = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[JValue::Object(&accion), JValue::Object(&u)])?;
            env.call_method(&act, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&i)])?;
            return Ok(false);
        }
        let juri = env.new_string(uri)?;
        let u = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&juri)])?.l()?;
        let accion = env.new_string("android.intent.action.VIEW")?;
        let i = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&accion)])?;
        let tipo = env.new_string("application/vnd.android.package-archive")?;
        env.call_method(&i, "setDataAndType", "(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&u), JValue::Object(&tipo)])?;
        // FLAG_GRANT_READ_URI_PERMISSION | FLAG_ACTIVITY_NEW_TASK
        env.call_method(&i, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(1 | 0x1000_0000)])?;
        env.call_method(&act, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&i)])?;
        Ok(true)
    })();
    match r {
        Ok(b) => b,
        Err(_) => {
            let _ = env.exception_clear();
            false
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn versiones() {
        assert!(es_mas_nueva("v1.2.0", "1.1.9"));
        assert!(es_mas_nueva("1.10.0", "1.9.3"));
        assert!(!es_mas_nueva("v1.1.0", "1.1.0"));
        assert!(!es_mas_nueva("1.0.9", "1.1.0"));
    }
    #[test]
    fn version_exe() {
        let mut d = b"MZ....".to_vec();
        d.extend("ProductVersion\u{0}\u{0}1.2.7\u{0}".encode_utf16().flat_map(|c| c.to_le_bytes()));
        assert_eq!(version_de_exe(&d).as_deref(), Some("1.2.7"));
    }
    #[test]
    fn notas() {
        let t = "# X\n\n## 1.3.0\n- a\n- b\n\n## 1.2.0\n- c\n";
        assert_eq!(notas_de(t, "1.3.0"), "- a\n- b");
        assert_eq!(notas_de(t, "1.2.0"), "- c");
    }
}

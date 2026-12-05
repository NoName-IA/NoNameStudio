//! Proyectos para compartir: un `.nns` que lleva adentro todo el audio que usa (pistas separadas,
//! samples, grabaciones), para mandarlo a otro equipo (por ejemplo por WhatsApp al teléfono).
//!
//! El proyecto normal solo guarda el nombre de cada audio, que vive en la carpeta de datos de la
//! app (`samples` o `audio`). Aquí el audio va al final del archivo, en `"audios"`: una lista de
//! `{ carpeta, nombre, datos }` con los bytes del archivo en base64. Al abrirlo, cada audio se
//! escribe en su carpeta (si no estaba ya) y el resto del archivo es un proyecto como cualquiera.
use crate::project::Project;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// Un audio que va dentro del proyecto: carpeta de datos («samples» o «audio»), nombre y origen.
pub struct Pieza {
    pub carpeta: &'static str,
    pub nombre: String,
    pub origen: PathBuf,
}

/// Lo que hace falta para compartir el proyecto: los audios que se encontraron, los que faltan y
/// los nombres a cambiar (audios con ruta completa: van por su nombre de archivo).
pub struct Reunido {
    pub piezas: Vec<Pieza>,
    pub faltan: Vec<String>,
    pub cambios: Vec<(String, String)>,
}

/// Junta los audios que usa el proyecto.
pub fn reunir(p: &Project, data: &Path) -> Reunido {
    let mut r = Reunido { piezas: vec![], faltan: vec![], cambios: vec![] };
    let mut vistos = std::collections::HashSet::new();
    // samples y clips de audio (sin las variantes procesadas: esas se rehacen al abrir)
    for k in crate::media::needed_keys(p) {
        let nombre = crate::media::parse_key(&k).0;
        if nombre.is_empty() || !vistos.insert(nombre.clone()) {
            continue;
        }
        let en = |carpeta: &str| data.join(carpeta).join(&nombre);
        if en("samples").is_file() {
            r.piezas.push(Pieza { carpeta: "samples", origen: en("samples"), nombre });
        } else if en("audio").is_file() {
            r.piezas.push(Pieza { carpeta: "audio", origen: en("audio"), nombre });
        } else if Path::new(&nombre).is_file() {
            // ruta completa: va a «samples» con su nombre de archivo
            let base = Path::new(&nombre).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| "audio.wav".into());
            r.cambios.push((nombre.clone(), base.clone()));
            r.piezas.push(Pieza { carpeta: "samples", origen: PathBuf::from(&nombre), nombre: base });
        } else {
            r.faltan.push(nombre);
        }
    }
    // tomas grabadas en los patrones (carpeta «audio»)
    for pat in &p.patterns {
        for nombre in pat.audio.values() {
            if !vistos.insert(nombre.clone()) {
                continue;
            }
            let origen = data.join("audio").join(nombre);
            if origen.is_file() {
                r.piezas.push(Pieza { carpeta: "audio", nombre: nombre.clone(), origen });
            } else {
                r.faltan.push(nombre.clone());
            }
        }
    }
    r
}

/// Texto del proyecto con su audio adentro. `texto` es el proyecto ya guardado (`a_archivo`).
pub fn con_audio(texto: &str, r: &Reunido) -> Result<String, String> {
    // los audios con ruta completa pasan a nombrarse por su nombre de archivo
    let mut texto = texto.to_string();
    for (viejo, nuevo) in &r.cambios {
        let (a, b) = (serde_json::to_string(viejo).map_err(|e| e.to_string())?, serde_json::to_string(nuevo).map_err(|e| e.to_string())?);
        texto = texto.replace(&a, &b);
    }
    let cuerpo = texto.trim_end();
    let cuerpo = cuerpo.strip_suffix('}').ok_or("proyecto mal formado")?.trim_end();
    let total: u64 = r.piezas.iter().filter_map(|p| std::fs::metadata(&p.origen).ok()).map(|m| m.len()).sum();
    let mut s = String::with_capacity(cuerpo.len() + (total as usize) * 4 / 3 + 4096);
    s.push_str(cuerpo);
    s.push_str(",\n  \"audios\": [");
    for (i, p) in r.piezas.iter().enumerate() {
        let datos = std::fs::read(&p.origen).map_err(|e| format!("{}: {e}", p.nombre))?;
        if i > 0 {
            s.push(',');
        }
        s.push_str("\n    {\"carpeta\": ");
        s.push_str(&serde_json::to_string(p.carpeta).unwrap_or_default());
        s.push_str(", \"nombre\": ");
        s.push_str(&serde_json::to_string(&p.nombre).map_err(|e| e.to_string())?);
        s.push_str(", \"datos\": \"");
        b64_poner(&datos, &mut s);
        s.push_str("\"}");
    }
    s.push_str("\n  ]\n}\n");
    Ok(s)
}

#[derive(Deserialize)]
struct ConAudios {
    #[serde(default)]
    audios: Vec<AudioDentro>,
}
#[derive(Deserialize)]
struct AudioDentro {
    carpeta: String,
    nombre: String,
    datos: String,
}

/// Si el proyecto trae audio adentro, lo escribe en la carpeta de datos (lo que ya está, igual, no
/// se toca). Devuelve cuántos audios traía; Err si alguno no se pudo escribir.
pub fn sacar_audios(texto: &str, data: &Path) -> Result<usize, String> {
    if !texto.contains("\"audios\"") {
        return Ok(0);
    }
    let c: ConAudios = serde_json::from_str(texto).map_err(|e| e.to_string())?;
    for a in &c.audios {
        // solo nombres de archivo sueltos, en «samples» o «audio» (nada de rutas)
        let carpeta = if a.carpeta == "audio" { "audio" } else { "samples" };
        let nombre = Path::new(&a.nombre).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        if nombre.is_empty() || nombre != a.nombre {
            continue;
        }
        let datos = b64_sacar(&a.datos).ok_or_else(|| format!("{nombre}: audio dañado"))?;
        let dir = data.join(carpeta);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let destino = dir.join(&nombre);
        if std::fs::metadata(&destino).map(|m| m.len()).ok() == Some(datos.len() as u64) {
            continue;
        }
        std::fs::write(&destino, &datos).map_err(|e| format!("{nombre}: {e}"))?;
    }
    if let Ok(mut m) = FALTAN.lock() {
        m.clear();
    }
    Ok(c.audios.len())
}

static FALTAN: Mutex<Option<HashMap<String, (Instant, bool)>>> = Mutex::new(None);

/// ¿Falta el archivo de este audio? (se mira en disco cada 3 s como mucho: se llama al dibujar)
pub fn falta(data: &Path, nombre: &str) -> bool {
    let Ok(mut m) = FALTAN.lock() else { return false };
    let m = m.get_or_insert_with(HashMap::new);
    if let Some((t, f)) = m.get(nombre) {
        if t.elapsed().as_secs_f32() < 3.0 {
            return *f;
        }
    }
    let f = crate::media::resolve(data, nombre).is_none() && !data.join("audio").join(nombre).is_file();
    m.insert(nombre.to_string(), (Instant::now(), f));
    f
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_poner(d: &[u8], s: &mut String) {
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(B64[(n >> 18) as usize & 63] as char);
        s.push(B64[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { B64[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { B64[n as usize & 63] as char } else { '=' });
    }
}

fn b64_sacar(s: &str) -> Option<Vec<u8>> {
    let mut tabla = [255u8; 256];
    for (i, &c) in B64.iter().enumerate() {
        tabla[c as usize] = i as u8;
    }
    let b = s.as_bytes();
    if b.len() % 4 != 0 {
        return None;
    }
    let mut v = Vec::with_capacity(b.len() / 4 * 3);
    for c in b.chunks(4) {
        let x = |k: usize| -> Option<u32> {
            if c[k] == b'=' {
                Some(0)
            } else {
                let t = tabla[c[k] as usize];
                (t != 255).then_some(t as u32)
            }
        };
        let n = x(0)? << 18 | x(1)? << 12 | x(2)? << 6 | x(3)?;
        v.push((n >> 16) as u8);
        if c[2] != b'=' {
            v.push((n >> 8) as u8);
        }
        if c[3] != b'=' {
            v.push(n as u8);
        }
    }
    Some(v)
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn base64_ida_y_vuelta() {
        for largo in [0usize, 1, 2, 3, 4, 5, 1000, 1001, 1002] {
            let d: Vec<u8> = (0..largo).map(|i| (i * 37 % 256) as u8).collect();
            let mut s = String::new();
            super::b64_poner(&d, &mut s);
            assert_eq!(super::b64_sacar(&s).unwrap(), d);
        }
    }
}

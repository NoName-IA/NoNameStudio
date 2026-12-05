//! Proyectos para compartir: un `.nns` que lleva adentro todo el audio que usa (pistas separadas,
//! samples, grabaciones), para mandarlo a otro equipo (por ejemplo por WhatsApp al teléfono).
//!
//! El proyecto normal solo guarda el nombre de cada audio, que vive en la carpeta de datos de la
//! app (`samples` o `audio`). El proyecto compartido es el mismo texto del proyecto, seguido de un
//! byte 0, la marca [`MARCA`] y los audios en binario. Los WAV van en FLAC (compresión sin
//! pérdida: al abrirlo se rehace el WAV con exactamente las mismas muestras) y pesan menos de la
//! mitad; lo que ya viene comprimido (MP3, OGG…) va tal cual.
//!
//! Cada audio: tipo (u8: 0 = archivo tal cual, 1 = WAV en FLAC), carpeta (u8: 0 = samples,
//! 1 = audio), largo del nombre (u16), nombre (UTF-8), largo de los datos (u64), datos. Todo en
//! little endian.
use crate::project::Project;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// Lo que separa el proyecto de su audio (el texto del proyecto nunca lleva un byte 0).
pub const MARCA: &[u8] = b"\0NNS-AUDIO-1\n";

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

/// Arma el archivo compartido: `texto` es el proyecto ya guardado (`a_archivo`). `hechos` cuenta
/// los audios ya puestos (para mostrar el avance).
pub fn armar(texto: &str, r: &Reunido, hechos: &AtomicU32) -> Result<Vec<u8>, String> {
    // los audios con ruta completa pasan a nombrarse por su nombre de archivo
    let mut texto = texto.to_string();
    for (viejo, nuevo) in &r.cambios {
        let (a, b) = (serde_json::to_string(viejo).map_err(|e| e.to_string())?, serde_json::to_string(nuevo).map_err(|e| e.to_string())?);
        texto = texto.replace(&a, &b);
    }
    let mut out = texto.into_bytes();
    out.extend_from_slice(MARCA);
    for p in &r.piezas {
        let datos = std::fs::read(&p.origen).map_err(|e| format!("{}: {e}", p.nombre))?;
        let (tipo, cuerpo) = match wav_a_flac(&datos) {
            Some(f) if f.len() < datos.len() => (1u8, f),
            _ => (0u8, datos),
        };
        let nombre = p.nombre.as_bytes();
        out.push(tipo);
        out.push(if p.carpeta == "audio" { 1 } else { 0 });
        out.extend_from_slice(&(nombre.len().min(u16::MAX as usize) as u16).to_le_bytes());
        out.extend_from_slice(&nombre[..nombre.len().min(u16::MAX as usize)]);
        out.extend_from_slice(&(cuerpo.len() as u64).to_le_bytes());
        out.extend_from_slice(&cuerpo);
        hechos.fetch_add(1, Ordering::Relaxed);
    }
    Ok(out)
}

/// Separa el archivo en el texto del proyecto y los audios que trae (si trae).
pub fn partes(datos: &[u8]) -> (&[u8], Option<&[u8]>) {
    match datos.iter().position(|&b| b == 0) {
        Some(i) if datos[i..].starts_with(MARCA) => (&datos[..i], Some(&datos[i + MARCA.len()..])),
        Some(i) => (&datos[..i], None),
        None => (datos, None),
    }
}

/// Lee un archivo de proyecto: el texto del proyecto y los audios que trae (si trae).
pub fn leer(path: &Path) -> Option<(String, Option<Vec<u8>>)> {
    let datos = std::fs::read(path).ok()?;
    let (texto, cola) = partes(&datos);
    let texto = String::from_utf8(texto.to_vec()).ok()?;
    let cola = cola.filter(|c| !c.is_empty()).map(<[u8]>::to_vec);
    Some((texto, cola))
}

/// Escribe los audios que trae el proyecto en la carpeta de datos (los que ya están, con ese
/// nombre, no se tocan). Devuelve cuántos audios traía.
pub fn sacar_audios(cola: &[u8], data: &Path) -> Result<usize, String> {
    let mut i = 0usize;
    let mut n = 0;
    let dañado = || "el audio del proyecto está incompleto (¿se cortó al enviarlo?)".to_string();
    while i < cola.len() {
        let tomar = |i: &mut usize, k: usize| -> Option<&[u8]> {
            let s = cola.get(*i..*i + k)?;
            *i += k;
            Some(s)
        };
        let cab = tomar(&mut i, 4).ok_or_else(dañado)?;
        let (tipo, carpeta, largo_nombre) = (cab[0], cab[1], u16::from_le_bytes([cab[2], cab[3]]) as usize);
        let nombre = String::from_utf8_lossy(tomar(&mut i, largo_nombre).ok_or_else(dañado)?).to_string();
        let largo = u64::from_le_bytes(tomar(&mut i, 8).ok_or_else(dañado)?.try_into().map_err(|_| dañado())?) as usize;
        let cuerpo = tomar(&mut i, largo).ok_or_else(dañado)?;
        n += 1;
        // solo nombres de archivo sueltos (nada de rutas)
        let limpio = Path::new(&nombre).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        if limpio.is_empty() || limpio != nombre {
            continue;
        }
        let dir = data.join(if carpeta == 1 { "audio" } else { "samples" });
        let destino = dir.join(&nombre);
        if destino.is_file() {
            continue;
        }
        let datos = match tipo {
            1 => flac_a_wav(cuerpo).ok_or_else(|| format!("{nombre}: audio dañado"))?,
            _ => cuerpo.to_vec(),
        };
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // primero a un archivo aparte: si algo falla no queda un audio a medias con su nombre
        let tmp = dir.join(format!("{nombre}.parcial"));
        std::fs::write(&tmp, &datos).map_err(|e| format!("{nombre}: {e}"))?;
        std::fs::rename(&tmp, &destino).map_err(|e| format!("{nombre}: {e}"))?;
    }
    if let Ok(mut m) = FALTAN.lock() {
        *m = None;
    }
    Ok(n)
}

// ---------------------------------------------------------------- WAV ⇄ FLAC

/// Canales, frecuencia, bits y muestras de un WAV PCM de 16 o 24 bits (lo que FLAC guarda exacto).
fn wav_pcm(b: &[u8]) -> Option<(usize, usize, usize, &[u8])> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return None;
    }
    let mut i = 12;
    let mut fmt = None;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        let body = i + 8;
        if id == b"fmt " {
            let f = b.get(body..body + 16)?;
            let tag = u16::from_le_bytes([f[0], f[1]]);
            // PCM, o «extensible» con subformato PCM
            let pcm = tag == 1 || (tag == 0xFFFE && b.get(body + 24..body + 26) == Some(&[1, 0]));
            let ch = u16::from_le_bytes([f[2], f[3]]) as usize;
            let sr = u32::from_le_bytes([f[4], f[5], f[6], f[7]]) as usize;
            let bits = u16::from_le_bytes([f[14], f[15]]) as usize;
            if !pcm || !(bits == 16 || bits == 24) || !(1..=8).contains(&ch) || sr == 0 {
                return None;
            }
            fmt = Some((ch, sr, bits));
        } else if id == b"data" {
            let (ch, sr, bits) = fmt?;
            let datos = &b[body..(body + len).min(b.len())];
            let cuadro = ch * bits / 8;
            return Some((ch, sr, bits, &datos[..datos.len() / cuadro * cuadro]));
        }
        i = body + len + (len & 1);
    }
    None
}

/// Comprime un WAV PCM a FLAC (sin pérdida). None si no es un WAV que FLAC pueda guardar exacto.
fn wav_a_flac(b: &[u8]) -> Option<Vec<u8>> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;
    let (ch, sr, bits, d) = wav_pcm(b)?;
    let muestras: Vec<i32> = if bits == 16 {
        d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as i32).collect()
    } else {
        d.chunks_exact(3).map(|c| i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8).collect()
    };
    if muestras.is_empty() {
        return None;
    }
    let cfg = flacenc::config::Encoder::default().into_verified().ok()?;
    let src = flacenc::source::MemSource::from_samples(&muestras, ch, bits, sr);
    let flujo = flacenc::encode_with_fixed_block_size(&cfg, src, cfg.block_size).ok()?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    flujo.write(&mut sink).ok()?;
    Some(sink.into_inner())
}

/// Rehace el WAV PCM a partir del FLAC (las mismas muestras que el original).
fn flac_a_wav(f: &[u8]) -> Option<Vec<u8>> {
    let mut r = claxon::FlacReader::new(std::io::Cursor::new(f)).ok()?;
    let info = r.streaminfo();
    let (ch, sr, bits) = (info.channels as usize, info.sample_rate, info.bits_per_sample as usize);
    if !(bits == 16 || bits == 24) {
        return None;
    }
    let bytes = bits / 8;
    let total = info.samples.map(|s| s as usize * ch * bytes).unwrap_or(0);
    let mut out = Vec::with_capacity(44 + total);
    out.extend_from_slice(b"RIFF\0\0\0\0WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(ch as u16).to_le_bytes());
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * (ch * bytes) as u32).to_le_bytes());
    out.extend_from_slice(&((ch * bytes) as u16).to_le_bytes());
    out.extend_from_slice(&(bits as u16).to_le_bytes());
    out.extend_from_slice(b"data\0\0\0\0");
    // el último bloque puede venir con relleno: solo las muestras que dice el encabezado
    let cuantas = info.samples.map(|s| s as usize * ch).unwrap_or(usize::MAX);
    for s in r.samples().take(cuantas) {
        let s = s.ok()?;
        out.extend_from_slice(&s.to_le_bytes()[..bytes]);
    }
    let datos = (out.len() - 44) as u32;
    out[4..8].copy_from_slice(&(datos + 36).to_le_bytes());
    out[40..44].copy_from_slice(&datos.to_le_bytes());
    Some(out)
}

// ---------------------------------------------------------------- audios que faltan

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

#[cfg(test)]
mod pruebas {
    fn wav(bits: usize, ch: usize, n: usize) -> Vec<u8> {
        let bytes = bits / 8;
        let mut d = vec![];
        for i in 0..n * ch {
            let v = (((i as f32 * 0.013).sin() * 0.7 + ((i * 7919) % 101) as f32 / 100_000.0) * if bits == 16 { 32000.0 } else { 8_000_000.0 }) as i32;
            d.extend_from_slice(&v.to_le_bytes()[..bytes]);
        }
        let mut w = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&(ch as u16).to_le_bytes());
        w.extend_from_slice(&44100u32.to_le_bytes());
        w.extend_from_slice(&(44100 * (ch * bytes) as u32).to_le_bytes());
        w.extend_from_slice(&((ch * bytes) as u16).to_le_bytes());
        w.extend_from_slice(&(bits as u16).to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(d.len() as u32).to_le_bytes());
        w.extend_from_slice(&d);
        let l = (w.len() - 8) as u32;
        w[4..8].copy_from_slice(&l.to_le_bytes());
        w
    }

    #[test]
    fn flac_ida_y_vuelta_exacta() {
        for (bits, ch) in [(16, 2), (16, 1), (24, 2)] {
            let w = wav(bits, ch, 50_000);
            let f = super::wav_a_flac(&w).unwrap();
            assert!(f.len() < w.len());
            let v = super::flac_a_wav(&f).unwrap();
            let dif = v.iter().zip(&w).position(|(a, b)| a != b);
            assert!(dif.is_none() && v.len() == w.len(), "{bits} bits, {ch} canales: largo {} vs {}, primera diferencia {dif:?}", v.len(), w.len());
        }
    }
}

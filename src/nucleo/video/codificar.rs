//! Arma el archivo MP4 (imagen H.264 y sonido AAC) con lo que ya trae el sistema: en Windows,
//! Media Foundation; en Android, MediaCodec y MediaMuxer. No hace falta bajar nada.
use crate::media::Buf;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

pub struct Pedido {
    pub ruta: PathBuf,
    pub w: usize,
    pub h: usize,
    pub fps: u32,
    pub audio: Arc<Buf>,
    /// tramo de la canción (segundos)
    pub desde: f64,
    pub hasta: f64,
}

impl Pedido {
    pub fn cuadros(&self) -> usize {
        (((self.hasta - self.desde) * self.fps as f64).ceil() as usize).max(1)
    }
    /// Sonido del tramo en 16 bits estéreo a 44,1 o 48 kHz, con fundidos cortos en las puntas.
    pub fn pcm(&self) -> (Vec<i16>, u32) {
        let a = &self.audio;
        let sr = if (a.sr - 44_100.0).abs() < 1.0 { 44_100 } else { 48_000 };
        let paso = a.sr as f64 / sr as f64;
        let n = ((self.hasta - self.desde) * sr as f64) as usize;
        let ini = self.desde * a.sr as f64;
        let fr = a.frames();
        let fin_cancion = self.hasta >= a.secs() as f64 - 0.05;
        let mut out = Vec::with_capacity(n * 2);
        for i in 0..n {
            let pos = ini + i as f64 * paso;
            let j = pos as usize;
            let f = (pos - j as f64) as f32;
            let (l0, r0) = if j < fr { a.at(j) } else { (0.0, 0.0) };
            let (l1, r1) = if j + 1 < fr { a.at(j + 1) } else { (l0, r0) };
            let ts = i as f32 / sr as f32;
            let resto = (n - i) as f32 / sr as f32;
            let mut g = 1.0;
            if self.desde > 0.01 {
                g *= (ts / 0.03).min(1.0);
            }
            if !fin_cancion {
                g *= (resto / 0.6).min(1.0);
            }
            let l = ((l0 + (l1 - l0) * f) * g).clamp(-1.0, 1.0);
            let r = ((r0 + (r1 - r0) * f) * g).clamp(-1.0, 1.0);
            out.push((l * 32767.0) as i16);
            out.push((r * 32767.0) as i16);
        }
        (out, sr)
    }
}

/// Codifica el video. `cuadro(i, rgba)` dibuja el cuadro número `i` en `rgba` (ancho × alto × 4).
/// `avance` queda en milésimas (0..1000).
pub fn codificar(p: &Pedido, cuadro: &mut dyn FnMut(usize, &mut [u8]), avance: &AtomicU32, cancelar: &AtomicBool) -> Result<(), String> {
    if p.w % 2 == 1 || p.h % 2 == 1 {
        return Err("el ancho y el alto tienen que ser pares".into());
    }
    if let Some(d) = p.ruta.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let r = sistema::codificar(p, cuadro, avance, cancelar);
    if r.is_err() || cancelar.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&p.ruta);
    }
    if cancelar.load(Ordering::Relaxed) {
        return Err("cancelado".into());
    }
    r
}

#[cfg(windows)]
mod sistema {
    //! Media Foundation cargado al vuelo (mfplat.dll y mfreadwrite.dll vienen con Windows 10 y 11):
    //! las funciones se buscan en las DLL y los objetos COM se usan por su tabla de métodos.
    use super::*;
    use std::ffi::c_void;

    type P = *mut c_void;
    type Hr = i32;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const fn g(v: u128) -> Guid {
        Guid((v >> 96) as u32, (v >> 80) as u16, (v >> 64) as u16, (v as u64).to_be_bytes())
    }
    const MF_MT_MAJOR_TYPE: Guid = g(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
    const MF_MT_SUBTYPE: Guid = g(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
    const VIDEO: Guid = g(0x73646976_0000_0010_8000_00aa00389b71);
    const AUDIO: Guid = g(0x73647561_0000_0010_8000_00aa00389b71);
    const H264: Guid = g(0x34363248_0000_0010_8000_00aa00389b71);
    const RGB32: Guid = g(0x00000016_0000_0010_8000_00aa00389b71);
    const AAC: Guid = g(0x00001610_0000_0010_8000_00aa00389b71);
    const PCM: Guid = g(0x00000001_0000_0010_8000_00aa00389b71);
    const AVG_BITRATE: Guid = g(0x20332624_fb0d_4d9e_bd0d_cbf6786c102e);
    const INTERLACE: Guid = g(0xe2724bb8_e676_4806_b4b2_a8d6efb44ccd);
    const FRAME_SIZE: Guid = g(0x1652c33d_d6b2_4012_b834_72030849a37d);
    const FRAME_RATE: Guid = g(0xc459a2e8_3d2c_4e44_b132_fee5156c7bb0);
    const PAR: Guid = g(0xc6376a1e_8d0a_4027_be45_6d9a0ad39bb6);
    const STRIDE: Guid = g(0x644b4e48_1e02_4516_b0eb_c01ca9d49ac6);
    const BITS: Guid = g(0xf2deb57f_40fa_4764_aa33_ed4f2d1ff669);
    const RATE: Guid = g(0x5faeeae7_0290_4c31_9e8a_c534f68d9dba);
    const CANALES: Guid = g(0x37e48bf5_645e_4c5b_89de_ada9e29b696a);
    const BYTES_S: Guid = g(0x1aab75c8_cfef_451c_ab95_ac034b8e1731);
    const BLOQUE: Guid = g(0x322de230_9eeb_43bd_ab7a_ff412251541d);
    const HW: Guid = g(0xa634a91c_822b_41b9_a494_4de4643612b0);
    const SIN_FRENO: Guid = g(0x08b845d8_2b74_4afe_9d53_be16d2d5ae4f);
    const PROGRESIVO: u32 = 2;
    const MF_VERSION: u32 = 0x0002_0070;

    /// Objeto COM: se suelta (Release) al salir.
    struct Com(P);
    impl Drop for Com {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let f: unsafe extern "system" fn(P) -> u32 = std::mem::transmute(metodo(self.0, 2));
                    f(self.0);
                }
            }
        }
    }
    unsafe fn metodo(o: P, i: usize) -> *const c_void {
        let tabla = *(o as *const *const *const c_void);
        *tabla.add(i)
    }
    fn ok(hr: Hr, paso: &str) -> Result<(), String> {
        if hr < 0 {
            Err(format!("{paso} (código 0x{:08X})", hr as u32))
        } else {
            Ok(())
        }
    }
    // métodos de IMFAttributes (también los tienen IMFMediaType e IMFSample)
    unsafe fn set_u32(o: P, k: &Guid, v: u32) -> Result<(), String> {
        let f: unsafe extern "system" fn(P, *const Guid, u32) -> Hr = std::mem::transmute(metodo(o, 21));
        ok(f(o, k, v), "ajuste")
    }
    unsafe fn set_u64(o: P, k: &Guid, v: u64) -> Result<(), String> {
        let f: unsafe extern "system" fn(P, *const Guid, u64) -> Hr = std::mem::transmute(metodo(o, 22));
        ok(f(o, k, v), "ajuste")
    }
    unsafe fn set_guid(o: P, k: &Guid, v: &Guid) -> Result<(), String> {
        let f: unsafe extern "system" fn(P, *const Guid, *const Guid) -> Hr = std::mem::transmute(metodo(o, 24));
        ok(f(o, k, v), "ajuste")
    }

    struct Mf {
        _plat: libloading::Library,
        _rw: libloading::Library,
        crear_atributos: unsafe extern "system" fn(*mut P, u32) -> Hr,
        crear_tipo: unsafe extern "system" fn(*mut P) -> Hr,
        crear_memoria: unsafe extern "system" fn(u32, *mut P) -> Hr,
        crear_muestra: unsafe extern "system" fn(*mut P) -> Hr,
        crear_escritor: unsafe extern "system" fn(*const u16, P, P, *mut P) -> Hr,
        apagar: unsafe extern "system" fn() -> Hr,
    }

    impl Mf {
        unsafe fn cargar() -> Result<Mf, String> {
            let ole = libloading::Library::new("ole32.dll").map_err(|e| format!("ole32: {e}"))?;
            if let Ok(co) = ole.get::<unsafe extern "system" fn(P, u32) -> Hr>(b"CoInitializeEx\0") {
                // 0 = varios hilos; si el hilo ya estaba iniciado de otra forma, igual sirve
                co(std::ptr::null_mut(), 0);
            }
            std::mem::forget(ole);
            let plat = libloading::Library::new("mfplat.dll").map_err(|_| "este Windows no tiene Media Foundation (en las ediciones «N» se instala aparte: Paquete de características multimedia)".to_string())?;
            let rw = libloading::Library::new("mfreadwrite.dll").map_err(|e| format!("mfreadwrite: {e}"))?;
            let inicio: unsafe extern "system" fn(u32, u32) -> Hr = *plat.get(b"MFStartup\0").map_err(|e| e.to_string())?;
            ok(inicio(MF_VERSION, 0), "no se pudo iniciar el codificador de Windows")?;
            Ok(Mf {
                crear_atributos: *plat.get(b"MFCreateAttributes\0").map_err(|e| e.to_string())?,
                crear_tipo: *plat.get(b"MFCreateMediaType\0").map_err(|e| e.to_string())?,
                crear_memoria: *plat.get(b"MFCreateMemoryBuffer\0").map_err(|e| e.to_string())?,
                crear_muestra: *plat.get(b"MFCreateSample\0").map_err(|e| e.to_string())?,
                crear_escritor: *rw.get(b"MFCreateSinkWriterFromURL\0").map_err(|e| e.to_string())?,
                apagar: *plat.get(b"MFShutdown\0").map_err(|e| e.to_string())?,
                _plat: plat,
                _rw: rw,
            })
        }
        unsafe fn tipo(&self, mayor: &Guid, sub: &Guid) -> Result<Com, String> {
            let mut t: P = std::ptr::null_mut();
            ok((self.crear_tipo)(&mut t), "tipo")?;
            let t = Com(t);
            set_guid(t.0, &MF_MT_MAJOR_TYPE, mayor)?;
            set_guid(t.0, &MF_MT_SUBTYPE, sub)?;
            Ok(t)
        }
        /// Muestra con `datos` (o con lo que escriba `llenar`) en el tiempo dado (unidades de 100 ns).
        unsafe fn muestra(&self, bytes: usize, tiempo: i64, dur: i64, llenar: &mut dyn FnMut(&mut [u8])) -> Result<Com, String> {
            let mut b: P = std::ptr::null_mut();
            ok((self.crear_memoria)(bytes as u32, &mut b), "memoria")?;
            let b = Com(b);
            let mut ptr: *mut u8 = std::ptr::null_mut();
            let lock: unsafe extern "system" fn(P, *mut *mut u8, *mut u32, *mut u32) -> Hr = std::mem::transmute(metodo(b.0, 3));
            ok(lock(b.0, &mut ptr, std::ptr::null_mut(), std::ptr::null_mut()), "memoria")?;
            llenar(std::slice::from_raw_parts_mut(ptr, bytes));
            let unlock: unsafe extern "system" fn(P) -> Hr = std::mem::transmute(metodo(b.0, 4));
            ok(unlock(b.0), "memoria")?;
            let largo: unsafe extern "system" fn(P, u32) -> Hr = std::mem::transmute(metodo(b.0, 6));
            ok(largo(b.0, bytes as u32), "memoria")?;
            let mut s: P = std::ptr::null_mut();
            ok((self.crear_muestra)(&mut s), "muestra")?;
            let s = Com(s);
            let agregar: unsafe extern "system" fn(P, P) -> Hr = std::mem::transmute(metodo(s.0, 42));
            ok(agregar(s.0, b.0), "muestra")?;
            let st: unsafe extern "system" fn(P, i64) -> Hr = std::mem::transmute(metodo(s.0, 36));
            ok(st(s.0, tiempo), "muestra")?;
            let sd: unsafe extern "system" fn(P, i64) -> Hr = std::mem::transmute(metodo(s.0, 38));
            ok(sd(s.0, dur), "muestra")?;
            Ok(s)
        }
    }

    pub fn codificar(p: &Pedido, cuadro: &mut dyn FnMut(usize, &mut [u8]), avance: &AtomicU32, cancelar: &AtomicBool) -> Result<(), String> {
        let mf = unsafe { Mf::cargar()? };
        // primero con la tarjeta de video (más rápido); si no arranca, solo con el procesador
        let mut r = unsafe { escribir(&mf, p, cuadro, avance, cancelar, true) };
        if matches!(&r, Err((_, false))) && !cancelar.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(&p.ruta);
            r = unsafe { escribir(&mf, p, cuadro, avance, cancelar, false) };
        }
        unsafe {
            (mf.apagar)();
        }
        r.map_err(|(e, _)| e)
    }

    /// Err((mensaje, si ya se habían escrito cuadros)).
    unsafe fn escribir(mf: &Mf, p: &Pedido, cuadro: &mut dyn FnMut(usize, &mut [u8]), avance: &AtomicU32, cancelar: &AtomicBool, hw: bool) -> Result<(), (String, bool)> {
        let antes = |e: String| (e, false);
        let (w, h, fps) = (p.w as u32, p.h as u32, p.fps);
        let mut at: P = std::ptr::null_mut();
        ok((mf.crear_atributos)(&mut at, 2), "atributos").map_err(antes)?;
        let at = Com(at);
        set_u32(at.0, &HW, hw as u32).map_err(antes)?;
        set_u32(at.0, &SIN_FRENO, 1).map_err(antes)?;
        let url: Vec<u16> = p.ruta.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let mut wr: P = std::ptr::null_mut();
        ok((mf.crear_escritor)(url.as_ptr(), std::ptr::null_mut(), at.0, &mut wr), "no se pudo crear el archivo").map_err(antes)?;
        let wr = Com(wr);
        let agregar: unsafe extern "system" fn(P, P, *mut u32) -> Hr = std::mem::transmute(metodo(wr.0, 3));
        let entrada: unsafe extern "system" fn(P, u32, P, P) -> Hr = std::mem::transmute(metodo(wr.0, 4));
        let empezar: unsafe extern "system" fn(P) -> Hr = std::mem::transmute(metodo(wr.0, 5));
        let escribir_m: unsafe extern "system" fn(P, u32, P) -> Hr = std::mem::transmute(metodo(wr.0, 6));
        let terminar: unsafe extern "system" fn(P) -> Hr = std::mem::transmute(metodo(wr.0, 11));
        let imagen = |t: P| -> Result<(), String> {
            set_u32(t, &INTERLACE, PROGRESIVO)?;
            set_u64(t, &FRAME_SIZE, ((w as u64) << 32) | h as u64)?;
            set_u64(t, &FRAME_RATE, ((fps as u64) << 32) | 1)?;
            set_u64(t, &PAR, (1u64 << 32) | 1)
        };
        // imagen: H.264
        let vo = mf.tipo(&VIDEO, &H264).map_err(antes)?;
        let bits = ((w * h) as f32 * fps as f32 * 0.14) as u32;
        set_u32(vo.0, &AVG_BITRATE, bits.clamp(3_000_000, 16_000_000)).map_err(antes)?;
        imagen(vo.0).map_err(antes)?;
        let mut vs = 0u32;
        ok(agregar(wr.0, vo.0, &mut vs), "imagen").map_err(antes)?;
        let vi = mf.tipo(&VIDEO, &RGB32).map_err(antes)?;
        imagen(vi.0).map_err(antes)?;
        // filas de arriba hacia abajo
        set_u32(vi.0, &STRIDE, w * 4).map_err(antes)?;
        ok(entrada(wr.0, vs, vi.0, std::ptr::null_mut()), "el codificador de imagen no acepta este tamaño").map_err(antes)?;
        // sonido: AAC
        let (pcm, sr) = p.pcm();
        let ao = mf.tipo(&AUDIO, &AAC).map_err(antes)?;
        set_u32(ao.0, &BITS, 16).map_err(antes)?;
        set_u32(ao.0, &RATE, sr).map_err(antes)?;
        set_u32(ao.0, &CANALES, 2).map_err(antes)?;
        set_u32(ao.0, &BYTES_S, 24_000).map_err(antes)?;
        let mut as_ = 0u32;
        ok(agregar(wr.0, ao.0, &mut as_), "sonido").map_err(antes)?;
        let ai = mf.tipo(&AUDIO, &PCM).map_err(antes)?;
        set_u32(ai.0, &BITS, 16).map_err(antes)?;
        set_u32(ai.0, &RATE, sr).map_err(antes)?;
        set_u32(ai.0, &CANALES, 2).map_err(antes)?;
        set_u32(ai.0, &BLOQUE, 4).map_err(antes)?;
        set_u32(ai.0, &BYTES_S, sr * 4).map_err(antes)?;
        ok(entrada(wr.0, as_, ai.0, std::ptr::null_mut()), "el codificador de sonido no acepta el audio").map_err(antes)?;
        ok(empezar(wr.0), "no se pudo empezar").map_err(antes)?;
        let mal = |e: String| (e, true);
        let n = p.cuadros();
        let tam = (w * h * 4) as usize;
        let mut rgba = vec![0u8; tam];
        let dur = 10_000_000i64 / fps as i64;
        let mut audio_hecho = 0usize;
        let total_audio = pcm.len() / 2;
        for i in 0..n {
            if cancelar.load(Ordering::Relaxed) {
                return Err(("cancelado".into(), true));
            }
            cuadro(i, &mut rgba);
            let s = mf
                .muestra(tam, i as i64 * 10_000_000 / fps as i64, dur, &mut |dst: &mut [u8]| {
                    // RGBA → BGRA (lo que espera Windows)
                    for (d, s) in dst.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
                        d[0] = s[2];
                        d[1] = s[1];
                        d[2] = s[0];
                        d[3] = 255;
                    }
                })
                .map_err(mal)?;
            ok(escribir_m(wr.0, vs, s.0), "no se pudo escribir un cuadro").map_err(mal)?;
            // sonido hasta el final de este cuadro (así quedan intercalados)
            let hasta = if i + 1 == n { total_audio } else { ((((i + 1) as f64 / fps as f64) * sr as f64) as usize).min(total_audio) };
            while audio_hecho < hasta {
                let k = (hasta - audio_hecho).min(4096);
                let trozo = &pcm[audio_hecho * 2..(audio_hecho + k) * 2];
                let s = mf
                    .muestra(k * 4, audio_hecho as i64 * 10_000_000 / sr as i64, k as i64 * 10_000_000 / sr as i64, &mut |dst: &mut [u8]| {
                        for (d, v) in dst.chunks_exact_mut(2).zip(trozo) {
                            d.copy_from_slice(&v.to_le_bytes());
                        }
                    })
                    .map_err(mal)?;
                ok(escribir_m(wr.0, as_, s.0), "no se pudo escribir el sonido").map_err(mal)?;
                audio_hecho += k;
            }
            avance.store(((i + 1) * 1000 / n) as u32, Ordering::Relaxed);
        }
        ok(terminar(wr.0), "no se pudo cerrar el archivo").map_err(mal)?;
        Ok(())
    }
}

#[cfg(target_os = "android")]
mod sistema {
    use super::*;
    use jni::objects::{GlobalRef, JByteBuffer, JObject, JValue};
    use jni::JNIEnv;

    const TIMEOUT_US: i64 = 10_000;
    const FLAG_FIN: i32 = 4;
    const FLAG_CONFIG: i32 = 2;
    const SIN_SALIDA: i32 = -1;
    const FORMATO_CAMBIO: i32 = -2;

    type R<T> = Result<T, String>;

    fn jerr(env: &mut JNIEnv, paso: &str, e: jni::errors::Error) -> String {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
        format!("{paso}: {e}")
    }

    pub fn codificar(p: &Pedido, cuadro: &mut dyn FnMut(usize, &mut [u8]), avance: &AtomicU32, cancelar: &AtomicBool) -> R<()> {
        let ctx = ndk_context::android_context();
        let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| format!("Java: {e}"))?;
        let mut env = vm.attach_current_thread().map_err(|e| format!("Java: {e}"))?;
        let (pcm, sr) = p.pcm();
        // 1) todo el sonido a AAC, guardado en memoria
        let (afmt, paquetes) = sonido(&mut env, &pcm, sr, avance)?;
        // 2) la imagen, escribiendo el archivo a medida
        imagen(&mut env, p, cuadro, avance, cancelar, afmt, paquetes)
    }

    fn nuevo_formato<'a>(env: &mut JNIEnv<'a>, video: bool, a: i32, b: i32, c: i32) -> jni::errors::Result<JObject<'a>> {
        if video {
            let mime = env.new_string("video/avc")?;
            env.call_static_method("android/media/MediaFormat", "createVideoFormat", "(Ljava/lang/String;II)Landroid/media/MediaFormat;", &[JValue::Object(&mime), JValue::Int(a), JValue::Int(b)])?.l()
        } else {
            let mime = env.new_string("audio/mp4a-latm")?;
            let _ = c;
            env.call_static_method("android/media/MediaFormat", "createAudioFormat", "(Ljava/lang/String;II)Landroid/media/MediaFormat;", &[JValue::Object(&mime), JValue::Int(a), JValue::Int(b)])?.l()
        }
    }

    fn poner_int(env: &mut JNIEnv, f: &JObject, clave: &str, v: i32) -> jni::errors::Result<()> {
        let k = env.new_string(clave)?;
        env.call_method(f, "setInteger", "(Ljava/lang/String;I)V", &[JValue::Object(&k), JValue::Int(v)])?;
        Ok(())
    }

    fn codificador<'a>(env: &mut JNIEnv<'a>, mime: &str, fmt: &JObject) -> jni::errors::Result<JObject<'a>> {
        let m = env.new_string(mime)?;
        let c = env.call_static_method("android/media/MediaCodec", "createEncoderByType", "(Ljava/lang/String;)Landroid/media/MediaCodec;", &[JValue::Object(&m)])?.l()?;
        let nulo = JObject::null();
        env.call_method(&c, "configure", "(Landroid/media/MediaFormat;Landroid/view/Surface;Landroid/media/MediaCrypto;I)V", &[JValue::Object(fmt), JValue::Object(&nulo), JValue::Object(&nulo), JValue::Int(1)])?;
        env.call_method(&c, "start", "()V", &[])?;
        Ok(c)
    }

    fn cerrar(env: &mut JNIEnv, c: &JObject) {
        let _ = env.call_method(c, "stop", "()V", &[]);
        let _ = env.call_method(c, "release", "()V", &[]);
        let _ = env.exception_clear();
    }

    /// Un paquete ya codificado: (datos, tiempo en µs, banderas).
    type Paquete = (Vec<u8>, i64, i32);

    fn sonido(env: &mut JNIEnv, pcm: &[i16], sr: u32, avance: &AtomicU32) -> R<(GlobalRef, Vec<Paquete>)> {
        let fmt = nuevo_formato(env, false, sr as i32, 2, 0).map_err(|e| jerr(env, "formato de sonido", e))?;
        for (k, v) in [("aac-profile", 2), ("bitrate", 192_000), ("max-input-size", 32_768)] {
            poner_int(env, &fmt, k, v).map_err(|e| jerr(env, "formato de sonido", e))?;
        }
        let c = codificador(env, "audio/mp4a-latm", &fmt).map_err(|e| jerr(env, "codificador de sonido", e))?;
        let r = sonido_bucle(env, &c, pcm, sr, avance);
        cerrar(env, &c);
        r
    }

    fn sonido_bucle(env: &mut JNIEnv, c: &JObject, pcm: &[i16], sr: u32, avance: &AtomicU32) -> R<(GlobalRef, Vec<Paquete>)> {
        let total = pcm.len() / 2;
        let mut hecho = 0usize;
        let mut fin_mandado = false;
        let mut paquetes = vec![];
        let mut formato: Option<GlobalRef> = None;
        let info = env.new_object("android/media/MediaCodec$BufferInfo", "()V", &[]).map_err(|e| jerr(env, "sonido", e))?;
        loop {
            if !fin_mandado {
                let idx = env.call_method(c, "dequeueInputBuffer", "(J)I", &[JValue::Long(TIMEOUT_US)]).and_then(|v| v.i()).map_err(|e| jerr(env, "sonido", e))?;
                if idx >= 0 {
                    let pts = hecho as i64 * 1_000_000 / sr as i64;
                    if hecho >= total {
                        env.call_method(c, "queueInputBuffer", "(IIIJI)V", &[JValue::Int(idx), JValue::Int(0), JValue::Int(0), JValue::Long(pts), JValue::Int(FLAG_FIN)]).map_err(|e| jerr(env, "sonido", e))?;
                        fin_mandado = true;
                    } else {
                        let n = env
                            .with_local_frame(8, |env| -> jni::errors::Result<usize> {
                                let b = env.call_method(c, "getInputBuffer", "(I)Ljava/nio/ByteBuffer;", &[JValue::Int(idx)])?.l()?;
                                let b = JByteBuffer::from(b);
                                let ptr = env.get_direct_buffer_address(&b)?;
                                let cap = env.get_direct_buffer_capacity(&b)?;
                                let k = ((cap / 4).min(total - hecho)).min(8192);
                                unsafe { std::ptr::copy_nonoverlapping(pcm[hecho * 2..(hecho + k) * 2].as_ptr() as *const u8, ptr, k * 4) };
                                Ok(k)
                            })
                            .map_err(|e| jerr(env, "sonido", e))?;
                        env.call_method(c, "queueInputBuffer", "(IIIJI)V", &[JValue::Int(idx), JValue::Int(0), JValue::Int((n * 4) as i32), JValue::Long(pts), JValue::Int(0)]).map_err(|e| jerr(env, "sonido", e))?;
                        hecho += n;
                        // el sonido es el primer 10 % del avance
                        avance.store((hecho * 100 / total.max(1)) as u32, Ordering::Relaxed);
                    }
                }
            }
            // sacar lo codificado
            loop {
                let oi = env.call_method(c, "dequeueOutputBuffer", "(Landroid/media/MediaCodec$BufferInfo;J)I", &[JValue::Object(&info), JValue::Long(if fin_mandado { TIMEOUT_US } else { 0 })]).and_then(|v| v.i()).map_err(|e| jerr(env, "sonido", e))?;
                if oi == SIN_SALIDA {
                    break;
                }
                if oi == FORMATO_CAMBIO {
                    let f = env.call_method(c, "getOutputFormat", "()Landroid/media/MediaFormat;", &[]).and_then(|v| v.l()).map_err(|e| jerr(env, "sonido", e))?;
                    formato = Some(env.new_global_ref(&f).map_err(|e| jerr(env, "sonido", e))?);
                    continue;
                }
                if oi < 0 {
                    continue;
                }
                let (datos, pts, flags) = sacar(env, c, &info, oi).map_err(|e| jerr(env, "sonido", e))?;
                if flags & FLAG_CONFIG == 0 && !datos.is_empty() {
                    paquetes.push((datos, pts, flags & !FLAG_FIN));
                }
                if flags & FLAG_FIN != 0 {
                    let f = formato.ok_or("el codificador de sonido no dio su formato")?;
                    return Ok((f, paquetes));
                }
            }
        }
    }

    /// Copia un paquete de salida y lo devuelve al codificador.
    fn sacar(env: &mut JNIEnv, c: &JObject, info: &JObject, oi: i32) -> jni::errors::Result<Paquete> {
        let off = env.get_field(info, "offset", "I")?.i()?;
        let size = env.get_field(info, "size", "I")?.i()?;
        let pts = env.get_field(info, "presentationTimeUs", "J")?.j()?;
        let flags = env.get_field(info, "flags", "I")?.i()?;
        let datos = env.with_local_frame(8, |env| -> jni::errors::Result<Vec<u8>> {
            let b = env.call_method(c, "getOutputBuffer", "(I)Ljava/nio/ByteBuffer;", &[JValue::Int(oi)])?.l()?;
            let b = JByteBuffer::from(b);
            let ptr = env.get_direct_buffer_address(&b)?;
            Ok(if size > 0 { unsafe { std::slice::from_raw_parts(ptr.add(off as usize), size as usize).to_vec() } } else { vec![] })
        })?;
        env.call_method(c, "releaseOutputBuffer", "(IZ)V", &[JValue::Int(oi), JValue::Bool(0)])?;
        Ok((datos, pts, flags))
    }

    fn escribir(env: &mut JNIEnv, mux: &JObject, pista: i32, info: &JObject, p: &mut Paquete) -> jni::errors::Result<()> {
        env.with_local_frame(8, |env| -> jni::errors::Result<()> {
            let b = unsafe { env.new_direct_byte_buffer(p.0.as_mut_ptr(), p.0.len())? };
            env.call_method(info, "set", "(IIJI)V", &[JValue::Int(0), JValue::Int(p.0.len() as i32), JValue::Long(p.1), JValue::Int(p.2)])?;
            env.call_method(mux, "writeSampleData", "(ILjava/nio/ByteBuffer;Landroid/media/MediaCodec$BufferInfo;)V", &[JValue::Int(pista), JValue::Object(&b), JValue::Object(info)])?;
            Ok(())
        })
    }

    fn imagen(env: &mut JNIEnv, p: &Pedido, cuadro: &mut dyn FnMut(usize, &mut [u8]), avance: &AtomicU32, cancelar: &AtomicBool, afmt: GlobalRef, mut paquetes: Vec<Paquete>) -> R<()> {
        let (w, h) = (p.w as i32, p.h as i32);
        let fmt = nuevo_formato(env, true, w, h, 0).map_err(|e| jerr(env, "formato de imagen", e))?;
        let bits = ((w * h) as f32 * p.fps as f32 * 0.12) as i32;
        // 2135033992 = COLOR_FormatYUV420Flexible
        for (k, v) in [("color-format", 2_135_033_992), ("bitrate", bits.clamp(2_000_000, 12_000_000)), ("frame-rate", p.fps as i32), ("i-frame-interval", 2)] {
            poner_int(env, &fmt, k, v).map_err(|e| jerr(env, "formato de imagen", e))?;
        }
        let c = codificador(env, "video/avc", &fmt).map_err(|e| jerr(env, "el teléfono no puede codificar video de este tamaño", e))?;
        let ruta = env.new_string(p.ruta.to_string_lossy()).map_err(|e| jerr(env, "archivo", e))?;
        let mux = match env.new_object("android/media/MediaMuxer", "(Ljava/lang/String;I)V", &[JValue::Object(&ruta), JValue::Int(0)]) {
            Ok(m) => m,
            Err(e) => {
                let m = jerr(env, "no se pudo crear el archivo", e);
                cerrar(env, &c);
                return Err(m);
            }
        };
        let r = imagen_bucle(env, &c, &mux, p, cuadro, avance, cancelar, &afmt, &mut paquetes);
        cerrar(env, &c);
        let _ = env.call_method(&mux, "stop", "()V", &[]);
        let _ = env.call_method(&mux, "release", "()V", &[]);
        let _ = env.exception_clear();
        r
    }

    #[allow(clippy::too_many_arguments)]
    fn imagen_bucle(env: &mut JNIEnv, c: &JObject, mux: &JObject, p: &Pedido, cuadro: &mut dyn FnMut(usize, &mut [u8]), avance: &AtomicU32, cancelar: &AtomicBool, afmt: &GlobalRef, paquetes: &mut Vec<Paquete>) -> R<()> {
        let (w, h) = (p.w, p.h);
        let n = p.cuadros();
        let mut rgba = vec![0u8; w * h * 4];
        let info = env.new_object("android/media/MediaCodec$BufferInfo", "()V", &[]).map_err(|e| jerr(env, "imagen", e))?;
        let mut pista_v = -1;
        let mut i = 0usize;
        let mut fin_mandado = false;
        loop {
            if cancelar.load(Ordering::Relaxed) {
                return Err("cancelado".into());
            }
            if !fin_mandado {
                let idx = env.call_method(c, "dequeueInputBuffer", "(J)I", &[JValue::Long(TIMEOUT_US)]).and_then(|v| v.i()).map_err(|e| jerr(env, "imagen", e))?;
                if idx >= 0 {
                    let pts = i as i64 * 1_000_000 / p.fps as i64;
                    if i >= n {
                        env.call_method(c, "queueInputBuffer", "(IIIJI)V", &[JValue::Int(idx), JValue::Int(0), JValue::Int(0), JValue::Long(pts), JValue::Int(FLAG_FIN)]).map_err(|e| jerr(env, "imagen", e))?;
                        fin_mandado = true;
                    } else {
                        cuadro(i, &mut rgba);
                        let tam = env.with_local_frame(16, |env| -> jni::errors::Result<i32> { llenar_yuv(env, c, idx, &rgba, w, h) }).map_err(|e| jerr(env, "imagen", e))?;
                        env.call_method(c, "queueInputBuffer", "(IIIJI)V", &[JValue::Int(idx), JValue::Int(0), JValue::Int(tam), JValue::Long(pts), JValue::Int(0)]).map_err(|e| jerr(env, "imagen", e))?;
                        i += 1;
                        avance.store((100 + i * 900 / n) as u32, Ordering::Relaxed);
                    }
                }
            }
            loop {
                let oi = env.call_method(c, "dequeueOutputBuffer", "(Landroid/media/MediaCodec$BufferInfo;J)I", &[JValue::Object(&info), JValue::Long(if fin_mandado { TIMEOUT_US } else { 0 })]).and_then(|v| v.i()).map_err(|e| jerr(env, "imagen", e))?;
                if oi == SIN_SALIDA {
                    break;
                }
                if oi == FORMATO_CAMBIO {
                    // ya están los dos formatos: se arma el archivo y entra todo el sonido
                    let vf = env.call_method(c, "getOutputFormat", "()Landroid/media/MediaFormat;", &[]).and_then(|v| v.l()).map_err(|e| jerr(env, "imagen", e))?;
                    pista_v = env.call_method(mux, "addTrack", "(Landroid/media/MediaFormat;)I", &[JValue::Object(&vf)]).and_then(|v| v.i()).map_err(|e| jerr(env, "archivo", e))?;
                    let pista_a = env.call_method(mux, "addTrack", "(Landroid/media/MediaFormat;)I", &[JValue::Object(afmt.as_obj())]).and_then(|v| v.i()).map_err(|e| jerr(env, "archivo", e))?;
                    env.call_method(mux, "start", "()V", &[]).map_err(|e| jerr(env, "archivo", e))?;
                    let ainfo = env.new_object("android/media/MediaCodec$BufferInfo", "()V", &[]).map_err(|e| jerr(env, "archivo", e))?;
                    for pq in paquetes.iter_mut() {
                        escribir(env, mux, pista_a, &ainfo, pq).map_err(|e| jerr(env, "sonido al archivo", e))?;
                    }
                    paquetes.clear();
                    continue;
                }
                if oi < 0 {
                    continue;
                }
                let mut pq = sacar(env, c, &info, oi).map_err(|e| jerr(env, "imagen", e))?;
                let fin = pq.2 & FLAG_FIN != 0;
                if pq.2 & FLAG_CONFIG == 0 && !pq.0.is_empty() && pista_v >= 0 {
                    pq.2 &= !FLAG_FIN;
                    escribir(env, mux, pista_v, &info, &mut pq).map_err(|e| jerr(env, "imagen al archivo", e))?;
                }
                if fin {
                    return if pista_v >= 0 { Ok(()) } else { Err("el codificador de imagen no dio su formato".into()) };
                }
            }
        }
    }

    /// Pasa el cuadro RGBA al formato del codificador (YUV 4:2:0, con el paso de filas que pida).
    fn llenar_yuv(env: &mut JNIEnv, c: &JObject, idx: i32, rgba: &[u8], w: usize, h: usize) -> jni::errors::Result<i32> {
        let img = env.call_method(c, "getInputImage", "(I)Landroid/media/Image;", &[JValue::Int(idx)])?.l()?;
        let planos = env.call_method(&img, "getPlanes", "()[Landroid/media/Image$Plane;", &[])?.l()?;
        let planos = jni::objects::JObjectArray::from(planos);
        let mut dst: Vec<(*mut u8, usize, usize, usize)> = vec![];
        for k in 0..3 {
            let pl = env.get_object_array_element(&planos, k)?;
            let b = env.call_method(&pl, "getBuffer", "()Ljava/nio/ByteBuffer;", &[])?.l()?;
            let fila = env.call_method(&pl, "getRowStride", "()I", &[])?.i()? as usize;
            let paso = env.call_method(&pl, "getPixelStride", "()I", &[])?.i()? as usize;
            let b = JByteBuffer::from(b);
            let ptr = env.get_direct_buffer_address(&b)?;
            let cap = env.get_direct_buffer_capacity(&b)?;
            dst.push((ptr, cap, fila, paso));
        }
        unsafe {
            let (py, cy, fy, sy) = dst[0];
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) * 4;
                    let (r, g, b) = (rgba[i] as i32, rgba[i + 1] as i32, rgba[i + 2] as i32);
                    let yy = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
                    let o = y * fy + x * sy;
                    if o < cy {
                        *py.add(o) = yy.clamp(0, 255) as u8;
                    }
                }
            }
            for y in 0..h / 2 {
                for x in 0..w / 2 {
                    // promedio de los cuatro puntos
                    let mut s = [0i32; 3];
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let i = ((y * 2 + dy) * w + x * 2 + dx) * 4;
                        s[0] += rgba[i] as i32;
                        s[1] += rgba[i + 1] as i32;
                        s[2] += rgba[i + 2] as i32;
                    }
                    let (r, g, b) = (s[0] / 4, s[1] / 4, s[2] / 4);
                    let u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
                    let v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
                    for (k, val) in [(1usize, u), (2usize, v)] {
                        let (pp, cc, ff, ss) = dst[k];
                        let o = y * ff + x * ss;
                        if o < cc {
                            *pp.add(o) = val.clamp(0, 255) as u8;
                        }
                    }
                }
            }
        }
        Ok((w * h * 3 / 2) as i32)
    }
}

#[cfg(not(any(windows, target_os = "android")))]
mod sistema {
    use super::*;
    pub fn codificar(_p: &Pedido, _cuadro: &mut dyn FnMut(usize, &mut [u8]), _avance: &AtomicU32, _cancelar: &AtomicBool) -> Result<(), String> {
        Err("en este sistema todavía no se pueden armar videos".into())
    }
}

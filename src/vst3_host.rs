//! Anfitrión de plugins VST3 (Windows): buscar, cargar, procesar audio y notas, parámetros,
//! automatización, estado guardado en el proyecto y la ventana del plugin.
//! Usa las definiciones oficiales del SDK de VST3 (paquete `vst3`, licencia MIT/Apache).
#![allow(non_snake_case)]
use crate::engine::{Ev, Proc, BLOCK};
use crate::plugin_host::{b64_decode, b64_encode, win, ParamInfo, PluginInfo};
use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{Class, ComPtr, ComRef, ComWrapper, Interface};

// ---------------------------------------------------------------- textos

fn c8(s: &[c_char]) -> String {
    let b: Vec<u8> = s.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&b).into_owned()
}
fn c16(s: &[TChar]) -> String {
    let v: Vec<u16> = s.iter().take_while(|c| **c != 0).map(|c| *c as u16).collect();
    String::from_utf16_lossy(&v)
}
fn hex(t: &TUID) -> String {
    t.iter().map(|b| format!("{:02X}", *b as u8)).collect()
}
fn unhex(s: &str) -> Option<TUID> {
    if s.len() != 32 {
        return None;
    }
    let mut t: TUID = [0; 16];
    for (i, x) in t.iter_mut().enumerate() {
        *x = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()? as i8;
    }
    Some(t)
}
fn iid<I: Interface>() -> *const c_char {
    I::IID.as_ptr() as *const c_char
}

// ---------------------------------------------------------------- bibliotecas

struct Lib {
    _lib: libloading::Library,
    fabrica: ComPtr<IPluginFactory>,
}
unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

/// Las bibliotecas no se descargan nunca (algunos plugins dejan hilos vivos).
fn libs() -> &'static Mutex<HashMap<String, Arc<Lib>>> {
    static L: OnceLock<Mutex<HashMap<String, Arc<Lib>>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(HashMap::new()))
}

/// El archivo con el código: en un paquete `X.vst3/Contents/x86_64-win/X.vst3`; si no, el mismo archivo.
fn binario(path: &Path) -> PathBuf {
    if path.is_dir() {
        let stem = path.file_stem().map(|s| s.to_os_string()).unwrap_or_default();
        let mut b = path.join("Contents").join("x86_64-win").join(&stem);
        b.set_extension("vst3");
        return b;
    }
    path.to_path_buf()
}

fn cargar(path: &str) -> Result<Arc<Lib>, String> {
    if let Some(l) = libs().lock().map_err(|_| "error interno")?.get(path) {
        return Ok(l.clone());
    }
    let bin = binario(Path::new(path));
    unsafe {
        let lib = libloading::Library::new(&bin).map_err(|e| format!("No se pudo abrir {}: {e}", bin.display()))?;
        // algunos plugins necesitan su función de arranque antes de dar la fábrica
        if let Ok(init) = lib.get::<unsafe extern "system" fn() -> bool>(b"InitDll\0") {
            init();
        }
        let get = lib.get::<unsafe extern "system" fn() -> *mut IPluginFactory>(b"GetPluginFactory\0").map_err(|_| format!("{} no es un VST3", bin.display()))?;
        let fabrica = ComPtr::from_raw(get()).ok_or("El plugin no tiene fábrica")?;
        let l = Arc::new(Lib { _lib: lib, fabrica });
        libs().lock().map_err(|_| "error interno")?.insert(path.to_string(), l.clone());
        Ok(l)
    }
}

pub fn carpetas() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(p) = std::env::var("CommonProgramFiles") {
        v.push(PathBuf::from(p).join("VST3"));
    }
    if let Ok(p) = std::env::var("LOCALAPPDATA") {
        v.push(PathBuf::from(p).join("Programs").join("Common").join("VST3"));
    }
    v
}

fn buscar(dir: &Path, out: &mut Vec<PathBuf>, prof: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let es_vst3 = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("vst3"));
        if es_vst3 {
            if binario(&p).is_file() {
                out.push(p);
            }
        } else if p.is_dir() && prof < 4 {
            buscar(&p, out, prof + 1);
        }
    }
}

/// Busca plugins VST3 (efectos e instrumentos) en las carpetas dadas.
pub fn scan(dirs: &[PathBuf]) -> (Vec<PluginInfo>, Vec<String>) {
    let mut archivos = vec![];
    for d in dirs {
        buscar(d, &mut archivos, 0);
    }
    let mut out = vec![];
    let mut errs = vec![];
    for f in archivos {
        let path = f.to_string_lossy().to_string();
        let lib = match cargar(&path) {
            Ok(l) => l,
            Err(e) => {
                errs.push(e);
                continue;
            }
        };
        unsafe {
            let fab = &lib.fabrica;
            let mut fi: PFactoryInfo = std::mem::zeroed();
            let vendedor = if fab.getFactoryInfo(&mut fi) == kResultOk { c8(&fi.vendor) } else { String::new() };
            let f2 = fab.cast::<IPluginFactory2>();
            for i in 0..fab.countClasses() {
                let mut ci: PClassInfo = std::mem::zeroed();
                if fab.getClassInfo(i, &mut ci) != kResultOk || c8(&ci.category) != "Audio Module Class" {
                    continue;
                }
                let mut instrumento = false;
                let mut v = vendedor.clone();
                if let Some(f2) = &f2 {
                    let mut c2: PClassInfo2 = std::mem::zeroed();
                    if f2.getClassInfo2(i, &mut c2) == kResultOk {
                        instrumento = c8(&c2.subCategories).split('|').any(|s| s == "Instrument");
                        let vv = c8(&c2.vendor);
                        if !vv.is_empty() {
                            v = vv;
                        }
                    }
                }
                out.push(PluginInfo { path: path.clone(), id: hex(&ci.cid), name: c8(&ci.name), vendor: v, instrument: instrumento });
            }
        }
    }
    (out, errs)
}

// ---------------------------------------------------------------- objetos del anfitrión

struct Anfitrion;
impl Class for Anfitrion {
    type Interfaces = (IHostApplication,);
}
impl IHostApplicationTrait for Anfitrion {
    unsafe fn getName(&self, name: *mut String128) -> tresult {
        let n = &mut *name;
        for (i, c) in "NoName Studio".encode_utf16().chain(std::iter::once(0)).enumerate().take(128) {
            n[i] = c as TChar;
        }
        kResultOk
    }
    unsafe fn createInstance(&self, cid: *mut TUID, _iid: *mut TUID, obj: *mut *mut c_void) -> tresult {
        let pedido: [u8; 16] = std::mem::transmute(*cid);
        if pedido == IMessage::IID {
            if let Some(p) = ComWrapper::new(Mensaje::default()).to_com_ptr::<IMessage>() {
                *obj = p.into_raw() as *mut c_void;
                return kResultOk;
            }
        }
        if pedido == IAttributeList::IID {
            if let Some(p) = ComWrapper::new(Atributos::default()).to_com_ptr::<IAttributeList>() {
                *obj = p.into_raw() as *mut c_void;
                return kResultOk;
            }
        }
        *obj = std::ptr::null_mut();
        kResultFalse
    }
}

enum Valor {
    Int(i64),
    Float(f64),
    Texto(Vec<TChar>),
    Datos(Vec<u8>),
}

#[derive(Default)]
struct Atributos {
    m: Mutex<HashMap<Vec<u8>, Valor>>,
}
impl Class for Atributos {
    type Interfaces = (IAttributeList,);
}
unsafe fn clave(id: *const c_char) -> Vec<u8> {
    if id.is_null() {
        return vec![];
    }
    CStr::from_ptr(id).to_bytes().to_vec()
}
impl IAttributeListTrait for Atributos {
    unsafe fn setInt(&self, id: IAttributeList_::AttrID, value: int64) -> tresult {
        self.m.lock().map(|mut m| m.insert(clave(id), Valor::Int(value))).map_or(kResultFalse, |_| kResultOk)
    }
    unsafe fn getInt(&self, id: IAttributeList_::AttrID, value: *mut int64) -> tresult {
        match self.m.lock().ok().and_then(|m| match m.get(&clave(id)) {
            Some(Valor::Int(v)) => Some(*v),
            _ => None,
        }) {
            Some(v) => {
                *value = v;
                kResultOk
            }
            None => kResultFalse,
        }
    }
    unsafe fn setFloat(&self, id: IAttributeList_::AttrID, value: f64) -> tresult {
        self.m.lock().map(|mut m| m.insert(clave(id), Valor::Float(value))).map_or(kResultFalse, |_| kResultOk)
    }
    unsafe fn getFloat(&self, id: IAttributeList_::AttrID, value: *mut f64) -> tresult {
        match self.m.lock().ok().and_then(|m| match m.get(&clave(id)) {
            Some(Valor::Float(v)) => Some(*v),
            _ => None,
        }) {
            Some(v) => {
                *value = v;
                kResultOk
            }
            None => kResultFalse,
        }
    }
    unsafe fn setString(&self, id: IAttributeList_::AttrID, string: *const TChar) -> tresult {
        let mut v = vec![];
        let mut p = string;
        while !p.is_null() && *p != 0 && v.len() < 65536 {
            v.push(*p);
            p = p.add(1);
        }
        v.push(0);
        self.m.lock().map(|mut m| m.insert(clave(id), Valor::Texto(v))).map_or(kResultFalse, |_| kResultOk)
    }
    unsafe fn getString(&self, id: IAttributeList_::AttrID, string: *mut TChar, sizeInBytes: uint32) -> tresult {
        let Ok(m) = self.m.lock() else { return kResultFalse };
        let Some(Valor::Texto(v)) = m.get(&clave(id)) else { return kResultFalse };
        let n = (sizeInBytes as usize / 2).min(v.len());
        if n == 0 {
            return kResultFalse;
        }
        std::ptr::copy_nonoverlapping(v.as_ptr(), string, n);
        *string.add(n - 1) = 0;
        kResultOk
    }
    unsafe fn setBinary(&self, id: IAttributeList_::AttrID, data: *const c_void, sizeInBytes: uint32) -> tresult {
        let d = if data.is_null() { vec![] } else { std::slice::from_raw_parts(data as *const u8, sizeInBytes as usize).to_vec() };
        self.m.lock().map(|mut m| m.insert(clave(id), Valor::Datos(d))).map_or(kResultFalse, |_| kResultOk)
    }
    unsafe fn getBinary(&self, id: IAttributeList_::AttrID, data: *mut *const c_void, sizeInBytes: *mut uint32) -> tresult {
        let Ok(m) = self.m.lock() else { return kResultFalse };
        let Some(Valor::Datos(v)) = m.get(&clave(id)) else { return kResultFalse };
        // el puntero sigue valiendo mientras viva la lista (como pide VST3)
        *data = v.as_ptr() as *const c_void;
        *sizeInBytes = v.len() as uint32;
        kResultOk
    }
}

struct Mensaje {
    id: Mutex<CString>,
    atributos: ComWrapper<Atributos>,
}
impl Default for Mensaje {
    fn default() -> Self {
        Mensaje { id: Mutex::new(CString::default()), atributos: ComWrapper::new(Atributos::default()) }
    }
}
impl Class for Mensaje {
    type Interfaces = (IMessage,);
}
impl IMessageTrait for Mensaje {
    unsafe fn getMessageID(&self) -> FIDString {
        self.id.lock().map(|s| s.as_ptr()).unwrap_or(std::ptr::null())
    }
    unsafe fn setMessageID(&self, id: FIDString) {
        if let Ok(mut s) = self.id.lock() {
            *s = if id.is_null() { CString::default() } else { CStr::from_ptr(id).to_owned() };
        }
    }
    unsafe fn getAttributes(&self) -> *mut IAttributeList {
        self.atributos.as_com_ref::<IAttributeList>().map(|r| r.as_ptr()).unwrap_or(std::ptr::null_mut())
    }
}

/// Recibe los cambios que hace el usuario en la ventana del plugin (para que el audio los oiga).
struct Manejador {
    cambios: Arc<Mutex<Vec<(u32, f64)>>>,
}
impl Class for Manejador {
    type Interfaces = (IComponentHandler,);
}
impl IComponentHandlerTrait for Manejador {
    unsafe fn beginEdit(&self, _id: ParamID) -> tresult {
        kResultOk
    }
    unsafe fn performEdit(&self, id: ParamID, value: ParamValue) -> tresult {
        if let Ok(mut c) = self.cambios.lock() {
            if let Some(x) = c.iter_mut().find(|x| x.0 == id) {
                x.1 = value;
            } else if c.len() < 512 {
                c.push((id, value));
            }
        }
        kResultOk
    }
    unsafe fn endEdit(&self, _id: ParamID) -> tresult {
        kResultOk
    }
    unsafe fn restartComponent(&self, _flags: int32) -> tresult {
        kResultOk
    }
}

/// Memoria que el plugin lee o escribe como si fuera un archivo (para guardar su estado).
#[derive(Default)]
struct Flujo {
    d: Mutex<(Vec<u8>, usize)>,
}
impl Class for Flujo {
    type Interfaces = (IBStream,);
}
impl IBStreamTrait for Flujo {
    unsafe fn read(&self, buffer: *mut c_void, numBytes: int32, numBytesRead: *mut int32) -> tresult {
        let Ok(mut g) = self.d.lock() else { return kResultFalse };
        let (ref d, ref mut pos) = *g;
        let n = (numBytes.max(0) as usize).min(d.len().saturating_sub(*pos));
        std::ptr::copy_nonoverlapping(d.as_ptr().add(*pos), buffer as *mut u8, n);
        *pos += n;
        if !numBytesRead.is_null() {
            *numBytesRead = n as int32;
        }
        kResultOk
    }
    unsafe fn write(&self, buffer: *mut c_void, numBytes: int32, numBytesWritten: *mut int32) -> tresult {
        let Ok(mut g) = self.d.lock() else { return kResultFalse };
        let n = numBytes.max(0) as usize;
        let pos = g.1;
        if g.0.len() < pos + n {
            g.0.resize(pos + n, 0);
        }
        std::ptr::copy_nonoverlapping(buffer as *const u8, g.0.as_mut_ptr().add(pos), n);
        g.1 = pos + n;
        if !numBytesWritten.is_null() {
            *numBytesWritten = n as int32;
        }
        kResultOk
    }
    unsafe fn seek(&self, pos: int64, mode: int32, result: *mut int64) -> tresult {
        let Ok(mut g) = self.d.lock() else { return kResultFalse };
        let base = match mode {
            1 => g.1 as i64,
            2 => g.0.len() as i64,
            _ => 0,
        };
        let p = (base + pos).clamp(0, g.0.len() as i64);
        g.1 = p as usize;
        if !result.is_null() {
            *result = p;
        }
        kResultOk
    }
    unsafe fn tell(&self, pos: *mut int64) -> tresult {
        let Ok(g) = self.d.lock() else { return kResultFalse };
        if !pos.is_null() {
            *pos = g.1 as i64;
        }
        kResultOk
    }
}
fn flujo(datos: Vec<u8>) -> ComWrapper<Flujo> {
    ComWrapper::new(Flujo { d: Mutex::new((datos, 0)) })
}
fn ptr_flujo(f: &ComWrapper<Flujo>) -> *mut IBStream {
    f.as_com_ref::<IBStream>().map(|r| r.as_ptr()).unwrap_or(std::ptr::null_mut())
}

/// Marco de la ventana: el plugin pide cambiar de tamaño.
struct Marco {
    hwnd: AtomicUsize,
}
impl Class for Marco {
    type Interfaces = (IPlugFrame,);
}
impl IPlugFrameTrait for Marco {
    unsafe fn resizeView(&self, view: *mut IPlugView, newSize: *mut ViewRect) -> tresult {
        if newSize.is_null() {
            return kInvalidArgument;
        }
        let r = *newSize;
        let h = self.hwnd.load(Ordering::Relaxed);
        if h != 0 {
            win::resize(h, (r.right - r.left).max(50) as u32, (r.bottom - r.top).max(30) as u32);
        }
        if let Some(v) = ComRef::from_raw(view) {
            v.onSize(newSize);
        }
        kResultOk
    }
}

// ---------------------------------------------------------------- eventos y parámetros (hilo de audio)

struct ListaEventos {
    v: UnsafeCell<Vec<Event>>,
}
impl Class for ListaEventos {
    type Interfaces = (IEventList,);
}
impl IEventListTrait for ListaEventos {
    unsafe fn getEventCount(&self) -> int32 {
        (*self.v.get()).len() as int32
    }
    unsafe fn getEvent(&self, index: int32, e: *mut Event) -> tresult {
        match (&*self.v.get()).get(index as usize) {
            Some(x) => {
                *e = *x;
                kResultOk
            }
            None => kResultFalse,
        }
    }
    unsafe fn addEvent(&self, e: *mut Event) -> tresult {
        let v = &mut *self.v.get();
        if v.len() < v.capacity() {
            v.push(*e);
        }
        kResultOk
    }
}

struct Cola {
    id: UnsafeCell<u32>,
    puntos: UnsafeCell<Vec<(i32, f64)>>,
}
impl Class for Cola {
    type Interfaces = (IParamValueQueue,);
}
impl IParamValueQueueTrait for Cola {
    unsafe fn getParameterId(&self) -> ParamID {
        *self.id.get()
    }
    unsafe fn getPointCount(&self) -> int32 {
        (*self.puntos.get()).len() as int32
    }
    unsafe fn getPoint(&self, index: int32, sampleOffset: *mut int32, value: *mut ParamValue) -> tresult {
        match (&*self.puntos.get()).get(index as usize) {
            Some(&(s, v)) => {
                *sampleOffset = s;
                *value = v;
                kResultOk
            }
            None => kResultFalse,
        }
    }
    unsafe fn addPoint(&self, sampleOffset: int32, value: ParamValue, index: *mut int32) -> tresult {
        let p = &mut *self.puntos.get();
        if p.len() < p.capacity() {
            p.push((sampleOffset, value));
        }
        if !index.is_null() {
            *index = p.len() as int32 - 1;
        }
        kResultOk
    }
}

struct Cambios {
    colas: Vec<ComWrapper<Cola>>,
    usadas: UnsafeCell<usize>,
}
impl Class for Cambios {
    type Interfaces = (IParameterChanges,);
}
impl Cambios {
    fn new(n: usize) -> Cambios {
        Cambios { colas: (0..n).map(|_| ComWrapper::new(Cola { id: UnsafeCell::new(0), puntos: UnsafeCell::new(Vec::with_capacity(16)) })).collect(), usadas: UnsafeCell::new(0) }
    }
    unsafe fn limpiar(&self) {
        *self.usadas.get() = 0;
    }
    unsafe fn poner(&self, id: u32, v: f64) {
        let u = &mut *self.usadas.get();
        if *u >= self.colas.len() {
            return;
        }
        let c = &self.colas[*u];
        *c.id.get() = id;
        let p = &mut *c.puntos.get();
        p.clear();
        p.push((0, v));
        *u += 1;
    }
}
impl IParameterChangesTrait for Cambios {
    unsafe fn getParameterCount(&self) -> int32 {
        *self.usadas.get() as int32
    }
    unsafe fn getParameterData(&self, index: int32) -> *mut IParamValueQueue {
        if index < 0 || index as usize >= *self.usadas.get() {
            return std::ptr::null_mut();
        }
        self.colas[index as usize].as_com_ref::<IParamValueQueue>().map(|r| r.as_ptr()).unwrap_or(std::ptr::null_mut())
    }
    unsafe fn addParameterData(&self, id: *const ParamID, index: *mut int32) -> *mut IParamValueQueue {
        let u = &mut *self.usadas.get();
        if *u >= self.colas.len() || id.is_null() {
            return std::ptr::null_mut();
        }
        let c = &self.colas[*u];
        *c.id.get() = *id;
        (*c.puntos.get()).clear();
        if !index.is_null() {
            *index = *u as int32;
        }
        *u += 1;
        c.as_com_ref::<IParamValueQueue>().map(|r| r.as_ptr()).unwrap_or(std::ptr::null_mut())
    }
}

// ---------------------------------------------------------------- instancia

struct Vista {
    vista: ComPtr<IPlugView>,
    hwnd: usize,
    _marco: ComWrapper<Marco>,
}

pub struct Vst3Shared {
    _lib: Arc<Lib>,
    comp: ComPtr<IComponent>,
    procesador: ComPtr<IAudioProcessor>,
    ctrl: Option<ComPtr<IEditController>>,
    ctrl_aparte: bool,
    conexion: Option<(ComPtr<IConnectionPoint>, ComPtr<IConnectionPoint>)>,
    _anfitrion: ComWrapper<Anfitrion>,
    _manejador: ComWrapper<Manejador>,
    cambios_gui: Arc<Mutex<Vec<(u32, f64)>>>,
    pub name: String,
    pub uid: u32,
    pub params: Vec<ParamInfo>,
    entradas: Vec<i32>,
    salidas: Vec<i32>,
    sr: f64,
    vista: Mutex<Option<Vista>>,
}
unsafe impl Send for Vst3Shared {}
unsafe impl Sync for Vst3Shared {}

impl Drop for Vst3Shared {
    fn drop(&mut self) {
        self.close_gui();
        unsafe {
            if let Some((a, b)) = &self.conexion {
                a.disconnect(b.as_ptr());
                b.disconnect(a.as_ptr());
            }
            self.comp.setActive(0);
            if let Some(c) = &self.ctrl {
                c.setComponentHandler(std::ptr::null_mut());
                if self.ctrl_aparte {
                    c.terminate();
                }
            }
            self.comp.terminate();
        }
    }
}

/// Crea, inicia y activa una instancia VST3 (desde el hilo de la interfaz).
pub fn instantiate(path: &str, id: &str, uid: u32, sr: f64, estado: &str) -> Result<Arc<Vst3Shared>, String> {
    let lib = cargar(path)?;
    let cid = unhex(id).ok_or("Identificador de plugin VST3 inválido")?;
    unsafe {
        let fab = &lib.fabrica;
        let mut ci: PClassInfo = std::mem::zeroed();
        let mut nombre = String::from("VST3");
        for i in 0..fab.countClasses() {
            if fab.getClassInfo(i, &mut ci) == kResultOk && ci.cid == cid {
                nombre = c8(&ci.name);
            }
        }
        let mut obj: *mut c_void = std::ptr::null_mut();
        if fab.createInstance(cid.as_ptr(), iid::<IComponent>(), &mut obj) != kResultOk {
            return Err(format!("{nombre}: no se pudo crear el plugin"));
        }
        let comp = ComPtr::from_raw(obj as *mut IComponent).ok_or("El plugin no devolvió nada")?;
        let anfitrion = ComWrapper::new(Anfitrion);
        let contexto = anfitrion.as_com_ref::<IHostApplication>().map(|r| r.as_ptr() as *mut FUnknown).unwrap_or(std::ptr::null_mut());
        if comp.initialize(contexto) != kResultOk {
            return Err(format!("{nombre}: no arrancó"));
        }
        let procesador = comp.cast::<IAudioProcessor>().ok_or(format!("{nombre}: no procesa audio"))?;
        // controlador: el mismo objeto o uno aparte
        let (ctrl, aparte) = match comp.cast::<IEditController>() {
            Some(c) => (Some(c), false),
            None => {
                let mut ccid: TUID = [0; 16];
                let mut c = None;
                if comp.getControllerClassId(&mut ccid) == kResultOk {
                    let mut o: *mut c_void = std::ptr::null_mut();
                    if fab.createInstance(ccid.as_ptr(), iid::<IEditController>(), &mut o) == kResultOk {
                        if let Some(e) = ComPtr::from_raw(o as *mut IEditController) {
                            if e.initialize(contexto) == kResultOk {
                                c = Some(e);
                            }
                        }
                    }
                }
                (c, true)
            }
        };
        let conexion = if aparte {
            match (comp.cast::<IConnectionPoint>(), ctrl.as_ref().and_then(|c| c.cast::<IConnectionPoint>())) {
                (Some(a), Some(b)) => {
                    a.connect(b.as_ptr());
                    b.connect(a.as_ptr());
                    Some((a, b))
                }
                _ => None,
            }
        } else {
            None
        };
        // buses: el principal de entrada y de salida en estéreo, y la entrada de notas
        let cuantos = |t: MediaType, d: BusDirection| comp.getBusCount(t, d).max(0);
        let canales = |d: BusDirection| -> Vec<i32> {
            (0..cuantos(MediaTypes_::kAudio as MediaType, d))
                .map(|i| {
                    let mut b: BusInfo = std::mem::zeroed();
                    if comp.getBusInfo(MediaTypes_::kAudio as MediaType, d, i, &mut b) == kResultOk {
                        b.channelCount.max(0)
                    } else {
                        0
                    }
                })
                .collect()
        };
        let (mut ent, mut sal) = (canales(BusDirections_::kInput as BusDirection), canales(BusDirections_::kOutput as BusDirection));
        let mut arr_e: Vec<SpeakerArrangement> = ent.iter().map(|_| SpeakerArr::kStereo).collect();
        let mut arr_s: Vec<SpeakerArrangement> = sal.iter().map(|_| SpeakerArr::kStereo).collect();
        if procesador.setBusArrangements(arr_e.as_mut_ptr(), arr_e.len() as i32, arr_s.as_mut_ptr(), arr_s.len() as i32) == kResultOk {
            ent.iter_mut().for_each(|c| *c = 2);
            sal.iter_mut().for_each(|c| *c = 2);
        } else {
            // el plugin no acepta estéreo en todo: se usa lo que dice cada bus
            for (d, v) in [(BusDirections_::kInput, &mut ent), (BusDirections_::kOutput, &mut sal)] {
                for (i, c) in v.iter_mut().enumerate() {
                    let mut a: SpeakerArrangement = 0;
                    if procesador.getBusArrangement(d as BusDirection, i as i32, &mut a) == kResultOk {
                        *c = a.count_ones() as i32;
                    }
                }
            }
        }
        for (d, n) in [(BusDirections_::kInput, ent.len()), (BusDirections_::kOutput, sal.len())] {
            for i in 0..n {
                comp.activateBus(MediaTypes_::kAudio as MediaType, d as BusDirection, i as i32, (i == 0) as TBool);
            }
        }
        if cuantos(MediaTypes_::kEvent as MediaType, BusDirections_::kInput as BusDirection) > 0 {
            comp.activateBus(MediaTypes_::kEvent as MediaType, BusDirections_::kInput as BusDirection, 0, 1);
        }
        let mut setup = ProcessSetup { processMode: ProcessModes_::kRealtime as int32, symbolicSampleSize: SymbolicSampleSizes_::kSample32 as int32, maxSamplesPerBlock: BLOCK as int32, sampleRate: sr };
        if procesador.setupProcessing(&mut setup) != kResultOk {
            return Err(format!("{nombre}: no aceptó la frecuencia de muestreo"));
        }
        comp.setActive(1);
        // el controlador arranca con el estado del componente
        if let (Some(c), true) = (&ctrl, aparte) {
            let f = flujo(vec![]);
            if comp.getState(ptr_flujo(&f)) == kResultOk {
                f.seek(0, 0, std::ptr::null_mut());
                c.setComponentState(ptr_flujo(&f));
            }
        }
        let cambios_gui = Arc::new(Mutex::new(Vec::new()));
        let manejador = ComWrapper::new(Manejador { cambios: cambios_gui.clone() });
        let mut params = vec![];
        if let Some(c) = &ctrl {
            if let Some(h) = manejador.as_com_ref::<IComponentHandler>() {
                c.setComponentHandler(h.as_ptr());
            }
            for i in 0..c.getParameterCount() {
                let mut pi: ParameterInfo = std::mem::zeroed();
                if c.getParameterInfo(i, &mut pi) != kResultOk {
                    continue;
                }
                let f = pi.flags as u32;
                if f & (ParameterInfo_::ParameterFlags_::kIsReadOnly as u32 | ParameterInfo_::ParameterFlags_::kIsHidden as u32 | ParameterInfo_::ParameterFlags_::kIsProgramChange as u32) != 0 {
                    continue;
                }
                params.push(ParamInfo { id: pi.id, name: c16(&pi.title), min: 0.0, max: 1.0, stepped: false });
            }
        }
        let sh = Vst3Shared {
            _lib: lib.clone(),
            comp,
            procesador,
            ctrl,
            ctrl_aparte: aparte,
            conexion,
            _anfitrion: anfitrion,
            _manejador: manejador,
            cambios_gui,
            name: nombre,
            uid,
            params,
            entradas: ent,
            salidas: sal,
            sr,
            vista: Mutex::new(None),
        };
        if !estado.is_empty() {
            sh.load_state(estado);
        }
        Ok(Arc::new(sh))
    }
}

impl Vst3Shared {
    /// Estado: componente y controlador juntos («vst3:» + base64 de [largo][componente][controlador]).
    pub fn save_state(&self) -> String {
        unsafe {
            let fc = flujo(vec![]);
            if self.comp.getState(ptr_flujo(&fc)) != kResultOk {
                return String::new();
            }
            let comp = fc.d.lock().map(|g| g.0.clone()).unwrap_or_default();
            let mut ctrl = vec![];
            if let (Some(c), true) = (&self.ctrl, self.ctrl_aparte) {
                let f = flujo(vec![]);
                if c.getState(ptr_flujo(&f)) == kResultOk {
                    ctrl = f.d.lock().map(|g| g.0.clone()).unwrap_or_default();
                }
            }
            let mut v = (comp.len() as u32).to_le_bytes().to_vec();
            v.extend(comp);
            v.extend(ctrl);
            format!("vst3:{}", b64_encode(&v))
        }
    }
    pub fn load_state(&self, s: &str) -> bool {
        let Some(d) = s.strip_prefix("vst3:").and_then(b64_decode) else { return false };
        if d.len() < 4 {
            return false;
        }
        let n = u32::from_le_bytes([d[0], d[1], d[2], d[3]]) as usize;
        let Some(comp) = d.get(4..4 + n) else { return false };
        let ctrl = &d[4 + n..];
        unsafe {
            let f = flujo(comp.to_vec());
            let ok = self.comp.setState(ptr_flujo(&f)) == kResultOk;
            if let Some(c) = &self.ctrl {
                let f = flujo(comp.to_vec());
                c.setComponentState(ptr_flujo(&f));
                if self.ctrl_aparte && !ctrl.is_empty() {
                    let f = flujo(ctrl.to_vec());
                    c.setState(ptr_flujo(&f));
                }
            }
            ok
        }
    }

    pub fn make_proc(self: &Arc<Self>) -> Box<dyn Proc> {
        let mk = |v: &[i32]| -> Vec<Vec<f32>> { v.iter().flat_map(|&c| (0..c).map(|_| vec![0.0f32; BLOCK])).collect() };
        let mut p = Box::new(Vst3Proc {
            sh: self.clone(),
            empezo: false,
            ibufs: mk(&self.entradas),
            obufs: mk(&self.salidas),
            iptrs: vec![],
            optrs: vec![],
            ibus: vec![],
            obus: vec![],
            eventos: ComWrapper::new(ListaEventos { v: UnsafeCell::new(Vec::with_capacity(512)) }),
            cambios: ComWrapper::new(Cambios::new(128)),
            salida_cambios: ComWrapper::new(Cambios::new(64)),
            pvals: Vec::with_capacity(128),
            contexto: unsafe { std::mem::zeroed() },
            muestras: 0,
        });
        p.iptrs = p.ibufs.iter_mut().map(|b| b.as_mut_ptr()).collect();
        p.optrs = p.obufs.iter_mut().map(|b| b.as_mut_ptr()).collect();
        let mut k = 0;
        for &c in &self.entradas {
            let mut b: AudioBusBuffers = unsafe { std::mem::zeroed() };
            b.numChannels = c;
            b.__field0.channelBuffers32 = unsafe { p.iptrs.as_mut_ptr().add(k) };
            p.ibus.push(b);
            k += c as usize;
        }
        let mut k = 0;
        for &c in &self.salidas {
            let mut b: AudioBusBuffers = unsafe { std::mem::zeroed() };
            b.numChannels = c;
            b.__field0.channelBuffers32 = unsafe { p.optrs.as_mut_ptr().add(k) };
            p.obus.push(b);
            k += c as usize;
        }
        p
    }

    pub fn poll(&self) {
        let cerrada = self.vista.lock().ok().and_then(|v| v.as_ref().map(|v| v.hwnd)).is_some_and(win::was_closed);
        if cerrada {
            self.close_gui();
        }
    }
    pub fn gui_open(&self) -> bool {
        self.vista.lock().map(|v| v.is_some()).unwrap_or(false)
    }
    pub fn has_gui(&self) -> bool {
        self.ctrl.is_some()
    }
    pub fn open_gui(&self, titulo: &str) -> Result<(), String> {
        if let Some(v) = self.vista.lock().map_err(|_| "error interno")?.as_ref() {
            win::focus(v.hwnd);
            return Ok(());
        }
        let c = self.ctrl.as_ref().ok_or("Este plugin no tiene interfaz gráfica")?;
        unsafe {
            let vista = ComPtr::from_raw(c.createView(ViewType::kEditor)).ok_or("Este plugin no tiene interfaz gráfica")?;
            if vista.isPlatformTypeSupported(kPlatformTypeHWND) != kResultOk {
                return Err("El plugin no ofrece una interfaz para Windows".into());
            }
            let mut r: ViewRect = std::mem::zeroed();
            vista.getSize(&mut r);
            let (w, h) = ((r.right - r.left).max(200) as u32, (r.bottom - r.top).max(100) as u32);
            let redimensionable = vista.canResize() == kResultTrue;
            let hwnd = win::create(titulo, w, h, redimensionable)?;
            let marco = ComWrapper::new(Marco { hwnd: AtomicUsize::new(hwnd) });
            if let Some(m) = marco.as_com_ref::<IPlugFrame>() {
                vista.setFrame(m.as_ptr());
            }
            if vista.attached(hwnd as *mut c_void, kPlatformTypeHWND) != kResultOk {
                vista.setFrame(std::ptr::null_mut());
                win::destroy(hwnd);
                return Err("El plugin no pudo mostrar su interfaz".into());
            }
            win::show(hwnd);
            *self.vista.lock().map_err(|_| "error interno")? = Some(Vista { vista, hwnd, _marco: marco });
        }
        Ok(())
    }
    pub fn close_gui(&self) {
        let Ok(mut g) = self.vista.lock() else { return };
        let Some(v) = g.take() else { return };
        unsafe {
            v.vista.setFrame(std::ptr::null_mut());
            v.vista.removed();
        }
        let h = v.hwnd;
        drop(v);
        win::destroy(h);
    }
}

// ---------------------------------------------------------------- procesador

pub struct Vst3Proc {
    sh: Arc<Vst3Shared>,
    empezo: bool,
    ibufs: Vec<Vec<f32>>,
    obufs: Vec<Vec<f32>>,
    iptrs: Vec<*mut f32>,
    optrs: Vec<*mut f32>,
    ibus: Vec<AudioBusBuffers>,
    obus: Vec<AudioBusBuffers>,
    eventos: ComWrapper<ListaEventos>,
    cambios: ComWrapper<Cambios>,
    salida_cambios: ComWrapper<Cambios>,
    pvals: Vec<(u32, f64)>,
    contexto: ProcessContext,
    muestras: i64,
}
unsafe impl Send for Vst3Proc {}

impl Drop for Vst3Proc {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Proc for Vst3Proc {
    fn uid(&self) -> u32 {
        self.sh.uid
    }
    fn set_param(&mut self, id: u32, v: f64) {
        let v = v.clamp(0.0, 1.0);
        if let Some(e) = self.pvals.iter_mut().find(|e| e.0 == id) {
            e.1 = v;
        } else if self.pvals.len() < self.pvals.capacity() {
            self.pvals.push((id, v));
        }
    }
    fn stop(&mut self) {
        if self.empezo {
            self.empezo = false;
            unsafe {
                self.sh.procesador.setProcessing(0);
            }
        }
    }
    fn process(&mut self, l: &mut [f32], r: &mut [f32], ev: &[Ev]) {
        let n = l.len().min(r.len()).min(BLOCK);
        if n == 0 {
            return;
        }
        unsafe {
            if !self.empezo {
                self.sh.procesador.setProcessing(1);
                self.empezo = true;
            }
        }
        // entrada: bus principal con nuestra señal
        if let Some(&c) = self.sh.entradas.first() {
            for ch in 0..c as usize {
                let b = &mut self.ibufs[ch];
                match (c, ch) {
                    (1, _) => (0..n).for_each(|i| b[i] = (l[i] + r[i]) * 0.5),
                    (_, 0) => b[..n].copy_from_slice(&l[..n]),
                    (_, 1) => b[..n].copy_from_slice(&r[..n]),
                    _ => b[..n].fill(0.0),
                }
            }
            for b in self.ibufs.iter_mut().skip(c as usize) {
                b[..n].fill(0.0);
            }
        }
        for b in self.obufs.iter_mut() {
            b[..n].fill(0.0);
        }
        // notas
        unsafe {
            let v = &mut *self.eventos.v.get();
            v.clear();
            for e in ev.iter().take(v.capacity()) {
                let mut x: Event = std::mem::zeroed();
                x.busIndex = 0;
                x.sampleOffset = e.at.min(n as u32 - 1) as i32;
                if e.on {
                    x.r#type = Event_::EventTypes_::kNoteOnEvent as u16;
                    x.__field0.noteOn = NoteOnEvent { channel: 0, pitch: e.note as i16, tuning: 0.0, velocity: e.vel, length: 0, noteId: -1 };
                } else {
                    x.r#type = Event_::EventTypes_::kNoteOffEvent as u16;
                    x.__field0.noteOff = NoteOffEvent { channel: 0, pitch: e.note as i16, velocity: 0.0, noteId: -1, tuning: 0.0 };
                }
                v.push(x);
            }
            // parámetros: automatización y lo que se movió en la ventana del plugin
            self.cambios.limpiar();
            self.salida_cambios.limpiar();
            for &(id, val) in &self.pvals {
                self.cambios.poner(id, val);
            }
            self.pvals.clear();
            if let Ok(mut g) = self.sh.cambios_gui.try_lock() {
                for (id, val) in g.drain(..) {
                    self.cambios.poner(id, val);
                }
            }
        }
        self.contexto.sampleRate = self.sh.sr;
        self.contexto.projectTimeSamples = self.muestras;
        self.contexto.continousTimeSamples = self.muestras;
        let mut datos = ProcessData {
            processMode: ProcessModes_::kRealtime as int32,
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as int32,
            numSamples: n as int32,
            numInputs: self.ibus.len() as int32,
            numOutputs: self.obus.len() as int32,
            inputs: if self.ibus.is_empty() { std::ptr::null_mut() } else { self.ibus.as_mut_ptr() },
            outputs: if self.obus.is_empty() { std::ptr::null_mut() } else { self.obus.as_mut_ptr() },
            inputParameterChanges: self.cambios.as_com_ref::<IParameterChanges>().map(|r| r.as_ptr()).unwrap_or(std::ptr::null_mut()),
            outputParameterChanges: self.salida_cambios.as_com_ref::<IParameterChanges>().map(|r| r.as_ptr()).unwrap_or(std::ptr::null_mut()),
            inputEvents: self.eventos.as_com_ref::<IEventList>().map(|r| r.as_ptr()).unwrap_or(std::ptr::null_mut()),
            outputEvents: std::ptr::null_mut(),
            processContext: &mut self.contexto,
        };
        unsafe {
            self.sh.procesador.process(&mut datos);
        }
        self.muestras += n as i64;
        // salida: bus principal
        match self.sh.salidas.first() {
            Some(1) => {
                l[..n].copy_from_slice(&self.obufs[0][..n]);
                r[..n].copy_from_slice(&self.obufs[0][..n]);
            }
            Some(c) if *c >= 2 => {
                l[..n].copy_from_slice(&self.obufs[0][..n]);
                r[..n].copy_from_slice(&self.obufs[1][..n]);
            }
            _ => {}
        }
    }
}

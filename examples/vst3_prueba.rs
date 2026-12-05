//! Prueba del anfitrión VST3: busca plugins en una carpeta, abre el primero, procesa un tono,
//! mueve un parámetro, guarda y recupera el estado.
#[cfg(windows)]
fn main() {
    use noname_studio::plugin_host::{instantiate, scan};
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("carpeta"));
    let (lista, errs) = scan(&[dir]);
    println!("encontrados: {} · errores: {:?}", lista.len(), errs);
    for p in &lista {
        println!("  {} · {} · {} · instrumento {} · id {}", p.name, p.vendor, p.path, p.instrument, p.id);
    }
    let Some(p) = lista.first() else { return };
    let sh = instantiate(&p.path, &p.id, 7, 48000.0, "").expect("abrir");
    println!("abierto: {} · {} parámetros: {:?}", sh.name, sh.params.len(), sh.params.iter().map(|x| &x.name).collect::<Vec<_>>());
    let mut pr = sh.make_proc();
    let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
    let tono = |k: usize| -> Vec<f32> { (0..256).map(|i| 0.5 * (((k * 256 + i) as f32) * 440.0 * std::f32::consts::TAU / 48000.0).sin()).collect() };
    let mut correr = |pr: &mut Box<dyn noname_studio::engine::Proc>, bloques: usize| {
        let mut sal = vec![];
        for k in 0..bloques {
            let (mut l, mut r) = (tono(k), tono(k));
            pr.process(&mut l, &mut r, &[]);
            sal.extend(l);
        }
        rms(&sal) / rms(&tono(0))
    };
    println!("ganancia con el valor inicial: {:.3}", correr(&mut pr, 20));
    if let Some(par) = sh.params.first() {
        pr.set_param(par.id, 0.25);
        println!("ganancia con el parámetro en 0,25: {:.3}", correr(&mut pr, 20));
    }
    let st = sh.save_state();
    println!("estado guardado: {} caracteres ({}…)", st.len(), &st[..st.len().min(24)]);
    drop(pr);
    drop(sh);
    let sh2 = instantiate(&p.path, &p.id, 8, 48000.0, &st).expect("abrir de nuevo");
    let mut pr2 = sh2.make_proc();
    println!("ganancia después de cargar el estado: {:.3}", correr(&mut pr2, 20));
    println!("tiene interfaz: {}", sh2.has_gui());
}
#[cfg(not(windows))]
fn main() {}

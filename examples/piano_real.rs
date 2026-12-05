//! Prueba de los pianos de verdad para tocar en vivo: cada uno debe sonar y callarse al soltar;
//! el «Gran concierto» con su sala; «Mantener» con muchas notas a la vez; el clic que se suelta solo.
use noname_studio::engine::{Cmd, Engine, Status};
use noname_studio::project::Project;
use std::sync::Arc;

fn pico(e: &mut Engine, bloques: usize) -> f32 {
    let mut out = vec![0.0f32; 512 * 2];
    let mut p = 0.0f32;
    for _ in 0..bloques {
        e.render(&mut out);
        assert!(out.iter().all(|x| x.is_finite()));
        p = out.iter().fold(p, |a, x| a.max(x.abs()));
    }
    p
}
fn on(m: u8, prog: u16, g: f32, sala: bool, corto: bool) -> Cmd {
    Cmd::PianoReal { on: true, m, v: 0.8, g, prog, sala, corto }
}
fn off(m: u8) -> Cmd {
    Cmd::PianoReal { on: false, m, v: 0.0, g: 1.0, prog: 0, sala: false, corto: false }
}

fn main() {
    noname_studio::banco::fuente();
    let mut e = Engine::new(48000.0, Project::demo(), Arc::new(Status::new()));
    pico(&mut e, 20);
    for (nombre, prog, g, sala) in [("piano de cola", 0, 1.0, false), ("gran concierto", 0, 5.0, true), ("vibráfono", 11, 1.0, false), ("sitar", 104, 0.8, false)] {
        e.handle(on(60, prog, g, sala, false));
        let sonando = pico(&mut e, 40);
        e.handle(off(60));
        let cola = pico(&mut e, 40);
        pico(&mut e, 600);
        let despues = pico(&mut e, 20);
        println!("{nombre:>15}: pico {sonando:.3}  cola tras soltar {cola:.3}  al final {despues:.4}");
    }
    // «Mantener»: 120 notas sin soltar (acordes rápidos), la primera tiene que seguir sonando
    e.handle(on(36, 0, 1.0, false, false));
    pico(&mut e, 2);
    for i in 0..120u8 {
        e.handle(on(40 + i % 50, 0, 1.0, false, false));
        pico(&mut e, 1);
    }
    let todas = pico(&mut e, 10);
    for i in 0..50u8 {
        e.handle(off(40 + i));
    }
    pico(&mut e, 300);
    let sola = pico(&mut e, 10);
    println!("mantener: con 120 notas {todas:.3}; soltando todas menos la primera queda {sola:.4} (tiene que ser > 0)");
    e.handle(off(36));
    pico(&mut e, 600);
    // clic en una tecla: suena y se suelta solo
    e.handle(on(64, 0, 1.0, false, true));
    let clic = pico(&mut e, 20);
    pico(&mut e, 700);
    println!("clic: {clic:.3}, después {:.4}", pico(&mut e, 20));
}

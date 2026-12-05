//! Prueba de los pianos de verdad para tocar en vivo: cada uno debe sonar y callarse al soltar.
use noname_studio::engine::{Cmd, Engine, Status};
use noname_studio::project::Project;
use std::sync::Arc;

fn pico(e: &mut Engine, bloques: usize) -> f32 {
    let mut out = vec![0.0f32; 512 * 2];
    let mut p = 0.0f32;
    for _ in 0..bloques {
        e.render(&mut out);
        p = out.iter().fold(p, |a, x| a.max(x.abs()));
    }
    p
}

fn main() {
    noname_studio::banco::fuente();
    let sr = 48000.0;
    let mut e = Engine::new(sr, Project::demo(), Arc::new(Status::new()));
    pico(&mut e, 20);
    for (nombre, prog) in [("cola", 0), ("cola otra vez", 0), ("brillante", 1), ("bar", 3), ("cola eléctrico", 2), ("Rhodes", 4), ("FM", 5), ("clavecín", 6), ("clavinet", 7)] {
        e.handle(Cmd::PianoReal { on: true, m: 60, v: 0.8, g: 1.0, prog });
        let sonando = pico(&mut e, 40);
        e.handle(Cmd::PianoReal { on: false, m: 60, v: 0.0, g: 1.0, prog: 0 });
        pico(&mut e, 200);
        let despues = pico(&mut e, 20);
        println!("{nombre:>15}: pico {sonando:.3}  tras soltar {despues:.4}");
    }
}

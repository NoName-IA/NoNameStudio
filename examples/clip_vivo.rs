//! Prueba: cambiar un clip de audio mientras suena se oye al instante (volumen, silenciar la pista,
//! tono) sin esperar a que el clip vuelva a empezar.
//! `cargo run --example clip_vivo`
use noname_studio::engine::{Cmd, Engine, Mode, Status};
use noname_studio::media::Buf;
use noname_studio::project::*;
use std::sync::Arc;

fn pico(e: &mut Engine, bloques: usize) -> f32 {
    let mut b = vec![0f32; 1024];
    let mut pk = 0f32;
    for _ in 0..bloques {
        e.render(&mut b);
        pk = b.iter().fold(pk, |m, x| m.max(x.abs()));
    }
    pk
}

fn main() {
    let sr = 48_000.0;
    let mut p = Project::empty("vivo", 120.0);
    let mut c = Channel::new(1, Inst::Audio);
    c.vol = 1.0;
    p.channels.push(c);
    p.tracks = vec!["Pista 1".into()];
    // clip largo (8 compases) con un tono de 220 Hz
    p.audio_clips.push(AudioClip { id: 7, ch: 1, track: 0, start: 0, len: 128, off: 0.0, takes: vec!["tono.wav".into()], active: 0, gain: 1.0, pitch: 0.0, bpm: 0.0, fade_in: 0.0, fade_out: 0.0, reverse: false });
    let n = (sr * 20.0) as usize;
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        let v = (i as f32 / sr * 220.0 * std::f32::consts::TAU).sin() * 0.5;
        data.push(v);
        data.push(v);
    }
    let st = Arc::new(Status::new());
    let mut e = Engine::new(sr, p.clone(), st);
    e.handle(Cmd::File { key: "tono.wav".into(), buf: Some(Arc::new(Buf { data, sr, ch: 2 })) });
    e.handle(Cmd::Play { mode: Mode::Song, from_step: 0 });
    let antes = pico(&mut e, 40);
    // a mitad del clip: volumen del clip a la mitad
    let mut q = p.clone();
    q.audio_clips[0].gain = 0.25;
    e.handle(Cmd::Project(Box::new(q.clone())));
    let _ = pico(&mut e, 2);
    let despues = pico(&mut e, 20);
    // silenciar la pista
    q.pista_mut(0).mute = true;
    e.handle(Cmd::Project(Box::new(q.clone())));
    let _ = pico(&mut e, 2);
    let mudo = pico(&mut e, 20);
    // vuelve a sonar sin esperar al inicio del clip
    q.pista_mut(0).mute = false;
    e.handle(Cmd::Project(Box::new(q.clone())));
    let _ = pico(&mut e, 2);
    let vuelve = pico(&mut e, 20);
    let ok = antes > 0.3 && (despues / antes - 0.25).abs() < 0.08 && mudo < 1e-4 && vuelve > 0.05;
    println!("{}  clip en vivo: pico al inicio {antes:.3} · gain 0,25 → {despues:.3} · pista muda → {mudo:.5} · vuelve → {vuelve:.3}", if ok { "OK" } else { "FALLA" });
    if !ok {
        std::process::exit(1);
    }
}

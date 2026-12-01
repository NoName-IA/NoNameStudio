//! Prueba de la recreación: `cargo run --example recrear_prueba -- mezcla.wav voz.wav bateria.wav bajo.wav otros.wav`
use noname_studio::media;
use noname_studio::recrear;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let leer = |i: usize| a.get(i).and_then(|p| media::decode(std::path::Path::new(p)).ok());
    let mezcla = leer(0).expect("falta la mezcla");
    let (voz, bat, bajo, otros) = (leer(1), leer(2), leer(3), leer(4));
    let r = recrear::recrear(&mezcla, voz.as_ref(), bat.as_ref(), bajo.as_ref(), otros.as_ref()).expect("sin pulso");
    let p = r.pulso.unwrap();
    println!("tempo {:.2} bpm · primer tiempo en {:.3} s · tono {:?} · {} pasos", p.bpm, p.inicio, r.tono, r.pasos);
    let fila = |v: &[f32]| v.iter().take(32).map(|x| if *x > 0.0 { 'X' } else { '.' }).collect::<String>();
    println!("bombo  {}", fila(&r.bombo));
    println!("caja   {}", fila(&r.caja));
    println!("hi-hat {}", fila(&r.hihat));
    println!("golpes: bombo {} caja {} hihat {}", r.bombo.iter().filter(|x| **x > 0.0).count(), r.caja.iter().filter(|x| **x > 0.0).count(), r.hihat.iter().filter(|x| **x > 0.0).count());
    println!("bajo: {} notas, primeras {:?}", r.bajo.len(), r.bajo.iter().take(6).map(|n| (n.s, n.l, n.m)).collect::<Vec<_>>());
    println!("melodía: {} notas, primeras {:?}", r.melodia.len(), r.melodia.iter().take(6).map(|n| (n.s, n.l, n.m)).collect::<Vec<_>>());
    println!("acordes: {}", r.nombres_acordes.join(" "));
}

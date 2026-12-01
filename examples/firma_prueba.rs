//! Prueba de la firma en lo que se exporta: escribe un WAV y un MP3 firmados en la carpeta dada.
//! Uso: cargo run --example firma_prueba -- <carpeta>
use noname_studio::export::{firmar_mp3, firmar_wav, wav_bytes};
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("carpeta"));
    let sr = 44_100u32;
    let pcm: Vec<i16> = (0..sr as usize * 2).map(|i| ((i as f32 / 2.0 * 440.0 * std::f32::consts::TAU / sr as f32).sin() * 8000.0) as i16).collect();
    std::fs::write(dir.join("firma.wav"), firmar_wav(wav_bytes(&pcm, sr))).unwrap();
    let cfg = shine_rs::Mp3EncoderConfig::new().sample_rate(sr).bitrate(192).channels(2).stereo_mode(shine_rs::StereoMode::Stereo);
    std::fs::write(dir.join("firma.mp3"), firmar_mp3(shine_rs::encode_pcm_to_mp3(cfg, &pcm).unwrap())).unwrap();
    for f in ["firma.wav", "firma.mp3"] {
        let b = noname_studio::media::decode(&dir.join(f)).unwrap();
        println!("{f}: se lee bien, {} cuadros", b.frames());
    }
}

//! Listens to a microphone and prints the phrases it hears.
//!
//!   cargo run -p rogue-studio-voice --example listen -- <libvosk dir> <model dir> [seconds] "phrase one" "phrase two" …

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rogue_studio_voice::{Capture, Vosk, input_devices};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [lib, model, secs, phrases @ ..] = args.as_slice() else {
        return Err("usage: listen <libvosk dir> <model dir> <seconds> <phrases…>".into());
    };
    for d in input_devices()? {
        println!("microphone: {} [{}] {}", d.name, d.id, if d.is_default { "(default)" } else { "" });
    }
    let vosk = Vosk::load(&[PathBuf::from(lib)])?;
    let model = vosk.model(&PathBuf::from(model))?;
    let mic = Capture::open(None)?;
    println!("listening on {} at {} Hz", mic.device_name, mic.sample_rate);
    let mut rec = model.recognizer(mic.sample_rate as f32, phrases)?;
    let end = Instant::now() + Duration::from_secs(secs.parse().unwrap_or(10));
    while Instant::now() < end {
        if let Ok(chunk) = mic.audio.recv_timeout(Duration::from_millis(200))
            && let Some(h) = rec.accept(&chunk.samples)
        {
            println!("heard: {} ({:.2})", h.text, h.confidence);
        }
    }
    Ok(())
}

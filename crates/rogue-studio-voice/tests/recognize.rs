//! Real Vosk recognition of synthesized speech (pico TTS).
//! Runs when ROGUE_VOSK_LIB (folder with libvosk) and ROGUE_VOSK_MODEL
//! (an unpacked English small model) are set.

use std::path::PathBuf;

use rogue_studio_voice::{Vosk, read_wav};

fn setup() -> Option<(Vosk, PathBuf)> {
    let lib = std::env::var_os("ROGUE_VOSK_LIB")?;
    let model = std::env::var_os("ROGUE_VOSK_MODEL")?;
    Some((Vosk::load(&[PathBuf::from(lib)]).expect("libvosk loads"), PathBuf::from(model)))
}

fn hear(rec: &mut rogue_studio_voice::Recognizer, file: &str) -> Vec<String> {
    let bytes = std::fs::read(format!("{}/tests/fixtures/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let (_, samples) = read_wav(&bytes).unwrap();
    let mut out = Vec::new();
    // Feed in 100 ms chunks like the microphone does, plus a second of silence.
    for chunk in samples.chunks(1600).chain(std::iter::once(&[0i16; 16000][..])) {
        if let Some(h) = rec.accept(chunk) {
            out.push(format!("{} ({:.2})", h.text, h.confidence));
        }
    }
    if let Some(h) = rec.finish() {
        out.push(format!("{} ({:.2})", h.text, h.confidence));
    }
    out
}

#[test]
fn hears_only_the_command_phrases() {
    let Some((vosk, dir)) = setup() else {
        eprintln!("skipped: set ROGUE_VOSK_LIB and ROGUE_VOSK_MODEL");
        return;
    };
    let model = vosk.model(&dir).expect("model loads");
    assert!(model.knows("rogue") && model.knows("death") && model.knows("counter"));
    assert!(!model.knows("xqzzyplk"));
    let phrases: Vec<String> = ["rogue death counter add one", "rogue death counter add two", "rogue death counter add three", "rogue be right back"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut rec = model.recognizer(16000.0, &phrases).unwrap();
    let a = hear(&mut rec, "add-one.wav");
    eprintln!("add-one: {a:?}");
    assert!(a.iter().any(|t| t.starts_with("rogue death counter add one ")), "{a:?}");
    let c = hear(&mut rec, "add-three.wav");
    eprintln!("add-three: {c:?}");
    assert!(c.iter().any(|t| t.starts_with("rogue death counter add three ")), "{c:?}");
    let b = hear(&mut rec, "brb.wav");
    eprintln!("brb: {b:?}");
    assert!(b.iter().any(|t| t.starts_with("rogue be right back ")), "{b:?}");
    // Other speech never becomes a command.
    let x = hear(&mut rec, "chatter.wav");
    eprintln!("chatter: {x:?}");
    assert!(x.iter().all(|t| !t.contains("rogue death") && !t.contains("be right back")), "{x:?}");
    // Mic sample rates other than 16 kHz work (Vosk resamples).
    let mut rec48 = model.recognizer(48000.0, &phrases).unwrap();
    let bytes = std::fs::read(format!("{}/tests/fixtures/add-one.wav", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let (_, s16) = read_wav(&bytes).unwrap();
    let s48: Vec<i16> = s16.iter().flat_map(|&s| [s, s, s]).collect();
    let mut got = Vec::new();
    for chunk in s48.chunks(4800) {
        got.extend(rec48.accept(chunk).map(|h| h.text));
    }
    got.extend(rec48.finish().map(|h| h.text));
    assert!(got.iter().any(|t| t == "rogue death counter add one"), "48 kHz: {got:?}");
}

/// The app's own grammar (every number 0–100 the model knows) heard by the
/// real recognizer: compound numbers come through as their value.
#[test]
fn hears_compound_numbers_through_the_app_grammar() {
    use rogue_studio_core::voice::{VoiceCommand, build_grammar, language};
    let Some((vosk, dir)) = setup() else {
        eprintln!("skipped: set ROGUE_VOSK_LIB and ROGUE_VOSK_MODEL");
        return;
    };
    let model = vosk.model(&dir).expect("model loads");
    let en = language("en-us").unwrap();
    let known: Vec<u32> = {
        let mut v: Vec<u32> = (en.numbers)().into_iter().filter(|(t, _)| t.split(' ').all(|w| model.knows(w))).map(|(_, n)| n).collect();
        v.sort();
        v.dedup();
        v
    };
    assert_eq!(known, (0..=100).collect::<Vec<_>>(), "the English model can say every number");
    let cmds = [VoiceCommand { workflow_id: "deaths".into(), workflow_name: "Deaths".into(), phrases: vec!["death counter add {number}".into()] }];
    let g = build_grammar(en, Some("rogue"), &cmds, &|w| model.knows(w));
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    let mut rec = model.recognizer(16000.0, &g.phrases).unwrap();
    for (file, n) in [("add-twenty-three.wav", 23), ("add-ninety-nine.wav", 99), ("add-three.wav", 3)] {
        let heard = hear(&mut rec, file);
        eprintln!("{file}: {heard:?}");
        let text = heard.iter().find_map(|t| t.rsplit_once(" (").map(|(t, _)| t.to_string())).unwrap_or_default();
        let words: Vec<(String, f32)> = text.split(' ').map(|w| (w.to_string(), 1.0)).collect();
        let m = g.find(&words, 0.5);
        assert_eq!(m.first().and_then(|m| m.number), Some(n), "{file}: heard {heard:?}");
    }
}

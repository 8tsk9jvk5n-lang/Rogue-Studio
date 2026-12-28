use super::*;

fn en() -> &'static VoiceLanguage {
    language("en-us").unwrap()
}

fn cmd(id: &str, phrases: &[&str]) -> VoiceCommand {
    VoiceCommand { workflow_id: id.into(), workflow_name: id.into(), phrases: phrases.iter().map(|s| s.to_string()).collect() }
}

fn words(s: &str) -> Vec<(String, f32)> {
    s.split(' ').map(|w| (w.to_string(), 1.0)).collect()
}

const VOCAB: &[&str] = &["rogue", "death", "counter", "add", "one", "two", "three", "be", "right", "back", "start", "recording", "a", "hundred", "twenty", "studio"];

fn knows(w: &str) -> bool {
    VOCAB.contains(&w)
}

#[test]
fn normalizes_phrases() {
    assert_eq!(normalize("  Death counter, ADD {number}! "), "death counter add {number}");
    assert_eq!(normalize("add{number}"), "add {number}");
    assert_eq!(normalize("¡Contador de muertes, suma dos!"), "contador de muertes suma dos");
    assert_eq!(normalize("it's dix-sept"), "it's dix-sept");
    assert_eq!(normalize("- - ..."), "");
}

#[test]
fn validates_phrases() {
    assert!(validate_phrase("death counter add {number}").is_ok());
    assert!(validate_phrase("").is_err());
    assert!(validate_phrase("{number}").is_err());
    assert!(validate_phrase("add {number} and {number}").is_err());
    assert!(validate_phrase("add 2").unwrap_err().to_string().contains("words"));
    assert!(validate_phrase("one two three four five six seven eight nine ten eleven").is_err());
    assert!(validate_phrases(&[]).is_err());
    assert!(validate_phrases(&vec!["a b".to_string(); 9]).is_err());
}

#[test]
fn settings_validate() {
    let mut s = VoiceSettings::default();
    assert!(s.validate().is_ok());
    assert_eq!(s.wake().as_deref(), Some("rogue"));
    s.wake_word = "  ".into();
    assert!(s.validate().is_err());
    s.mode = ListenMode::PushToTalk;
    assert!(s.validate().is_ok(), "wake word not needed for push-to-talk");
    assert_eq!(s.wake(), None);
    s.language = "xx".into();
    assert!(s.validate().is_err());
    s.language = "es".into();
    s.min_confidence = 1.5;
    assert!(s.validate().is_err());
}

#[test]
fn every_language_is_pinned() {
    for l in LANGUAGES {
        assert_eq!(l.sha256.len(), 64, "{} has a SHA-256", l.code);
        assert!(l.size_bytes > 10_000_000, "{} has a size", l.code);
        assert!(l.url.ends_with(&format!("{}.zip", l.model)));
        let nums = (l.numbers)();
        assert!(nums.iter().any(|(_, n)| *n == 1) && nums.iter().any(|(_, n)| *n == 20));
        assert!(!normalize(l.default_wake_word).is_empty());
    }
}

#[test]
fn builds_grammar_with_wake_word_and_numbers() {
    let g = build_grammar(en(), Some("Rogue"), &[cmd("deaths", &["death counter add {number}"]), cmd("brb", &["be right back"])], &knows);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert!(g.phrases.contains(&"rogue death counter add one".to_string()));
    assert!(g.phrases.contains(&"rogue death counter add a hundred".to_string()));
    assert!(g.phrases.contains(&"rogue be right back".to_string()));
    // Number words the model doesn't know are left out ("four" isn't in VOCAB).
    assert!(!g.phrases.iter().any(|p| p.ends_with(" four")));
    let m = g.find(&words("rogue death counter add three"), 0.6);
    assert_eq!(m.len(), 1);
    assert_eq!((m[0].workflow_id.as_str(), m[0].number, m[0].phrase.as_str()), ("deaths", Some(3), "death counter add {number}"));
    let m = g.find(&words("rogue death counter add a hundred"), 0.6);
    assert_eq!(m[0].number, Some(100));
}

#[test]
fn only_whole_phrases_match() {
    let g = build_grammar(en(), Some("rogue"), &[cmd("deaths", &["death counter add {number}"]), cmd("brb", &["be right back"])], &knows);
    // What the recognizer returns for other speech.
    assert!(g.find(&words("[unk] one [unk]"), 0.6).is_empty());
    assert!(g.find(&words("death counter add one"), 0.6).is_empty(), "wake word required");
    assert!(g.find(&words("rogue [unk] be right back"), 0.6).is_empty());
    // Two commands in one breath, with noise around them.
    let m = g.find(&words("[unk] rogue death counter add one rogue be right back [unk]"), 0.6);
    assert_eq!(m.iter().map(|m| m.workflow_id.as_str()).collect::<Vec<_>>(), ["deaths", "brb"]);
}

#[test]
fn low_confidence_is_ignored() {
    let g = build_grammar(en(), Some("rogue"), &[cmd("brb", &["be right back"])], &knows);
    let mut w = words("rogue be right back");
    w[2].1 = 0.4;
    assert!(g.find(&w, 0.6).is_empty());
    assert_eq!(g.find(&w, 0.3).len(), 1);
}

#[test]
fn reports_problems() {
    let g = build_grammar(en(), Some("rogue"), &[cmd("x", &["death counter explode", "add 2"])], &knows);
    assert_eq!(g.problems.len(), 2);
    assert!(g.problems[0].message.contains("\"explode\""), "{}", g.problems[0].message);
    assert!(g.phrases.is_empty());
    // Unknown wake word: nothing can be heard.
    let g = build_grammar(en(), Some("zorblax"), &[cmd("brb", &["be right back"])], &knows);
    assert!(g.phrases.is_empty() && g.problems[0].message.contains("wake word"));
    // Without a wake word, one-word phrases are refused.
    let g = build_grammar(en(), None, &[cmd("a", &["back"]), cmd("b", &["start recording"])], &knows);
    assert_eq!(g.phrases, ["start recording"]);
    assert!(g.problems[0].message.contains("two words"));
}

#[test]
fn shared_phrases_run_every_workflow() {
    let g = build_grammar(en(), Some("rogue"), &[cmd("a", &["be right back"]), cmd("b", &["Be right back!"])], &knows);
    assert_eq!(g.phrases.len(), 1);
    assert_eq!(g.find(&words("rogue be right back"), 0.5).len(), 2);
}

#[test]
fn every_language_says_every_number_to_a_hundred_one_way() {
    for l in LANGUAGES {
        let nums = (l.numbers)();
        for n in 0..=100 {
            assert!(nums.iter().any(|(_, m)| *m == n), "{} has no word for {n}", l.code);
        }
        let mut seen = std::collections::HashMap::new();
        for (text, n) in &nums {
            assert_eq!(text, &normalize(text), "{}: {text:?} isn't in the normalised form", l.code);
            if let Some(other) = seen.insert(text.clone(), *n) {
                assert_eq!(other, *n, "{}: {text:?} means two numbers", l.code);
            }
        }
    }
}

#[test]
fn compound_numbers_are_understood() {
    let cases: &[(&str, &[(&str, u32)])] = &[
        ("en-us", &[("twenty three", 23), ("ninety nine", 99), ("one hundred", 100), ("seventeen", 17)]),
        ("es", &[("treinta y uno", 31), ("veintitrés", 23), ("noventa y nueve", 99), ("cien", 100)]),
        ("fr", &[("vingt et un", 21), ("quatre-vingt-dix-sept", 97), ("quatre vingt dix sept", 97), ("soixante et onze", 71), ("septante-deux", 72), ("nonante", 90)]),
        ("de", &[("dreiundzwanzig", 23), ("einundzwanzig", 21), ("neunundneunzig", 99)]),
        ("nl", &[("drieëntwintig", 23), ("eenentwintig", 21), ("vierenveertig", 44)]),
        ("it", &[("ventuno", 21), ("ventitré", 23), ("trentotto", 38), ("novantanove", 99)]),
        ("pt", &[("vinte e três", 23), ("trinta e um", 31), ("cem", 100)]),
    ];
    for (code, expected) in cases {
        let nums = (language(code).unwrap().numbers)();
        for (text, n) in *expected {
            assert!(nums.iter().any(|(t, m)| t == text && m == n), "{code}: {text:?} should be {n}");
        }
    }
}

#[test]
fn grammar_matches_a_compound_number() {
    let knows_all = |_: &str| true;
    let g = build_grammar(en(), Some("rogue"), &[cmd("deaths", &["death counter add {number}"])], &knows_all);
    let heard: Vec<(String, f32)> = "rogue death counter add twenty three".split(' ').map(|w| (w.to_string(), 1.0)).collect();
    let m = g.find(&heard, 0.5);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].number, Some(23));
    assert!(g.phrases.len() > 100 && g.phrases.len() < MAX_GRAMMAR);
}

#[test]
fn a_word_heard_twice_counts_once_unless_the_phrase_repeats_it() {
    let knows_all = |_: &str| true;
    let g = build_grammar(en(), Some("rogue"), &[cmd("deaths", &["death counter add {number}"]), cmd("bye", &["bye bye chat"])], &knows_all);
    let heard = |s: &str, low: &str| -> Vec<(String, f32)> {
        let mut seen_low = false;
        s.split(' ')
            .map(|w| {
                let c = if w == low && !seen_low {
                    seen_low = true;
                    0.3
                } else {
                    0.9
                };
                (w.to_string(), c)
            })
            .collect()
    };
    let m = g.find(&heard("rogue death counter add add twenty three", "add"), 0.6);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].number, Some(23));
    assert!((m[0].confidence - 0.9).abs() < 1e-6, "the surer copy counts");
    let m = g.find(&heard("rogue bye bye chat", ""), 0.6);
    assert_eq!(m.len(), 1, "a phrase that says a word twice still matches");
}

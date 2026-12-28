//! Voice commands: settings, the language catalogue, phrases with a spoken
//! number, and turning what the recognizer heard into workflow runs.
//!
//! Recognition itself (microphone, Vosk) lives in `rogue-studio-voice`;
//! this module is pure so it can be tested without audio.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

/// Slot in a phrase for a spoken number ("add {number}").
pub const NUMBER_SLOT: &str = "{number}";
pub const MAX_PHRASES_PER_TRIGGER: usize = 8;
pub const MAX_WORDS_PER_PHRASE: usize = 10;
/// Upper bound on phrases given to the recognizer (after expanding numbers).
pub const MAX_GRAMMAR: usize = 10_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ListenMode {
    /// Commands start with the wake word ("rogue, start recording").
    #[default]
    WakeWord,
    /// Listens only while the push-to-talk key is held.
    PushToTalk,
    /// Every command phrase works on its own (at least two words).
    Always,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct VoiceSettings {
    pub enabled: bool,
    /// Language code from [`LANGUAGES`].
    pub language: String,
    pub mode: ListenMode,
    pub wake_word: String,
    /// Key held to talk (Tauri accelerator), for [`ListenMode::PushToTalk`].
    pub push_to_talk: String,
    /// Microphone id; `None` = the system default.
    pub device: Option<String>,
    /// Words heard with less confidence than this are ignored (0–1).
    pub min_confidence: f32,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        VoiceSettings {
            enabled: false,
            language: "en-us".into(),
            mode: ListenMode::WakeWord,
            wake_word: "rogue".into(),
            push_to_talk: "F9".into(),
            device: None,
            min_confidence: 0.6,
        }
    }
}

impl VoiceSettings {
    pub fn validate(&self) -> CoreResult<()> {
        if language(&self.language).is_none() {
            return Err(CoreError::validation("Choose a voice language."));
        }
        if self.mode == ListenMode::WakeWord {
            let w = normalize(&self.wake_word);
            if w.is_empty() {
                return Err(CoreError::validation("Enter a wake word."));
            }
            if w.split(' ').count() > 3 || w.contains(NUMBER_SLOT) {
                return Err(CoreError::validation("The wake word can be up to three words."));
            }
        }
        if self.mode == ListenMode::PushToTalk && self.push_to_talk.trim().is_empty() {
            return Err(CoreError::validation("Choose a push-to-talk key."));
        }
        if !(0.0..=1.0).contains(&self.min_confidence) || self.min_confidence.is_nan() {
            return Err(CoreError::validation("Confidence must be between 0 and 1."));
        }
        Ok(())
    }

    /// The wake word as the recognizer hears it, when the mode uses one.
    pub fn wake(&self) -> Option<String> {
        (self.mode == ListenMode::WakeWord).then(|| normalize(&self.wake_word)).filter(|w| !w.is_empty())
    }
}

// ------------------------------------------------------------------ languages

/// A downloadable recognition model (Vosk "small" models, about 40 MB).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceLanguage {
    pub code: &'static str,
    pub name: &'static str,
    /// Folder name inside the zip, also the folder it is installed to.
    pub model: &'static str,
    pub url: &'static str,
    pub size_bytes: u64,
    pub sha256: &'static str,
    pub default_wake_word: &'static str,
    /// Spoken numbers 0–100 (all spellings).
    #[serde(skip)]
    pub numbers: fn() -> Vec<(String, u32)>,
}

// ------------------------------------------------------------------ numbers
//
// Numbers 0–100 as people say them, in every spelling the language uses
// (with and without hyphens, regional forms). Forms the model's vocabulary
// doesn't contain are dropped when the grammar is built, so listing extra
// spellings is safe.

type Numbers = Vec<(String, u32)>;

fn push(out: &mut Numbers, text: impl Into<String>, n: u32) {
    let text = text.into();
    if !out.iter().any(|(t, m)| *t == text && *m == n) {
        out.push((text, n));
    }
}

/// Words for 0–19 (several per number allowed) and for 20, 30 … 90.
struct Base {
    small: &'static [(&'static str, u32)],
    tens: [&'static str; 8],
}

impl Base {
    fn small(&self, n: u32) -> impl Iterator<Item = &'static str> + '_ {
        self.small.iter().filter(move |(_, m)| *m == n).map(|(w, _)| *w)
    }
}

/// Languages that join tens and units with a word or nothing:
/// "twenty three", "treinta y uno", "vinte e três".
fn joined(base: &Base, joiner: &str, out: &mut Numbers) {
    for &(w, n) in base.small {
        push(out, w, n);
    }
    for (i, tens) in base.tens.iter().enumerate() {
        let t = 20 + 10 * i as u32;
        push(out, *tens, t);
        for u in 1..=9 {
            for unit in base.small(u) {
                push(out, format!("{tens} {joiner}{unit}"), t + u);
                if joiner.is_empty() {
                    push(out, format!("{tens}-{unit}"), t + u);
                }
            }
        }
    }
}

fn en() -> Numbers {
    const B: Base = Base {
        small: &[
            ("zero", 0), ("one", 1), ("two", 2), ("three", 3), ("four", 4), ("five", 5), ("six", 6), ("seven", 7), ("eight", 8), ("nine", 9),
            ("ten", 10), ("eleven", 11), ("twelve", 12), ("thirteen", 13), ("fourteen", 14), ("fifteen", 15), ("sixteen", 16),
            ("seventeen", 17), ("eighteen", 18), ("nineteen", 19),
        ],
        tens: ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"],
    };
    let mut out = Vec::new();
    joined(&B, "", &mut out);
    for w in ["a hundred", "one hundred", "hundred"] {
        push(&mut out, w, 100);
    }
    out
}

fn es() -> Numbers {
    const B: Base = Base {
        small: &[
            ("cero", 0), ("uno", 1), ("una", 1), ("un", 1), ("dos", 2), ("tres", 3), ("cuatro", 4), ("cinco", 5), ("seis", 6), ("siete", 7),
            ("ocho", 8), ("nueve", 9), ("diez", 10), ("once", 11), ("doce", 12), ("trece", 13), ("catorce", 14), ("quince", 15),
            ("dieciséis", 16), ("diecisiete", 17), ("dieciocho", 18), ("diecinueve", 19),
        ],
        tens: ["veinte", "treinta", "cuarenta", "cincuenta", "sesenta", "setenta", "ochenta", "noventa"],
    };
    let mut out = Vec::new();
    joined(&B, "y ", &mut out);
    // 21–29 are one word.
    out.retain(|(t, n)| !(21..=29).contains(n) || !t.starts_with("veinte "));
    for (w, n) in [
        ("veintiuno", 21), ("veintiún", 21), ("veintiuna", 21), ("veintidós", 22), ("veintitrés", 23), ("veinticuatro", 24),
        ("veinticinco", 25), ("veintiséis", 26), ("veintisiete", 27), ("veintiocho", 28), ("veintinueve", 29),
    ] {
        push(&mut out, w, n);
    }
    push(&mut out, "cien", 100);
    out
}

fn fr() -> Numbers {
    const UNITS: [&str; 10] = ["zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf"];
    const TEENS: [&str; 10] = ["dix", "onze", "douze", "treize", "quatorze", "quinze", "seize", "dix-sept", "dix-huit", "dix-neuf"];
    let mut out = Vec::new();
    // Each compound in its hyphenated and spaced spelling.
    let both = |out: &mut Numbers, hyphenated: String, n: u32| {
        push(out, hyphenated.replace('-', " "), n);
        push(out, hyphenated, n);
    };
    for (n, w) in UNITS.iter().enumerate() {
        push(&mut out, *w, n as u32);
    }
    push(&mut out, "une", 1);
    for (i, w) in TEENS.iter().enumerate() {
        both(&mut out, w.to_string(), 10 + i as u32);
    }
    // 20–69, and Belgian/Swiss 70 (septante) and 90 (nonante).
    for (tens, t) in [("vingt", 20), ("trente", 30), ("quarante", 40), ("cinquante", 50), ("soixante", 60), ("septante", 70), ("nonante", 90)] {
        push(&mut out, tens, t);
        both(&mut out, format!("{tens} et un"), t + 1);
        both(&mut out, format!("{tens} et une"), t + 1);
        for (u, unit) in UNITS.iter().enumerate().skip(2) {
            both(&mut out, format!("{tens}-{unit}"), t + u as u32);
        }
    }
    // 70–79 in France: soixante-dix, soixante et onze, soixante-douze …
    both(&mut out, "soixante-dix".into(), 70);
    both(&mut out, "soixante et onze".into(), 71);
    for (i, teen) in TEENS.iter().enumerate().skip(2) {
        both(&mut out, format!("soixante-{teen}"), 70 + i as u32);
    }
    // 80–99: quatre-vingts, quatre-vingt-un … quatre-vingt-dix-neuf.
    both(&mut out, "quatre-vingts".into(), 80);
    both(&mut out, "quatre-vingt".into(), 80);
    for (u, unit) in UNITS.iter().enumerate().skip(1) {
        both(&mut out, format!("quatre-vingt-{unit}"), 80 + u as u32);
    }
    for (i, teen) in TEENS.iter().enumerate() {
        both(&mut out, format!("quatre-vingt-{teen}"), 90 + i as u32);
    }
    push(&mut out, "cent", 100);
    out
}

fn de() -> Numbers {
    const SMALL: [&str; 20] = [
        "null", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf", "dreizehn", "vierzehn",
        "fünfzehn", "sechzehn", "siebzehn", "achtzehn", "neunzehn",
    ];
    const TENS: [&str; 8] = ["zwanzig", "dreißig", "vierzig", "fünfzig", "sechzig", "siebzig", "achtzig", "neunzig"];
    let mut out = Vec::new();
    for (n, w) in SMALL.iter().enumerate() {
        push(&mut out, *w, n as u32);
    }
    push(&mut out, "ein", 1);
    push(&mut out, "eine", 1);
    for (i, tens) in TENS.iter().enumerate() {
        let t = 20 + 10 * i as u32;
        push(&mut out, *tens, t);
        for u in 1..=9u32 {
            let unit = if u == 1 { "ein" } else { SMALL[u as usize] };
            push(&mut out, format!("{unit}und{tens}"), t + u);
            push(&mut out, format!("{unit} und {tens}"), t + u);
        }
    }
    push(&mut out, "hundert", 100);
    push(&mut out, "einhundert", 100);
    out
}

fn nl() -> Numbers {
    const SMALL: [&str; 20] = [
        "nul", "een", "twee", "drie", "vier", "vijf", "zes", "zeven", "acht", "negen", "tien", "elf", "twaalf", "dertien", "veertien",
        "vijftien", "zestien", "zeventien", "achttien", "negentien",
    ];
    const TENS: [&str; 8] = ["twintig", "dertig", "veertig", "vijftig", "zestig", "zeventig", "tachtig", "negentig"];
    let mut out = Vec::new();
    for (n, w) in SMALL.iter().enumerate() {
        push(&mut out, *w, n as u32);
    }
    push(&mut out, "één", 1);
    for (i, tens) in TENS.iter().enumerate() {
        let t = 20 + 10 * i as u32;
        push(&mut out, *tens, t);
        for u in 1..=9u32 {
            let unit = SMALL[u as usize];
            // "tweeëntwintig", "eenentwintig"; also the plain "en" spelling.
            if unit.ends_with('e') {
                push(&mut out, format!("{unit}ën{tens}"), t + u);
            }
            push(&mut out, format!("{unit}en{tens}"), t + u);
            push(&mut out, format!("{unit} en {tens}"), t + u);
        }
    }
    push(&mut out, "honderd", 100);
    push(&mut out, "eenhonderd", 100);
    out
}

fn it() -> Numbers {
    const SMALL: [&str; 20] = [
        "zero", "uno", "due", "tre", "quattro", "cinque", "sei", "sette", "otto", "nove", "dieci", "undici", "dodici", "tredici",
        "quattordici", "quindici", "sedici", "diciassette", "diciotto", "diciannove",
    ];
    const TENS: [&str; 8] = ["venti", "trenta", "quaranta", "cinquanta", "sessanta", "settanta", "ottanta", "novanta"];
    let mut out = Vec::new();
    for (n, w) in SMALL.iter().enumerate() {
        push(&mut out, *w, n as u32);
    }
    push(&mut out, "una", 1);
    for (i, tens) in TENS.iter().enumerate() {
        let t = 20 + 10 * i as u32;
        push(&mut out, *tens, t);
        for u in 1..=9u32 {
            let unit = SMALL[u as usize];
            // "ventuno", "ventotto": the tens lose their last vowel.
            let stem = if u == 1 || u == 8 { &tens[..tens.len() - 1] } else { tens };
            if u == 3 {
                push(&mut out, format!("{stem}tré"), t + u);
            }
            push(&mut out, format!("{stem}{unit}"), t + u);
            push(&mut out, format!("{tens} {unit}"), t + u);
        }
    }
    push(&mut out, "cento", 100);
    out
}

fn pt() -> Numbers {
    const B: Base = Base {
        small: &[
            ("zero", 0), ("um", 1), ("uma", 1), ("dois", 2), ("duas", 2), ("três", 3), ("quatro", 4), ("cinco", 5), ("seis", 6), ("sete", 7),
            ("oito", 8), ("nove", 9), ("dez", 10), ("onze", 11), ("doze", 12), ("treze", 13), ("catorze", 14), ("quatorze", 14),
            ("quinze", 15), ("dezesseis", 16), ("dezasseis", 16), ("dezessete", 17), ("dezassete", 17), ("dezoito", 18),
            ("dezenove", 19), ("dezanove", 19),
        ],
        tens: ["vinte", "trinta", "quarenta", "cinquenta", "sessenta", "setenta", "oitenta", "noventa"],
    };
    let mut out = Vec::new();
    joined(&B, "e ", &mut out);
    push(&mut out, "cem", 100);
    out
}

macro_rules! lang {
    ($code:literal, $name:literal, $model:literal, $size:literal, $sha:literal, $wake:literal, $nums:expr) => {
        VoiceLanguage {
            code: $code,
            name: $name,
            model: $model,
            url: concat!("https://alphacephei.com/vosk/models/", $model, ".zip"),
            size_bytes: $size,
            sha256: $sha,
            default_wake_word: $wake,
            numbers: $nums,
        }
    };
}

/// Languages with a pinned model (Vosk small models, Apache-2.0).
pub static LANGUAGES: &[VoiceLanguage] = &[
    lang!("en-us", "English", "vosk-model-small-en-us-0.15", 41205931, "30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498", "rogue", en),
    lang!("es", "Español", "vosk-model-small-es-0.42", 39817833, "09b239888f633ef2f0b4e09736e3d9936acfd810bc65d53fad45261762c6511f", "estudio", es),
    lang!("fr", "Français", "vosk-model-small-fr-0.22", 42233323, "cabf6180e177eb9b3a9a9d43a437bd5e549f3a7d09525e5d69a3fed787be12ad", "studio", fr),
    lang!("de", "Deutsch", "vosk-model-small-de-0.15", 46499967, "b7e53c90b1f0a38456f4cd62b366ecd58803cd97cd42b06438e2c131713d5e43", "studio", de),
    lang!("nl", "Nederlands", "vosk-model-small-nl-0.22", 40441176, "039811c3b829de64e4f123a9f684a53784005b212a346ac0b899dc7efce2ed0a", "studio", nl),
    lang!("it", "Italiano", "vosk-model-small-it-0.22", 49665141, "9ec65e75861d1c6c2e457cccd932705340dcdf233f5b239f00733b4de0bf3267", "studio", it),
    lang!("pt", "Português", "vosk-model-small-pt-0.3", 32453112, "6e1ce909032e1afa7a88e68a3d628ecafff302bdf195befab308826c395e93b7", "estúdio", pt),
];

pub fn language(code: &str) -> Option<&'static VoiceLanguage> {
    LANGUAGES.iter().find(|l| l.code == code)
}

// ------------------------------------------------------------------ phrases

/// Lower case, punctuation removed, single spaces; `{number}` is kept.
/// Letters with accents stay (the models use them).
pub fn normalize(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::with_capacity(lower.len());
    let mut rest = lower.as_str();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix(NUMBER_SLOT) {
            out.push(' ');
            out.push_str(NUMBER_SLOT);
            out.push(' ');
            rest = r;
            continue;
        }
        let c = rest.chars().next().expect("non-empty");
        rest = &rest[c.len_utf8()..];
        if c.is_alphanumeric() || c == '\'' || c == '-' {
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace().map(|w| w.trim_matches(|c| c == '-' || c == '\'')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Checks one phrase as typed in a Voice command trigger.
pub fn validate_phrase(raw: &str) -> CoreResult<String> {
    let p = normalize(raw);
    if p.is_empty() {
        return Err(CoreError::validation("A voice phrase can't be empty."));
    }
    let words: Vec<&str> = p.split(' ').collect();
    if words.len() > MAX_WORDS_PER_PHRASE {
        return Err(CoreError::validation(format!("Keep voice phrases to {MAX_WORDS_PER_PHRASE} words or fewer.")));
    }
    if words.iter().filter(|w| **w == NUMBER_SLOT).count() > 1 {
        return Err(CoreError::validation("A phrase can have one {number}."));
    }
    if words.iter().any(|w| w.chars().any(|c| c.is_ascii_digit())) {
        return Err(CoreError::validation("Write numbers as words (\"two\"), or use {number} for any number."));
    }
    if words.iter().all(|w| *w == NUMBER_SLOT) {
        return Err(CoreError::validation("A phrase needs words, not only {number}."));
    }
    Ok(p)
}

pub fn validate_phrases(phrases: &[String]) -> CoreResult<Vec<String>> {
    if phrases.is_empty() {
        return Err(CoreError::validation("Add at least one phrase to say."));
    }
    if phrases.len() > MAX_PHRASES_PER_TRIGGER {
        return Err(CoreError::validation(format!("Up to {MAX_PHRASES_PER_TRIGGER} phrases per voice command.")));
    }
    phrases.iter().map(|p| validate_phrase(p)).collect()
}

// ------------------------------------------------------------------ grammar

/// One workflow's voice phrases.
#[derive(Debug, Clone)]
pub struct VoiceCommand {
    pub workflow_id: String,
    pub workflow_name: String,
    pub phrases: Vec<String>,
}

/// A phrase that can't be listened for, and why.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PhraseProblem {
    pub workflow_id: String,
    pub phrase: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Target {
    workflow_id: String,
    number: Option<u32>,
    /// The phrase as written (with {number}), for the log.
    phrase: String,
}

/// What the recognizer listens for, and what each phrase runs.
#[derive(Debug, Clone, Default)]
pub struct Grammar {
    /// Full phrases for the recognizer (wake word included).
    pub phrases: Vec<String>,
    targets: HashMap<String, Vec<Target>>,
    longest: usize,
    pub problems: Vec<PhraseProblem>,
}

/// A command found in what was heard.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceMatch {
    pub workflow_id: String,
    pub phrase: String,
    pub heard: String,
    pub number: Option<u32>,
    pub confidence: f32,
}

/// Builds the recognizer's phrase list. `knows` says whether the model has
/// a word; phrases with unknown words are left out and reported.
pub fn build_grammar(lang: &VoiceLanguage, wake: Option<&str>, commands: &[VoiceCommand], knows: &dyn Fn(&str) -> bool) -> Grammar {
    let mut g = Grammar::default();
    let wake = wake.map(normalize).filter(|w| !w.is_empty());
    let unknown = |text: &str| -> Vec<String> { text.split(' ').filter(|w| *w != NUMBER_SLOT && !knows(w)).map(str::to_string).collect() };
    if let Some(w) = &wake {
        let missing = unknown(w);
        if !missing.is_empty() {
            g.problems.push(PhraseProblem {
                workflow_id: String::new(),
                phrase: w.clone(),
                message: format!("The {} model doesn't know the wake word \"{}\". Choose another wake word.", lang.name, missing.join("\", \"")),
            });
            return g;
        }
    }
    let numbers: Vec<(String, u32)> = (lang.numbers)().into_iter().filter(|(words, _)| words.split(' ').all(knows)).collect();
    for cmd in commands {
        for raw in &cmd.phrases {
            let problem = |message: String| PhraseProblem { workflow_id: cmd.workflow_id.clone(), phrase: raw.clone(), message };
            let phrase = match validate_phrase(raw) {
                Ok(p) => p,
                Err(e) => {
                    g.problems.push(problem(e.to_string()));
                    continue;
                }
            };
            let missing = unknown(&phrase);
            if !missing.is_empty() {
                g.problems.push(problem(format!(
                    "The {} model doesn't know \"{}\". Try a different word{}.",
                    lang.name,
                    missing.join("\", \""),
                    if missing.len() > 1 { "s" } else { "" }
                )));
                continue;
            }
            if wake.is_none() && phrase.split(' ').count() < 2 {
                g.problems.push(problem("Without a wake word, use at least two words so it isn't triggered by accident.".into()));
                continue;
            }
            let variants: Vec<(String, Option<u32>)> = if phrase.contains(NUMBER_SLOT) {
                numbers.iter().map(|(w, n)| (phrase.replace(NUMBER_SLOT, w), Some(*n))).collect()
            } else {
                vec![(phrase.clone(), None)]
            };
            for (text, number) in variants {
                let full = match &wake {
                    Some(w) => format!("{w} {text}"),
                    None => text,
                };
                let entry = g.targets.entry(full.clone()).or_default();
                if entry.is_empty() {
                    if g.phrases.len() >= MAX_GRAMMAR {
                        g.targets.remove(&full);
                        g.problems.push(problem("Too many voice phrases; this one was left out.".into()));
                        break;
                    }
                    g.longest = g.longest.max(full.split(' ').count());
                    g.phrases.push(full.clone());
                }
                let entry = g.targets.entry(full).or_default();
                if !entry.iter().any(|t| t.workflow_id == cmd.workflow_id) {
                    entry.push(Target { workflow_id: cmd.workflow_id.clone(), number, phrase: phrase.clone() });
                }
            }
        }
    }
    g
}

impl Grammar {
    pub fn is_empty(&self) -> bool {
        self.phrases.is_empty()
    }

    /// The recognizer sometimes hears one word twice when it's run into the
    /// next ("add add twenty three"). A word repeated straight after itself
    /// counts once, keeping the surer of the two, unless a phrase really says
    /// it twice.
    fn collapse_repeats(&self, words: &[(String, f32)]) -> Vec<(String, f32)> {
        let mut out: Vec<(String, f32)> = Vec::with_capacity(words.len());
        for (w, c) in words {
            if let Some((last, lc)) = out.last_mut()
                && last == w
                && w != "[unk]"
                && !self.phrases.iter().any(|p| p.contains(&format!("{w} {w}")))
            {
                *lc = lc.max(*c);
                continue;
            }
            out.push((w.clone(), *c));
        }
        out
    }

    /// Finds the commands in what was heard. The recognizer can return
    /// several phrases in one breath and "[unk]" for other speech; only whole
    /// phrases count, and each word must reach `min_confidence`.
    pub fn find(&self, words: &[(String, f32)], min_confidence: f32) -> Vec<VoiceMatch> {
        let collapsed = self.collapse_repeats(words);
        let words = &collapsed[..];
        let mut out = Vec::new();
        let mut i = 0;
        while i < words.len() {
            let mut found = None;
            let max = self.longest.min(words.len() - i);
            for len in (1..=max).rev() {
                let slice = &words[i..i + len];
                if slice.iter().any(|(w, _)| w == "[unk]") {
                    continue;
                }
                let text = slice.iter().map(|(w, _)| w.as_str()).collect::<Vec<_>>().join(" ");
                if let Some(targets) = self.targets.get(&text) {
                    found = Some((len, text, targets, slice.iter().map(|(_, c)| *c).fold(1.0f32, f32::min)));
                    break;
                }
            }
            match found {
                Some((len, text, targets, confidence)) => {
                    if confidence >= min_confidence {
                        for t in targets {
                            out.push(VoiceMatch { workflow_id: t.workflow_id.clone(), phrase: t.phrase.clone(), heard: text.clone(), number: t.number, confidence });
                        }
                    }
                    i += len;
                }
                None => i += 1,
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;

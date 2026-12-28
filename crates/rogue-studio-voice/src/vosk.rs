//! Vosk speech recognition, loaded at runtime (like libobs) so the app
//! starts and works without it. Vosk is Apache-2.0.
//!
//! Only grammar-limited recognition is used: the recognizer can only hear
//! the command phrases it is given, and everything else comes back as
//! `[unk]`. Ordinary speech is never turned into text.

use std::ffi::{CStr, CString, c_char, c_float, c_int, c_short, c_void};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

type ModelNew = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type ModelFree = unsafe extern "C" fn(*mut c_void);
type ModelFindWord = unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int;
type RecNewGrm = unsafe extern "C" fn(*mut c_void, c_float, *const c_char) -> *mut c_void;
type RecSetWords = unsafe extern "C" fn(*mut c_void, c_int);
type RecAccept = unsafe extern "C" fn(*mut c_void, *const c_short, c_int) -> c_int;
type RecResult = unsafe extern "C" fn(*mut c_void) -> *const c_char;
type RecFree = unsafe extern "C" fn(*mut c_void);
type RecReset = unsafe extern "C" fn(*mut c_void);
type SetLogLevel = unsafe extern "C" fn(c_int);

/// File name of the Vosk library on this system.
pub const LIBRARY_FILE: &str = if cfg!(windows) {
    "libvosk.dll"
} else if cfg!(target_os = "macos") {
    "libvosk.dylib"
} else {
    "libvosk.so"
};

struct Api {
    _lib: libloading::Library,
    model_new: ModelNew,
    model_free: ModelFree,
    model_find_word: ModelFindWord,
    rec_new_grm: RecNewGrm,
    rec_set_words: RecSetWords,
    rec_accept: RecAccept,
    rec_result: RecResult,
    rec_final: RecResult,
    rec_free: RecFree,
    rec_reset: RecReset,
}

/// The loaded Vosk library.
#[derive(Clone)]
pub struct Vosk {
    api: Arc<Api>,
}

impl std::fmt::Debug for Vosk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Vosk")
    }
}

impl Vosk {
    /// Loads Vosk from the first folder that has it. On Windows the folder
    /// is also searched for the library's own dependencies (MinGW runtime).
    pub fn load(dirs: &[PathBuf]) -> Result<Vosk, String> {
        let candidates: Vec<PathBuf> = dirs.iter().map(|d| d.join(LIBRARY_FILE)).filter(|p| p.is_file()).collect();
        let Some(path) = candidates.first() else {
            return Err(format!("{LIBRARY_FILE} was not found (looked in {}).", dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", ")));
        };
        Self::load_file(path)
    }

    pub fn load_file(path: &Path) -> Result<Vosk, String> {
        // SAFETY: loading a known library; its initialisers have no
        // preconditions. Symbols are checked below before use.
        let lib = unsafe { open(path) }.map_err(|e| format!("Could not load {}: {e}", path.display()))?;
        unsafe {
            macro_rules! sym {
                ($name:literal) => {
                    *lib.get(concat!($name, "\0").as_bytes()).map_err(|e| format!("{} is missing {}: {e}", path.display(), $name))?
                };
            }
            let set_log: SetLogLevel = sym!("vosk_set_log_level");
            set_log(-1); // Kaldi's progress lines on stderr aren't useful.
            let api = Api {
                model_new: sym!("vosk_model_new"),
                model_free: sym!("vosk_model_free"),
                model_find_word: sym!("vosk_model_find_word"),
                rec_new_grm: sym!("vosk_recognizer_new_grm"),
                rec_set_words: sym!("vosk_recognizer_set_words"),
                rec_accept: sym!("vosk_recognizer_accept_waveform_s"),
                rec_result: sym!("vosk_recognizer_result"),
                rec_final: sym!("vosk_recognizer_final_result"),
                rec_free: sym!("vosk_recognizer_free"),
                rec_reset: sym!("vosk_recognizer_reset"),
                _lib: lib,
            };
            Ok(Vosk { api: Arc::new(api) })
        }
    }

    /// Loads a model folder (the unpacked model zip).
    pub fn model(&self, dir: &Path) -> Result<Model, String> {
        if !dir.join("am").is_dir() && !dir.join("final.mdl").is_file() {
            return Err(format!("{} is not a Vosk model folder.", dir.display()));
        }
        let c = CString::new(dir.to_string_lossy().as_bytes()).map_err(|_| "Bad model path.".to_string())?;
        // SAFETY: valid C string; returns null on failure.
        let ptr = unsafe { (self.api.model_new)(c.as_ptr()) };
        if ptr.is_null() {
            return Err(format!("The voice model in {} could not be loaded.", dir.display()));
        }
        Ok(Model { inner: Arc::new(ModelInner { api: self.api.clone(), ptr }) })
    }
}

#[cfg(windows)]
unsafe fn open(path: &Path) -> Result<libloading::Library, libloading::Error> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, Library};
    // SAFETY: as in `load_file`.
    unsafe { Library::load_with_flags(path, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS).map(Into::into) }
}

#[cfg(not(windows))]
unsafe fn open(path: &Path) -> Result<libloading::Library, libloading::Error> {
    // SAFETY: as in `load_file`.
    unsafe { libloading::Library::new(path) }
}

struct ModelInner {
    api: Arc<Api>,
    ptr: *mut c_void,
}

// SAFETY: Vosk models are immutable after loading and documented as safe
// to share between recognizers on different threads.
unsafe impl Send for ModelInner {}
unsafe impl Sync for ModelInner {}

impl Drop for ModelInner {
    fn drop(&mut self) {
        // SAFETY: pointer from vosk_model_new; recognizers keep the model alive.
        unsafe { (self.api.model_free)(self.ptr) }
    }
}

/// A loaded model, shared by recognizers.
#[derive(Clone)]
pub struct Model {
    inner: Arc<ModelInner>,
}

impl std::fmt::Debug for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Model")
    }
}

impl Model {
    /// Whether the model knows the word (it can only recognise known words).
    pub fn knows(&self, word: &str) -> bool {
        let Ok(c) = CString::new(word) else { return false };
        // SAFETY: valid model and C string.
        unsafe { (self.inner.api.model_find_word)(self.inner.ptr, c.as_ptr()) >= 0 }
    }

    /// A recognizer that can only hear these phrases (plus "[unk]" for
    /// anything else).
    pub fn recognizer(&self, sample_rate: f32, phrases: &[String]) -> Result<Recognizer, String> {
        if phrases.is_empty() {
            return Err("No phrases to listen for.".into());
        }
        let mut list: Vec<&str> = phrases.iter().map(String::as_str).collect();
        list.push("[unk]");
        let grammar = serde_json::to_string(&list).map_err(|e| e.to_string())?;
        let c = CString::new(grammar).map_err(|_| "Bad phrase.".to_string())?;
        // SAFETY: valid model and grammar JSON; null on failure.
        let ptr = unsafe { (self.inner.api.rec_new_grm)(self.inner.ptr, sample_rate, c.as_ptr()) };
        if ptr.is_null() {
            return Err("The voice recognizer could not be created.".into());
        }
        // SAFETY: valid recognizer.
        unsafe { (self.inner.api.rec_set_words)(ptr, 1) };
        Ok(Recognizer { model: self.inner.clone(), ptr })
    }
}

/// What was heard in one utterance.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    /// The recognised words, "[unk]" for anything outside the phrases.
    pub text: String,
    /// Lowest word confidence (0–1), 0 when there are no words.
    pub confidence: f32,
    /// Each word with its confidence.
    pub words: Vec<(String, f32)>,
}

#[derive(Deserialize)]
struct RawWord {
    conf: f32,
    word: String,
}

#[derive(Deserialize)]
struct RawResult {
    #[serde(default)]
    text: String,
    #[serde(default)]
    result: Vec<RawWord>,
}

/// A grammar-limited recognizer for one audio stream.
pub struct Recognizer {
    model: Arc<ModelInner>,
    ptr: *mut c_void,
}

// SAFETY: a recognizer is used from one thread at a time (it is moved, not shared).
unsafe impl Send for Recognizer {}

impl Recognizer {
    /// Feeds mono 16-bit audio. Returns an utterance when the speaker paused.
    pub fn accept(&mut self, samples: &[i16]) -> Option<Heard> {
        let mut done = false;
        for chunk in samples.chunks(c_int::MAX as usize / 2) {
            // SAFETY: valid recognizer, pointer and length in samples.
            if unsafe { (self.model.api.rec_accept)(self.ptr, chunk.as_ptr(), chunk.len() as c_int) } == 1 {
                done = true;
            }
        }
        // SAFETY: valid recognizer.
        done.then(|| parse(unsafe { (self.model.api.rec_result)(self.ptr) })).flatten()
    }

    /// Ends the utterance (push-to-talk released) and returns what was heard.
    pub fn finish(&mut self) -> Option<Heard> {
        // SAFETY: valid recognizer; final_result also resets it.
        parse(unsafe { (self.model.api.rec_final)(self.ptr) })
    }

    /// Drops any half-heard audio.
    pub fn reset(&mut self) {
        // SAFETY: valid recognizer.
        unsafe { (self.model.api.rec_reset)(self.ptr) }
    }
}

impl Drop for Recognizer {
    fn drop(&mut self) {
        // SAFETY: pointer from vosk_recognizer_new_grm.
        unsafe { (self.model.api.rec_free)(self.ptr) }
    }
}

fn parse(json: *const c_char) -> Option<Heard> {
    if json.is_null() {
        return None;
    }
    // SAFETY: Vosk returns a NUL-terminated string owned by the recognizer,
    // valid until the next call; copied here.
    let s = unsafe { CStr::from_ptr(json) }.to_string_lossy().into_owned();
    let r: RawResult = serde_json::from_str(&s).ok()?;
    let text = r.text.trim().to_string();
    if text.is_empty() {
        return None;
    }
    let confidence = r.result.iter().map(|w| w.conf).fold(None, |m: Option<f32>, c| Some(m.map_or(c, |m| m.min(c)))).unwrap_or(0.0);
    let words = if r.result.is_empty() {
        text.split(' ').map(|w| (w.to_string(), 1.0)).collect()
    } else {
        r.result.iter().map(|w| (w.word.clone(), w.conf)).collect()
    };
    Some(Heard { text, confidence, words })
}

//! Voice commands: listens to the microphone, recognises the phrases of
//! enabled Voice command workflows (offline, with Vosk) and runs them.
//!
//! Only the command phrases can be recognised (grammar-limited), so other
//! speech is never turned into text; audio is neither stored nor sent.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rogue_studio_core::automation::{self as auto_core, Event, EventKind};
use rogue_studio_core::voice::{self as core, Grammar, ListenMode, PhraseProblem, VoiceLanguage, VoiceSettings};
use rogue_studio_core::{CoreError, now_millis};
use rogue_studio_voice::{Capture, Heard, InputDevice, Model, Vosk};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

type CmdResult<T> = Result<T, rogue_studio_core::error::ErrorPayload>;
const HEARD_CAP: usize = 30;

fn payload(e: CoreError) -> rogue_studio_core::error::ErrorPayload {
    rogue_studio_core::error::ErrorPayload::from(&e)
}

fn err(msg: impl Into<String>) -> rogue_studio_core::error::ErrorPayload {
    payload(CoreError::validation(msg.into()))
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ListenState {
    #[default]
    Off,
    /// The speech library isn't installed with this build.
    NoLibrary,
    /// The language's model hasn't been downloaded.
    NoModel,
    /// No enabled workflow has a phrase that can be heard.
    NoPhrases,
    Starting,
    Listening,
    Error,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct VoiceStatus {
    pub state: ListenState,
    pub message: String,
    pub microphone: String,
    pub phrases: usize,
    /// Push-to-talk key is held now.
    pub talking: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeardEntry {
    pub at_ms: i64,
    pub text: String,
    /// Workflows started.
    pub ran: Vec<String>,
    /// Why nothing ran, when nothing did.
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadState {
    pub language: String,
    pub received: u64,
    pub total: u64,
    pub error: String,
    pub done: bool,
}

struct Running {
    stop: SyncSender<()>,
    thread: std::thread::JoinHandle<()>,
    /// What it was started with; a refresh with the same doesn't restart.
    key: String,
}

#[derive(Default)]
struct Inner {
    status: VoiceStatus,
    heard: VecDeque<HeardEntry>,
    problems: Vec<PhraseProblem>,
    download: Option<DownloadState>,
    running: Option<Running>,
    vosk: Option<Vosk>,
    model: Option<(String, Model)>,
    ptt: Option<String>,
}

#[derive(Default)]
pub struct VoiceState {
    inner: Mutex<Inner>,
    /// Refreshes run one at a time (they register keys and open the mic).
    refreshing: Mutex<()>,
    generation: AtomicU64,
    talking: Arc<AtomicBool>,
    level: Arc<AtomicU64>,
    cancel_download: Arc<AtomicBool>,
}

impl VoiceState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn settings(state: &AppState) -> VoiceSettings {
    state.with_db(|db| rogue_studio_core::settings::load_app_settings(db.conn())).map(|s| s.voice).unwrap_or_default()
}

fn set_status(app: &AppHandle, f: impl FnOnce(&mut VoiceStatus)) {
    let Some(v) = app.try_state::<VoiceState>() else { return };
    let status = {
        let mut i = v.lock();
        let before = i.status.clone();
        f(&mut i.status);
        if i.status == before {
            return;
        }
        i.status.clone()
    };
    let _ = app.emit("voice-status", status);
}

// ------------------------------------------------------------------ files

/// Folders searched for the Vosk library: bundled resources, next to the
/// program, and (in development) src-tauri/voice.
fn library_dirs(app: &AppHandle) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("ROGUE_VOSK_LIB") {
        dirs.push(PathBuf::from(d));
    }
    if let Ok(r) = app.path().resource_dir() {
        dirs.push(r.join("voice"));
        dirs.push(r.clone());
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        dirs.push(exe_dir.join("voice"));
        dirs.push(exe_dir.join("../Frameworks"));
        dirs.push(exe_dir);
    }
    if cfg!(debug_assertions) {
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("voice"));
    }
    dirs
}

fn models_dir(app: &AppHandle) -> Option<PathBuf> {
    crate::data_dir(app).ok().map(|d| d.join("voice-models"))
}

fn model_dir(app: &AppHandle, lang: &VoiceLanguage) -> Option<PathBuf> {
    models_dir(app).map(|d| d.join(lang.model))
}

fn installed(app: &AppHandle, lang: &VoiceLanguage) -> bool {
    model_dir(app, lang).is_some_and(|d| d.join(".rogue-ok").is_file())
}

fn vosk(app: &AppHandle, v: &VoiceState) -> Result<Vosk, String> {
    if let Some(x) = v.lock().vosk.clone() {
        return Ok(x);
    }
    let x = Vosk::load(&library_dirs(app))?;
    v.lock().vosk = Some(x.clone());
    Ok(x)
}

fn model(app: &AppHandle, v: &VoiceState, lang: &VoiceLanguage) -> Result<Model, String> {
    if let Some((code, m)) = v.lock().model.clone()
        && code == lang.code
    {
        return Ok(m);
    }
    let dir = model_dir(app, lang).ok_or("No app data folder.")?;
    let m = vosk(app, v)?.model(&dir)?;
    v.lock().model = Some((lang.code.to_string(), m.clone()));
    Ok(m)
}

// ------------------------------------------------------------------ lifecycle

pub fn init(app: &AppHandle) {
    refresh(app);
}

/// Starts, restarts or stops listening to match the settings and the
/// enabled Voice command workflows. Cheap when nothing changed.
pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    let Some(v) = app.try_state::<VoiceState>() else { return };
    let generation = v.generation.fetch_add(1, Ordering::SeqCst) + 1;
    // Loading the model takes a moment: do it off the caller's thread.
    let _ = std::thread::Builder::new().name("voice-refresh".into()).spawn(move || refresh_now(&app, generation));
}

fn current(v: &VoiceState, generation: u64) -> bool {
    v.generation.load(Ordering::SeqCst) == generation
}

fn stop_listening(v: &VoiceState) {
    let running = v.lock().running.take();
    if let Some(r) = running {
        let _ = r.stop.try_send(());
        let _ = r.thread.join();
    }
}

fn refresh_now(app: &AppHandle, generation: u64) {
    let (Some(state), Some(v)) = (app.try_state::<AppState>(), app.try_state::<VoiceState>()) else { return };
    let _one_at_a_time = v.refreshing.lock().unwrap_or_else(|p| p.into_inner());
    if !current(&v, generation) {
        // A newer refresh is queued behind this one and will do the work.
        return;
    }
    let s = settings(&state);
    register_ptt(app, &v, &s);
    let off = |listening: ListenState, message: String, problems: Vec<PhraseProblem>| {
        stop_listening(&v);
        v.lock().problems = problems;
        set_status(app, |st| *st = VoiceStatus { state: listening, message, ..Default::default() });
    };
    if !s.enabled {
        return off(ListenState::Off, String::new(), vec![]);
    }
    let Some(lang) = core::language(&s.language) else { return off(ListenState::Error, "Unknown language.".into(), vec![]) };
    if let Err(e) = vosk(app, &v) {
        tracing::warn!(error = %e, "voice library not available");
        return off(ListenState::NoLibrary, "Voice recognition isn't included in this build.".into(), vec![]);
    }
    if !installed(app, lang) {
        return off(ListenState::NoModel, format!("Download the {} voice model to start.", lang.name), vec![]);
    }
    let model = match model(app, &v, lang) {
        Ok(m) => m,
        Err(e) => return off(ListenState::Error, e, vec![]),
    };
    let workflows = state.with_db(|db| auto_core::list(db.conn())).unwrap_or_default();
    let grammar = core::build_grammar(lang, s.wake().as_deref(), &auto_core::voice_commands(&workflows), &|w| model.knows(w));
    if !current(&v, generation) {
        return;
    }
    if grammar.is_empty() {
        let msg = if grammar.problems.is_empty() { "Add a workflow with a Voice command trigger.".to_string() } else { "None of the voice phrases can be heard; see the problems below.".to_string() };
        return off(ListenState::NoPhrases, msg, grammar.problems);
    }
    let key = format!("{}|{:?}|{:?}|{}|{}", s.language, s.mode, s.device, s.min_confidence, grammar.phrases.join(","));
    {
        let mut i = v.lock();
        i.problems = grammar.problems.clone();
        if i.running.as_ref().is_some_and(|r| r.key == key && !r.thread.is_finished()) {
            return;
        }
    }
    stop_listening(&v);
    set_status(app, |st| *st = VoiceStatus { state: ListenState::Starting, phrases: grammar.phrases.len(), ..Default::default() });
    let capture = match Capture::open(s.device.as_deref()) {
        Ok(c) => c,
        Err(e) => return off(ListenState::Error, e, grammar.problems),
    };
    let recognizer = match model.recognizer(capture.sample_rate as f32, &grammar.phrases) {
        Ok(r) => r,
        Err(e) => return off(ListenState::Error, e, grammar.problems),
    };
    if !current(&v, generation) {
        return;
    }
    let (stop_tx, stop_rx) = sync_channel(1);
    let phrases = grammar.phrases.len();
    let mic = capture.device_name.clone();
    let app2 = app.clone();
    let talking = v.talking.clone();
    let level = v.level.clone();
    let push_to_talk = s.mode == ListenMode::PushToTalk;
    let min_confidence = s.min_confidence;
    let wake = s.wake();
    let thread = std::thread::Builder::new()
        .name("voice-listen".into())
        .spawn(move || listen(&app2, capture, recognizer, Heuristics { grammar, push_to_talk, min_confidence, wake }, talking, level, stop_rx))
        .expect("voice thread");
    v.lock().running = Some(Running { stop: stop_tx, thread, key });
    let message = match s.mode {
        ListenMode::WakeWord => format!("Say \"{} …\"", s.wake().unwrap_or_default()),
        ListenMode::PushToTalk => format!("Hold {} and speak", s.push_to_talk),
        ListenMode::Always => "Listening for your phrases".into(),
    };
    set_status(app, |st| *st = VoiceStatus { state: ListenState::Listening, message, microphone: mic, phrases, talking: false });
}

/// How heard speech is turned into commands.
struct Heuristics {
    grammar: Grammar,
    push_to_talk: bool,
    min_confidence: f32,
    /// With a wake word, speech without it is ignored (not even logged).
    wake: Option<String>,
}

fn listen(app: &AppHandle, capture: Capture, mut rec: rogue_studio_voice::Recognizer, h: Heuristics, talking: Arc<AtomicBool>, level: Arc<AtomicU64>, stop: Receiver<()>) {
    let push_to_talk = h.push_to_talk;
    let mut was_talking = false;
    let mut gate = rogue_studio_voice::SilenceGate::new(capture.sample_rate);
    loop {
        match stop.try_recv() {
            Ok(()) | Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        let now_talking = talking.load(Ordering::Relaxed);
        match capture.audio.recv_timeout(Duration::from_millis(200)) {
            Ok(chunk) => {
                level.store(capture.level().to_bits() as u64, Ordering::Relaxed);
                if push_to_talk {
                    if now_talking {
                        was_talking = true;
                        // A pause while the key is held ends a phrase too.
                        if let Some(said) = rec.accept(&chunk.samples) {
                            heard(app, &h, said);
                        }
                    } else if was_talking {
                        was_talking = false;
                        if let Some(said) = rec.finish() {
                            heard(app, &h, said);
                        }
                    }
                } else if let Some(samples) = gate.pass(&chunk.samples, rogue_studio_voice::capture::rms(&chunk.samples))
                    && let Some(said) = rec.accept(&samples)
                {
                    heard(app, &h, said);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if push_to_talk && was_talking && !now_talking {
                    was_talking = false;
                    if let Some(said) = rec.finish() {
                        heard(app, &h, said);
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                set_status(app, |st| {
                    st.state = ListenState::Error;
                    st.message = "The microphone stopped (unplugged?). Choose it again or turn voice off and on.".into();
                });
                return;
            }
        }
    }
}

/// Runs the workflows whose phrases were heard, and logs it.
fn heard(app: &AppHandle, h: &Heuristics, said: Heard) {
    let (grammar, min_confidence) = (&h.grammar, h.min_confidence);
    let all = grammar.find(&said.words, 0.0);
    let text: String = said.words.iter().filter(|(w, _)| w != "[unk]").map(|(w, _)| w.as_str()).collect::<Vec<_>>().join(" ");
    let addressed = h.wake.as_ref().is_none_or(|w| format!(" {text} ").contains(&format!(" {w} ")));
    if all.is_empty() && (text.is_empty() || !addressed) {
        // Other speech, or not said to Rogue Studio: nothing to log.
        return;
    }
    let (sure, unsure): (Vec<_>, Vec<_>) = all.into_iter().partition(|m| m.confidence >= min_confidence);
    let mut ran = Vec::new();
    if let (Some(state), Some(auto)) = (app.try_state::<AppState>(), app.try_state::<crate::automation::AutomationState>()) {
        let workflows = auto.workflows();
        for m in &sure {
            let name = workflows.iter().find(|w| w.id == m.workflow_id).map(|w| w.name.clone()).unwrap_or_default();
            let mut ev = Event::new(EventKind::Voice(m.workflow_id.clone()));
            ev.user = "you".into();
            ev.message = m.heard.clone();
            ev.amount = m.number.map(|n| n.to_string()).unwrap_or_default();
            crate::automation::emit(app, ev);
            ran.push(name);
        }
        let _ = state;
    }
    let note = if !ran.is_empty() {
        String::new()
    } else if let Some(u) = unsure.first() {
        format!("Heard \"{}\" but wasn't sure enough ({:.0}%).", u.heard, u.confidence * 100.0)
    } else {
        "Not a whole command.".into()
    };
    let entry = HeardEntry { at_ms: now_millis(), text: if sure.is_empty() { text } else { sure.iter().map(|m| m.heard.clone()).collect::<Vec<_>>().join(" · ") }, ran, note };
    if let Some(v) = app.try_state::<VoiceState>() {
        let mut i = v.lock();
        i.heard.push_front(entry.clone());
        i.heard.truncate(HEARD_CAP);
    }
    let _ = app.emit("voice-heard", entry);
}

// ------------------------------------------------------------------ push-to-talk

fn register_ptt(app: &AppHandle, v: &VoiceState, s: &VoiceSettings) {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let want = (s.enabled && s.mode == ListenMode::PushToTalk).then(|| s.push_to_talk.clone());
    let old = v.lock().ptt.clone();
    if old == want {
        return;
    }
    let gs = app.global_shortcut();
    if let Some(o) = old {
        let _ = gs.unregister(o.as_str());
    }
    let mut now = None;
    if let Some(w) = want {
        match gs.register(w.as_str()) {
            Ok(()) => now = Some(w),
            Err(e) => {
                tracing::warn!(key = %w, error = %e, "push-to-talk key unavailable");
            }
        }
    }
    v.lock().ptt = now;
    v.talking.store(false, Ordering::Relaxed);
}

/// Called by the global-shortcut handler; true when it was the push-to-talk key.
pub fn on_shortcut(app: &AppHandle, shortcut: &tauri_plugin_global_shortcut::Shortcut, pressed: bool) -> bool {
    let Some(v) = app.try_state::<VoiceState>() else { return false };
    let Some(key) = v.lock().ptt.clone() else { return false };
    if !key.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|s| s.id() == shortcut.id()) {
        return false;
    }
    v.talking.store(pressed, Ordering::Relaxed);
    set_status(app, |st| st.talking = pressed);
    true
}

/// The push-to-talk key, when voice uses one (automation refuses it for hotkeys).
pub fn push_to_talk_key(app: &AppHandle) -> Option<String> {
    app.try_state::<VoiceState>().and_then(|v| v.lock().ptt.clone())
}

// ------------------------------------------------------------------ commands

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageInfo {
    #[serde(flatten)]
    pub language: VoiceLanguage,
    pub installed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceOverview {
    pub settings: VoiceSettings,
    pub status: VoiceStatus,
    pub heard: Vec<HeardEntry>,
    pub problems: Vec<PhraseProblem>,
    pub languages: Vec<LanguageInfo>,
    pub download: Option<DownloadState>,
    /// Microphone loudness 0–1 while listening.
    pub level: f32,
    pub library_available: bool,
}

fn overview(app: &AppHandle, state: &AppState, v: &VoiceState) -> VoiceOverview {
    let library_available = vosk(app, v).is_ok();
    let i = v.lock();
    VoiceOverview {
        settings: settings(state),
        status: i.status.clone(),
        heard: i.heard.iter().cloned().collect(),
        problems: i.problems.clone(),
        languages: core::LANGUAGES.iter().map(|l| LanguageInfo { language: l.clone(), installed: installed(app, l) }).collect(),
        download: i.download.clone(),
        level: if i.status.state == ListenState::Listening { f32::from_bits(v.level.load(Ordering::Relaxed) as u32) } else { 0.0 },
        library_available,
    }
}

#[tauri::command]
pub async fn get_voice(app: AppHandle, state: State<'_, AppState>, v: State<'_, VoiceState>) -> CmdResult<VoiceOverview> {
    Ok(overview(&app, &state, &v))
}

#[tauri::command]
pub async fn set_voice_settings(app: AppHandle, state: State<'_, AppState>, v: State<'_, VoiceState>, settings: VoiceSettings) -> CmdResult<VoiceOverview> {
    settings.validate().map_err(payload)?;
    if settings.mode == ListenMode::PushToTalk {
        let key: tauri_plugin_global_shortcut::Shortcut = settings.push_to_talk.parse().map_err(|_| err("That push-to-talk key isn't recognised (e.g. F9 or Ctrl+Space)."))?;
        let replay: tauri_plugin_global_shortcut::Shortcut = crate::SAVE_REPLAY_SHORTCUT.parse().expect("static shortcut");
        if key.id() == replay.id() {
            return Err(err("That key saves the replay buffer. Choose another."));
        }
        if let Some(owner) = state.with_db(|db| auto_core::hotkey_owner(db.conn(), &settings.push_to_talk, ""))? {
            return Err(payload(CoreError::Conflict(format!("The workflow \"{owner}\" uses this key as its hotkey."))));
        }
    }
    state.with_db(|db| {
        let mut s = rogue_studio_core::settings::load_app_settings(db.conn())?;
        s.voice = settings.clone();
        rogue_studio_core::settings::save_app_settings(db.conn(), &s)
    })?;
    refresh(&app);
    Ok(overview(&app, &state, &v))
}

#[tauri::command]
pub async fn list_microphones() -> CmdResult<Vec<InputDevice>> {
    tauri::async_runtime::spawn_blocking(rogue_studio_voice::input_devices).await.map_err(|e| err(e.to_string()))?.map_err(err)
}

/// Problems with phrases as typed in the editor (unknown words…), for the
/// selected language. Empty when the model isn't installed yet.
#[tauri::command]
pub async fn check_voice_phrases(app: AppHandle, state: State<'_, AppState>, v: State<'_, VoiceState>, phrases: Vec<String>) -> CmdResult<Vec<String>> {
    let s = settings(&state);
    let Some(lang) = core::language(&s.language) else { return Ok(vec![]) };
    if !installed(&app, lang) {
        return Ok(vec![]);
    }
    let app2 = app.clone();
    let m = tauri::async_runtime::spawn_blocking(move || {
        let v = app2.state::<VoiceState>();
        model(&app2, &v, lang)
    })
    .await
    .map_err(|e| err(e.to_string()))?;
    let _ = &v;
    let Ok(m) = m else { return Ok(vec![]) };
    let cmd = core::VoiceCommand { workflow_id: String::new(), workflow_name: String::new(), phrases };
    let g = core::build_grammar(lang, s.wake().as_deref(), &[cmd], &|w| m.knows(w));
    Ok(g.problems.into_iter().map(|p| if p.phrase.is_empty() { p.message } else { format!("\"{}\": {}", p.phrase, p.message) }).collect())
}

#[tauri::command]
pub async fn download_voice_model(app: AppHandle, v: State<'_, VoiceState>, language: String) -> CmdResult<()> {
    let lang = core::language(&language).ok_or_else(|| err("Unknown language."))?;
    {
        let mut i = v.lock();
        if i.download.as_ref().is_some_and(|d| !d.done && d.error.is_empty()) {
            return Err(err("A voice model is already downloading."));
        }
        i.download = Some(DownloadState { language: language.clone(), received: 0, total: lang.size_bytes, error: String::new(), done: false });
    }
    v.cancel_download.store(false, Ordering::Relaxed);
    let dir = models_dir(&app).ok_or_else(|| err("No app data folder."))?;
    std::fs::create_dir_all(&dir).map_err(|e| err(format!("Could not create {}: {e}", dir.display())))?;
    let cancel = v.cancel_download.clone();
    tauri::async_runtime::spawn(async move {
        let result = install_model(&app, lang, &dir, &cancel).await;
        let v = app.state::<VoiceState>();
        if let Some(d) = v.lock().download.as_mut() {
            match &result {
                Ok(()) => d.done = true,
                Err(e) => d.error = e.clone(),
            }
        }
        let _ = app.emit("voice-model", &language);
        if result.is_ok() {
            refresh(&app);
        }
    });
    Ok(())
}

async fn install_model(app: &AppHandle, lang: &'static VoiceLanguage, dir: &std::path::Path, cancel: &Arc<AtomicBool>) -> Result<(), String> {
    let zip = dir.join(format!("{}.zip", lang.model));
    let progress_app = app.clone();
    let progress = move |received: u64, total: u64| {
        if let Some(d) = progress_app.state::<VoiceState>().lock().download.as_mut() {
            d.received = received;
            d.total = total;
        }
    };
    rogue_studio_chat::download::download_verified(lang.url, lang.sha256, lang.size_bytes, &zip, &progress, cancel).await?;
    let dir = dir.to_path_buf();
    
    tauri::async_runtime::spawn_blocking(move || {
        let r = unpack(&zip, &dir, lang.model);
        let _ = std::fs::remove_file(&zip);
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Unpacks the model zip into `dir/<model>`; refuses paths that leave the folder.
fn unpack(zip: &std::path::Path, dir: &std::path::Path, model: &str) -> Result<(), String> {
    let target = dir.join(model);
    let tmp = dir.join(format!("{model}.unpacking"));
    let _ = std::fs::remove_dir_all(&tmp);
    let file = std::fs::File::open(zip).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("The model archive can't be read: {e}"))?;
    for n in 0..archive.len() {
        let mut entry = archive.by_index(n).map_err(|e| e.to_string())?;
        let Some(name) = entry.enclosed_name() else { return Err("The model archive has an unsafe path.".into()) };
        // Entries are "<model>/…"; strip that first folder.
        let rel: PathBuf = name.components().skip(1).collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = tmp.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut f).map_err(|e| format!("Unpacking failed: {e}"))?;
        }
    }
    if !tmp.join("am").is_dir() {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err("The archive isn't a voice model.".into());
    }
    std::fs::write(tmp.join(".rogue-ok"), model).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&target);
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cancel_voice_download(v: State<'_, VoiceState>) -> CmdResult<()> {
    v.cancel_download.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub async fn delete_voice_model(app: AppHandle, state: State<'_, AppState>, v: State<'_, VoiceState>, language: String) -> CmdResult<VoiceOverview> {
    let lang = core::language(&language).ok_or_else(|| err("Unknown language."))?;
    if settings(&state).enabled && settings(&state).language == language {
        stop_listening(&v);
    }
    {
        let mut i = v.lock();
        if i.model.as_ref().is_some_and(|(c, _)| c == lang.code) {
            i.model = None;
        }
    }
    if let Some(d) = model_dir(&app, lang) {
        std::fs::remove_dir_all(&d).map_err(|e| err(format!("Could not delete {}: {e}", d.display())))?;
    }
    refresh(&app);
    Ok(overview(&app, &state, &v))
}

#[tauri::command]
pub async fn clear_voice_log(app: AppHandle, state: State<'_, AppState>, v: State<'_, VoiceState>) -> CmdResult<VoiceOverview> {
    v.lock().heard.clear();
    Ok(overview(&app, &state, &v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpack_refuses_escaping_paths_and_strips_the_top_folder() {
        let dir = std::env::temp_dir().join(format!("rogue-voice-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, entries: &[&str]| {
            let p = dir.join(name);
            let mut w = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            for e in entries {
                w.start_file(*e, zip::write::SimpleFileOptions::default()).unwrap();
                std::io::Write::write_all(&mut w, b"x").unwrap();
            }
            w.finish().unwrap();
            p
        };
        let good = make("good.zip", &["m/am/final.mdl", "m/conf/model.conf"]);
        unpack(&good, &dir, "m").unwrap();
        assert!(dir.join("m/am/final.mdl").is_file() && dir.join("m/.rogue-ok").is_file());
        let evil = make("evil.zip", &["m/am/x", "m/../../escape.txt"]);
        assert!(unpack(&evil, &dir, "e").is_err());
        assert!(!dir.join("escape.txt").exists() && !dir.parent().unwrap().join("escape.txt").exists());
        let wrong = make("wrong.zip", &["w/readme.txt"]);
        assert!(unpack(&wrong, &dir, "w").unwrap_err().contains("isn't a voice model"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

//! libobs adapter for Rogue Studio (ADR-0005).
//!
//! [`ObsEngine`] implements `rogue_studio_core::media::MediaEngine`. All
//! unsafe FFI is confined to this crate; nothing libobs-specific is visible to
//! callers.
//!
//! libobs is process-global: only one `ObsEngine` may exist at a time.

mod ffi;
mod log;
mod platform;
mod meter;
mod outputs;
mod overlay;
mod pace;
mod preview;
mod studio;

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use libloading::Library;
use rogue_studio_core::media::{
    Device, DeviceKind, EngineCapabilities, EngineState, EngineStatus, MediaEngine, OutputStats,
    AudioLevel, LayerSize, Monitoring, OverlayPicture, PreviewFeed, ProgramItem, ProgramSpec, RecordingRequest, RecordingStats, ReplayRequest, ReplayStatus, SourceSpec,
    Reconnect, StreamEncoding, StreamTarget, Transform, TransitionSpec,
};
use rogue_studio_core::settings::{ChannelLayout, ColorFormat, ColorRange, ColorSpace, ProfileSettings, SampleRate, ScaleFilter};
use rogue_studio_core::{CoreError, CoreResult};

use crate::ffi::{Api, Ptr, vec2};

static ENGINE_ALIVE: AtomicBool = AtomicBool::new(false);

/// Where to find libobs and its plugins. Every field can be overridden with
/// an environment variable so packaged builds and developer machines share
/// one code path.
#[derive(Debug, Clone)]
pub struct ObsConfig {
    /// Directories searched for the libobs library before the system path.
    pub library_dirs: Vec<PathBuf>,
    pub plugin_bin_dir: Option<PathBuf>,
    /// Plugin data path; `%module%` is replaced by the plugin name.
    pub plugin_data_dir: Option<String>,
    pub libobs_data_dir: Option<PathBuf>,
    /// Writable directory for plugin configuration.
    pub module_config_dir: PathBuf,
}

impl ObsConfig {
    /// Defaults for the current OS, with `ROGUE_OBS_*` environment overrides.
    /// `app_dir` is the directory containing the application executable.
    pub fn detect(app_dir: &Path, module_config_dir: PathBuf) -> Self {
        let env_path = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let mut cfg = Self::platform_defaults(app_dir, module_config_dir);
        #[cfg(debug_assertions)]
        cfg.dev_fallback();
        if let Some(p) = env_path("ROGUE_OBS_LIB_DIR") {
            cfg.library_dirs.insert(0, p);
        }
        if let Some(p) = env_path("ROGUE_OBS_PLUGIN_BIN") {
            cfg.plugin_bin_dir = Some(p);
        }
        if let Ok(p) = std::env::var("ROGUE_OBS_PLUGIN_DATA") {
            cfg.plugin_data_dir = Some(p);
        }
        if let Some(p) = env_path("ROGUE_OBS_DATA") {
            cfg.libobs_data_dir = Some(p);
        }
        cfg
    }

    /// Development builds run from target/debug, outside any bundle; use the
    /// runtime fetched by `npm run fetch-obs` when the bundled one is absent.
    #[cfg(debug_assertions)]
    fn dev_fallback(&mut self) {
        let src_tauri = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("src-tauri");
        let bundled = self.library_dirs.first().is_some_and(|d| d.exists());
        if bundled {
            return;
        }
        if cfg!(target_os = "windows") {
            let obs = src_tauri.join("obs");
            if obs.exists() {
                self.library_dirs = vec![obs.join("bin").join("64bit")];
                self.plugin_bin_dir = Some(obs.join("obs-plugins").join("64bit"));
                self.plugin_data_dir = Some(obs.join("data").join("obs-plugins").join("%module%").to_string_lossy().into_owned());
                self.libobs_data_dir = Some(obs.join("data").join("libobs"));
            }
        } else if cfg!(target_os = "macos") {
            let obs = src_tauri.join("obs-macos");
            if obs.exists() {
                self.library_dirs = vec![obs.join("Frameworks")];
                self.plugin_bin_dir = Some(obs.join("PlugIns"));
                self.plugin_data_dir = Some(obs.join("PlugIns").join("%module%.plugin").join("Contents").join("Resources").to_string_lossy().into_owned());
                self.libobs_data_dir = Some(obs.join("Resources").join("data").join("libobs"));
            }
        }
    }

    #[cfg(target_os = "windows")]
    fn platform_defaults(app_dir: &Path, module_config_dir: PathBuf) -> Self {
        let obs = app_dir.join("obs");
        ObsConfig {
            library_dirs: vec![obs.join("bin").join("64bit")],
            plugin_bin_dir: Some(obs.join("obs-plugins").join("64bit")),
            plugin_data_dir: Some(obs.join("data").join("obs-plugins").join("%module%").to_string_lossy().into_owned()),
            libobs_data_dir: Some(obs.join("data").join("libobs")),
            module_config_dir,
        }
    }

    #[cfg(target_os = "macos")]
    fn platform_defaults(app_dir: &Path, module_config_dir: PathBuf) -> Self {
        // app_dir = Rogue Studio.app/Contents/MacOS. The bundle mirrors
        // OBS.app (scripts/fetch-obs.mjs): libobs finds Contents/PlugIns/*.plugin
        // in the main bundle by itself, so no module path is added (adding it
        // again would load every plugin twice).
        let contents = app_dir.parent().unwrap_or(app_dir);
        ObsConfig {
            library_dirs: vec![contents.join("Frameworks")],
            plugin_bin_dir: None,
            plugin_data_dir: None,
            libobs_data_dir: Some(contents.join("Resources").join("data").join("libobs")),
            module_config_dir,
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    fn platform_defaults(_app_dir: &Path, module_config_dir: PathBuf) -> Self {
        // Distribution builds of libobs have their plugin and data paths
        // compiled in. Adding them again loads every plugin twice, which
        // makes libobs unload each one twice at shutdown (double free).
        ObsConfig {
            library_dirs: vec![],
            plugin_bin_dir: None,
            plugin_data_dir: None,
            libobs_data_dir: None,
            module_config_dir,
        }
    }
}

/// Why the engine could not start.
#[derive(Debug)]
pub enum StartError {
    /// libobs could not be found or loaded.
    NotInstalled(String),
    Failed(String),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartError::NotInstalled(m) | StartError::Failed(m) => f.write_str(m),
        }
    }
}

/// Loads a library from an explicit directory. On Windows, obs.dll's ~40
/// dependencies (FFmpeg, pthreads, zlib…) and the plugins' dependencies live
/// in the same folder, which Windows does not search by default: the folder
/// is registered as a DLL directory and put on PATH first.
#[cfg(target_os = "windows")]
unsafe fn load_from_dir(dir: &Path, path: &Path) -> Result<Library, libloading::Error> {
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        fn AddDllDirectory(path: *const u16) -> *mut std::ffi::c_void;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    unsafe { AddDllDirectory(wide.as_ptr()) };
    let mut paths = vec![dir.to_path_buf()];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        // SAFETY: set during engine start-up, before other threads read PATH.
        unsafe { std::env::set_var("PATH", joined) };
    }
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
    unsafe { libloading::os::windows::Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }.map(Library::from)
}

#[cfg(not(target_os = "windows"))]
unsafe fn load_from_dir(_dir: &Path, path: &Path) -> Result<Library, libloading::Error> {
    unsafe { Library::new(path) }
}

fn cstr(s: &str) -> CoreResult<CString> {
    CString::new(s).map_err(|_| CoreError::validation("Text contains a NUL character."))
}

unsafe fn from_c(p: *const c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
    }
}

/// No stop signal received yet.
const NO_STOP: i64 = i64::MIN;

/// Output id of the single-target test stream (Settings › Stream).
const TEST_OUTPUT: &str = "settings-test-stream";

/// libobs "stop" signal: records the output's stop code.
unsafe extern "C" fn on_output_stop(param: Ptr, cd: Ptr) {
    let mut code: i64 = 0;
    let key = c"code";
    // SAFETY: param is the Arc<AtomicI64> registered in start_stream, alive
    // until disconnected in release_output; cd is valid for this call.
    unsafe {
        if (STOP_API.load(Ordering::SeqCst) as *const Api).as_ref().is_some_and(|api| {
            (api.calldata_get_data)(cd, key.as_ptr(), (&mut code as *mut i64).cast(), std::mem::size_of::<i64>())
        }) {
            (*(param as *const AtomicI64)).store(code, Ordering::SeqCst);
        }
    }
}

/// The signal callback needs the API table; set once the engine starts.
static STOP_API: std::sync::atomic::AtomicPtr<Api> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// User-facing reason for a libobs output stop code.
pub fn stop_reason(code: i64, detail: Option<&str>) -> Option<String> {
    let base = match code {
        0 => return None,
        -1 => "The server URL is invalid.",
        -2 => "Could not connect to the server. Check the server URL, your internet connection and firewall.",
        -3 => "The server rejected the stream. Check your stream key.",
        -5 => "The connection was lost and could not be restored.",
        -6 => "The server does not support this stream format.",
        -7 => "There is not enough disk space.",
        -8 => "The video encoder failed. Try another encoder in Pro mode.",
        _ => "The stream stopped because of an error.",
    };
    Some(match detail.filter(|d| !d.trim().is_empty()) {
        Some(d) => format!("{base} ({})", rogue_studio_core::redact::sanitize(d.trim())),
        None => base.to_string(),
    })
}

struct Inner {
    api: Arc<Api>,
    _x11: Option<std::mem::ManuallyDrop<Library>>,
    version: String,
    input_types: Vec<String>,
    encoder_types: Vec<String>,
    output_types: Vec<String>,
    /// Current program scene (owned reference).
    scene: Ptr,
    /// Transition source on output channel 0; scenes are shown through it.
    transition: Ptr,
    transition_spec: TransitionSpec,
    program_keys: Vec<String>,
    /// What's shown now, to lay it out again on another canvas.
    program: Option<ProgramSpec>,
    studio: Option<studio::StudioView>,
    studio_program: Option<ProgramSpec>,
    profile: ProfileSettings,
    recording: Option<studio::Recording>,
    replay: Option<studio::Replay>,
    /// Live sources keyed by their spec, so switching scenes reuses a camera
    /// or display capture instead of reopening it.
    cache: HashMap<String, Ptr>,
    /// Level meters for sources that produce sound, by source key.
    meters: HashMap<String, meter::Meter>,
    /// Program audio layers: (item id, source key, muted), for level reporting.
    audio_items: Vec<(String, String, bool)>,
    speakers: usize,
    /// Output channels with sound: (channel, source key).
    audio_channels: Vec<(u32, String)>,
    canvas: (u32, u32),
    output: (u32, u32),
    preview: Option<preview::Preview>,
    outputs: outputs::Outputs,
    overlays: overlay::Overlays,
    pace: pace::Pace,
    /// See `MediaEngine::on_layers_changed`.
    notify: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Sounds started by `play_sound`: (output channel, source, started).
    sounds: Vec<(u32, Ptr, std::time::Instant)>,
}

/// Output channels for sounds, clear of the transition (0) and the program's
/// audio (1–6). As many sounds as channels can overlap.
const SOUND_CHANNELS: std::ops::Range<u32> = 40..48;
/// Output channels for microphones, outputs and programs; libobs mixes them all.
const AUDIO_CHANNELS: std::ops::Range<u32> = 1..40;

// SAFETY: libobs objects are reference-counted and its API is thread-safe;
// all access goes through the Mutex in ObsEngine.
unsafe impl Send for Inner {}

pub struct ObsEngine {
    inner: Mutex<Inner>,
}

impl ObsEngine {
    pub fn start(config: &ObsConfig, profile: &ProfileSettings) -> Result<Self, StartError> {
        if ENGINE_ALIVE.swap(true, Ordering::SeqCst) {
            return Err(StartError::Failed("libobs is already running in this process.".into()));
        }
        match Self::start_inner(config, profile) {
            Ok(e) => Ok(e),
            Err(e) => {
                ENGINE_ALIVE.store(false, Ordering::SeqCst);
                Err(e)
            }
        }
    }

    fn load_library(config: &ObsConfig) -> Result<Library, StartError> {
        let mut tried = Vec::new();
        for dir in &config.library_dirs {
            for name in platform::LIBRARY_CANDIDATES {
                let path = dir.join(name);
                tried.push(path.display().to_string());
                if path.exists() {
                    // SAFETY: loading libobs runs its static initialisers only.
                    match unsafe { load_from_dir(dir, &path) } {
                        Ok(l) => return Ok(l),
                        Err(e) => return Err(StartError::Failed(format!("Found libobs at {} but could not load it: {e}", path.display()))),
                    }
                }
            }
        }
        for name in platform::LIBRARY_CANDIDATES {
            tried.push(format!("{name} (system search path)"));
            if let Ok(l) = unsafe { Library::new(name) } {
                return Ok(l);
            }
        }
        Err(StartError::NotInstalled(format!("libobs was not found. Looked in: {}.", tried.join(", "))))
    }

    fn start_inner(config: &ObsConfig, profile: &ProfileSettings) -> Result<Self, StartError> {
        let fail = |m: String| StartError::Failed(m);
        let lib = Self::load_library(config)?;
        let api = Arc::new(unsafe { Api::load(lib) }.map_err(StartError::NotInstalled)?);
        STOP_API.store(Arc::as_ptr(&api) as *mut Api, Ordering::SeqCst);

        if std::env::var_os("ROGUE_OBS_DEFAULT_LOG").is_none() {
            unsafe { (api.base_set_log_handler)(Some(log::handler), std::ptr::null_mut()) };
        }

        #[cfg(target_os = "linux")]
        let x11 = {
            let (lib, display) = ffi::open_x11_display().map_err(fail)?;
            if let (Some(set_platform), Some(set_display)) = (api.set_nix_platform, api.set_nix_platform_display) {
                unsafe {
                    set_platform(ffi::OBS_NIX_PLATFORM_X11_EGL);
                    set_display(display);
                }
            }
            Some(std::mem::ManuallyDrop::new(lib))
        };
        #[cfg(not(target_os = "linux"))]
        let x11: Option<std::mem::ManuallyDrop<Library>> = None;

        std::fs::create_dir_all(&config.module_config_dir)
            .map_err(|e| fail(format!("Cannot create {}: {e}", config.module_config_dir.display())))?;
        let locale = cstr("en-US").map_err(|e| fail(e.to_string()))?;
        let cfg_dir = cstr(&config.module_config_dir.to_string_lossy()).map_err(|e| fail(e.to_string()))?;
        if !unsafe { (api.obs_startup)(locale.as_ptr(), cfg_dir.as_ptr(), std::ptr::null_mut()) } {
            return Err(fail("libobs failed to start (obs_startup returned false).".into()));
        }
        let version = unsafe { from_c((api.obs_get_version_string)()) }.unwrap_or_default();

        // From here on, failures must shut libobs down again.
        let shutdown_on_err = |e: StartError| {
            unsafe { (api.obs_shutdown)() };
            e
        };

        if let Some(d) = &config.libobs_data_dir {
            let mut p = d.to_string_lossy().into_owned();
            if !p.ends_with('/') && !p.ends_with('\\') {
                p.push('/');
            }
            let c = cstr(&p).map_err(|e| shutdown_on_err(fail(e.to_string())))?;
            unsafe { (api.obs_add_data_path)(c.as_ptr()) };
        }

        let oai = audio_info(profile);
        if !unsafe { (api.obs_reset_audio)(&oai) } {
            return Err(shutdown_on_err(fail("libobs could not initialise audio.".into())));
        }
        reset_video(&api, profile, profile.video.fps.rational()).map_err(|e| shutdown_on_err(fail(e.to_string())))?;

        if let (Some(bin), Some(data)) = (&config.plugin_bin_dir, &config.plugin_data_dir) {
            let b = cstr(&bin.to_string_lossy()).map_err(|e| shutdown_on_err(fail(e.to_string())))?;
            let d = cstr(data).map_err(|e| shutdown_on_err(fail(e.to_string())))?;
            unsafe { (api.obs_add_module_path)(b.as_ptr(), d.as_ptr()) };
        }
        for name in platform::MODULE_ALLOWLIST {
            let c = cstr(name).map_err(|e| shutdown_on_err(fail(e.to_string())))?;
            unsafe { (api.obs_add_safe_module)(c.as_ptr()) };
        }
        // Web pages drawn by the graphics card, as OBS does by default.
        unsafe {
            let d = (api.obs_get_private_data)();
            let hw = cstr("BrowserHWAccel").unwrap_or_default();
            (api.obs_data_set_bool)(d, hw.as_ptr(), true);
            (api.obs_data_release)(d);
        }
        #[cfg(target_os = "linux")]
        let loaded_explicitly = load_linux_modules(&api, config);
        #[cfg(not(target_os = "linux"))]
        let loaded_explicitly = false;
        unsafe {
            if !loaded_explicitly {
                (api.obs_load_all_modules)();
            }
            (api.obs_post_load_modules)();
        }
        overlay::register(&api);

        let collect = |f: unsafe extern "C" fn(usize, *mut *const c_char) -> bool| {
            let mut v = Vec::new();
            let mut i = 0;
            let mut id: *const c_char = std::ptr::null();
            while unsafe { f(i, &mut id) } {
                if let Some(s) = unsafe { from_c(id) } {
                    v.push(s);
                }
                i += 1;
            }
            v
        };
        let input_types = collect(api.obs_enum_input_types);
        let encoder_types = collect(api.obs_enum_encoder_types);
        let output_types = collect(api.obs_enum_output_types);

        let name = cstr("Program").map_err(|e| shutdown_on_err(fail(e.to_string())))?;
        let scene = unsafe { (api.obs_scene_create)(name.as_ptr()) };
        if scene.is_null() {
            return Err(shutdown_on_err(fail("libobs could not create the program scene.".into())));
        }
        let transition = {
            let d = unsafe { (api.obs_data_create)() };
            let (id, tname) = (cstr("fade_transition").unwrap_or_default(), cstr("program-transition").unwrap_or_default());
            let t = unsafe { (api.obs_source_create_private)(id.as_ptr(), tname.as_ptr(), d) };
            unsafe { (api.obs_data_release)(d) };
            t
        };
        if transition.is_null() {
            unsafe { (api.obs_scene_release)(scene) };
            return Err(shutdown_on_err(fail("libobs could not create the scene transition (obs-transitions plugin missing).".into())));
        }
        unsafe {
            (api.obs_transition_set)(transition, (api.obs_scene_get_source)(scene));
            (api.obs_set_output_source)(0, transition);
        }

        tracing::info!(
            %version,
            inputs = input_types.len(),
            encoders = encoder_types.len(),
            outputs = output_types.len(),
            "libobs engine started"
        );
        let v = &profile.video;
        Ok(ObsEngine {
            inner: Mutex::new(Inner {
                api,
                _x11: x11,
                version,
                input_types,
                encoder_types,
                output_types,
                scene,
                transition,
                transition_spec: TransitionSpec::default(),
                program_keys: Vec::new(),
                program: None,
                studio: None,
                studio_program: None,
                profile: profile.clone(),
                recording: None,
                replay: None,
                cache: HashMap::new(),
                meters: HashMap::new(),
                audio_items: Vec::new(),
                speakers: audio_info(profile).speakers as usize,
                audio_channels: vec![],
                canvas: (v.base_width, v.base_height),
                output: (v.output_width, v.output_height),
                preview: None,
                outputs: outputs::Outputs::default(),
                overlays: overlay::Overlays::default(),
                pace: pace::Pace::default(),
                notify: None,
                sounds: Vec::new(),
            }),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Number of live sources held for reuse (diagnostics and tests).
    pub fn live_source_count(&self) -> usize {
        self.lock().cache.len()
    }

    /// Input type ids registered by loaded plugins (diagnostics).
    pub fn input_types(&self) -> Vec<String> {
        self.lock().input_types.clone()
    }
}

/// Linux: open the allowlisted plugins one by one instead of letting libobs
/// scan its plugin folder. The scan forks a child per plugin to test for Qt5
/// and that child can deadlock on a GL lock held by the webview's threads at
/// fork time, which froze engine startup. Returns false (scan as before) when
/// the plugin folder cannot be found.
#[cfg(target_os = "linux")]
fn load_linux_modules(api: &Api, config: &ObsConfig) -> bool {
    use std::path::PathBuf;
    let (bin_dir, data_root): (PathBuf, Option<String>) = match (&config.plugin_bin_dir, &config.plugin_data_dir) {
        (Some(b), d) => (b.clone(), d.clone()),
        _ => {
            // Plugins live next to the libobs actually loaded: <libdir>/obs-plugins
            // and <prefix>/share/obs/obs-plugins/<name>.
            let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
            let Some(lib) = maps.lines().filter_map(|l| l.split_whitespace().nth(5)).find(|p| p.contains("/libobs.so")).map(PathBuf::from) else {
                return false;
            };
            let Some(libdir) = lib.parent() else { return false };
            let s = libdir.to_string_lossy();
            let prefix = s.find("/lib").map(|i| s[..i].to_string()).unwrap_or_default();
            (libdir.join("obs-plugins"), Some(format!("{prefix}/share/obs/obs-plugins/%module%")))
        }
    };
    let mut opened = 0;
    for name in platform::MODULE_ALLOWLIST {
        let bin = bin_dir.join(format!("{name}.so"));
        if !bin.is_file() {
            continue;
        }
        let data = data_root.as_deref().map(|d| d.replace("%module%", name)).unwrap_or_default();
        let (Ok(b), Ok(d)) = (cstr(&bin.to_string_lossy()), cstr(&data)) else { continue };
        let mut module: Ptr = std::ptr::null_mut();
        let code = unsafe { (api.obs_open_module)(&mut module, b.as_ptr(), d.as_ptr()) };
        if code != 0 || module.is_null() {
            tracing::warn!(module = name, code, "plugin could not be opened");
            continue;
        }
        if unsafe { (api.obs_init_module)(module) } {
            opened += 1;
        } else {
            tracing::warn!(module = name, "plugin failed to initialise");
        }
    }
    tracing::info!(dir = %bin_dir.display(), opened, "plugins loaded");
    opened > 0
}

fn audio_info(p: &ProfileSettings) -> ffi::obs_audio_info {
    ffi::obs_audio_info {
        samples_per_sec: match p.audio.sample_rate {
            SampleRate::Hz44100 => 44_100,
            SampleRate::Hz48000 => 48_000,
        },
        speakers: match p.audio.channels {
            ChannelLayout::Mono => ffi::SPEAKERS_MONO,
            ChannelLayout::Stereo => ffi::SPEAKERS_STEREO,
        },
    }
}

/// `rate`: frames per second as a fraction; lower than the profile's while
/// nothing is recorded or streamed (see `pace`).
pub(crate) fn reset_video(api: &Api, p: &ProfileSettings, rate: (u32, u32)) -> CoreResult<()> {
    let module = cstr(platform::GRAPHICS_MODULE)?;
    let mut ovi = video_info(&module, p, rate);
    match unsafe { (api.obs_reset_video)(&mut ovi) } {
        0 => Ok(()),
        -2 => Err(CoreError::Engine("This graphics adapter does not support the requested video settings.".into())),
        -3 => Err(CoreError::Engine("libobs rejected the video settings as invalid.".into())),
        -4 => Err(CoreError::Conflict("Video settings cannot change while an output is active.".into())),
        -5 => Err(CoreError::Engine(format!("The graphics module {} was not found.", platform::GRAPHICS_MODULE))),
        code => Err(CoreError::Engine(format!("libobs could not start video (code {code}). Check that graphics drivers are installed."))),
    }
}

/// `module` must outlive the returned struct's use.
fn video_info(module: &CString, p: &ProfileSettings, (num, den): (u32, u32)) -> ffi::obs_video_info {
    let v = &p.video;
    ffi::obs_video_info {
        graphics_module: module.as_ptr(),
        fps_num: num,
        fps_den: den,
        base_width: v.base_width,
        base_height: v.base_height,
        output_width: v.output_width,
        output_height: v.output_height,
        output_format: match v.color_format {
            ColorFormat::Nv12 => ffi::VIDEO_FORMAT_NV12,
            ColorFormat::I420 => ffi::VIDEO_FORMAT_I420,
            ColorFormat::I444 => ffi::VIDEO_FORMAT_I444,
            ColorFormat::P010 => ffi::VIDEO_FORMAT_P010,
        },
        adapter: 0,
        gpu_conversion: true,
        colorspace: match v.color_space {
            ColorSpace::Srgb => ffi::VIDEO_CS_SRGB,
            ColorSpace::Rec709 => ffi::VIDEO_CS_709,
            ColorSpace::Rec2100Pq => ffi::VIDEO_CS_2100_PQ,
            ColorSpace::Rec2100Hlg => ffi::VIDEO_CS_2100_HLG,
        },
        range: match v.color_range {
            ColorRange::Limited => ffi::VIDEO_RANGE_PARTIAL,
            ColorRange::Full => ffi::VIDEO_RANGE_FULL,
        },
        scale_type: match v.scale_filter {
            ScaleFilter::Bilinear => ffi::OBS_SCALE_BILINEAR,
            ScaleFilter::Bicubic => ffi::OBS_SCALE_BICUBIC,
            ScaleFilter::Lanczos => ffi::OBS_SCALE_LANCZOS,
            ScaleFilter::Area => ffi::OBS_SCALE_AREA,
        },
    }
}

impl Inner {
    fn first_available<'a>(&self, ids: &[&'a str], pool: &[String]) -> Option<&'a str> {
        ids.iter().copied().find(|id| pool.iter().any(|t| t == id))
    }

    fn hardware_encoders(&self) -> Vec<String> {
        self.video_encoders().into_iter().filter(|e| !platform::SOFTWARE_VIDEO_ENCODERS.contains(&e.as_str())).collect()
    }

    fn video_encoders(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .encoder_types
            .iter()
            .filter(|id| {
                let c = cstr(id).ok();
                // 1 = OBS_ENCODER_VIDEO
                c.map(|c| unsafe { (self.api.obs_get_encoder_type)(c.as_ptr()) } == 1).unwrap_or(false)
            })
            .cloned()
            .collect();
        let rank = |id: &String| platform::VIDEO_ENCODER_PREFERENCE.iter().position(|p| p == id).unwrap_or(usize::MAX);
        v.sort_by_key(rank);
        v
    }

    fn has_input(&self, kind: DeviceKind) -> bool {
        self.first_available(platform::input(kind).ids, &self.input_types).is_some()
    }

    fn data(&self) -> Data<'_> {
        Data { api: &self.api, ptr: unsafe { (self.api.obs_data_create)() } }
    }

    fn create_source(&self, id: &str, name: &str, settings: &Data<'_>) -> CoreResult<Ptr> {
        let (cid, cname) = (cstr(id)?, cstr(name)?);
        let src = unsafe { (self.api.obs_source_create)(cid.as_ptr(), cname.as_ptr(), settings.ptr, std::ptr::null_mut()) };
        if src.is_null() {
            Err(CoreError::Engine(format!("libobs could not create a \"{id}\" source.")))
        } else {
            Ok(src)
        }
    }

    fn add_video(&self, scene: Ptr, src: Ptr, t: &Transform, visible: bool) -> CoreResult<()> {
        let item = unsafe { (self.api.obs_scene_add)(scene, src) };
        if item.is_null() {
            return Err(CoreError::Engine("libobs could not add the source to the scene.".into()));
        }
        let crop = ffi::obs_sceneitem_crop {
            left: t.crop_left as i32,
            top: t.crop_top as i32,
            right: t.crop_right as i32,
            bottom: t.crop_bottom as i32,
        };
        unsafe {
            (self.api.obs_sceneitem_set_crop)(item, &crop);
            (self.api.obs_sceneitem_set_rot)(item, t.rotation);
            if t.fit {
                let bounds = vec2 { x: self.canvas.0 as f32, y: self.canvas.1 as f32 };
                (self.api.obs_sceneitem_set_pos)(item, &vec2 { x: 0.0, y: 0.0 });
                (self.api.obs_sceneitem_set_scale)(item, &vec2 { x: 1.0, y: 1.0 });
                (self.api.obs_sceneitem_set_bounds_type)(item, ffi::OBS_BOUNDS_SCALE_INNER);
                (self.api.obs_sceneitem_set_bounds)(item, &bounds);
            } else {
                (self.api.obs_sceneitem_set_bounds_type)(item, ffi::OBS_BOUNDS_NONE);
                (self.api.obs_sceneitem_set_pos)(item, &vec2 { x: t.x, y: t.y });
                (self.api.obs_sceneitem_set_scale)(item, &vec2 { x: t.scale_x, y: t.scale_y });
            }
            (self.api.obs_sceneitem_set_visible)(item, visible);
        }
        Ok(())
    }

    /// Removes audio routing; sources stay cached.
    fn detach_program(&mut self) {
        unsafe {
            for (ch, _) in self.audio_channels.drain(..) {
                (self.api.obs_set_output_source)(ch, std::ptr::null_mut());
            }
        }
    }

    fn play_sound(&mut self, path: &str, volume: f32, route: Monitoring) -> CoreResult<()> {
        self.reap_sounds(false);
        let ch = SOUND_CHANNELS.clone().find(|c| !self.sounds.iter().any(|(used, _, _)| used == c)).ok_or_else(|| CoreError::Engine("Too many sounds are playing at once.".into()))?;
        let id = self.first_available(platform::MEDIA_SOURCE_IDS, &self.input_types).ok_or_else(|| CoreError::Engine("Media source plugin (obs-ffmpeg) missing.".into()))?;
        let d = self.data();
        d.bool("is_local_file", true)?.str("local_file", path)?.bool("looping", false)?.bool("restart_on_activate", true)?.bool("close_when_inactive", true)?;
        let (cid, cname) = (cstr(id)?, cstr("Rogue Studio sound")?);
        let src = unsafe { (self.api.obs_source_create_private)(cid.as_ptr(), cname.as_ptr(), d.ptr) };
        if src.is_null() {
            return Err(CoreError::Engine("The sound could not be opened.".into()));
        }
        unsafe {
            (self.api.obs_source_set_volume)(src, volume.clamp(0.0, 1.0));
            (self.api.obs_source_set_audio_mixers)(src, 0x3F);
            (self.api.obs_source_set_monitoring_type)(
                src,
                match route {
                    Monitoring::Off => 0,
                    Monitoring::MonitorOnly => 1,
                    Monitoring::MonitorAndOutput => 2,
                },
            );
            // Being on an output channel activates the source, which starts it.
            (self.api.obs_set_output_source)(ch, src);
        }
        drop(d);
        self.sounds.push((ch, src, std::time::Instant::now()));
        Ok(())
    }

    /// Frees sounds that ended (or never started), or all of them.
    fn reap_sounds(&mut self, all: bool) {
        // obs_media_state: 0 none, 5 stopped, 6 ended, 7 error.
        let api = &self.api;
        self.sounds.retain(|(ch, src, at)| {
            let state = unsafe { (api.obs_source_media_get_state)(*src) };
            let done = all || matches!(state, 6 | 7) || (matches!(state, 0 | 5) && at.elapsed().as_secs() >= 3);
            if done {
                unsafe {
                    (api.obs_set_output_source)(*ch, std::ptr::null_mut());
                    (api.obs_source_release)(*src);
                }
            }
            !done
        });
    }

    fn clear_program(&mut self) {
        self.reap_sounds(true);
        self.detach_program();
        for (_, m) in self.meters.drain() {
            m.destroy(&self.api);
        }
        for (_, src) in self.cache.drain() {
            self.overlays.forget(src);
            unsafe { (self.api.obs_source_release)(src) };
        }
        self.audio_items.clear();
    }

    /// Routes these sources to the output. One that's playing already goes on
    /// without a gap, also when the scene changes.
    fn route_audio(&mut self, wanted: &[(String, Ptr)]) -> CoreResult<()> {
        let api = &self.api;
        self.audio_channels.retain(|(ch, key)| {
            let stays = wanted.iter().any(|(k, _)| k == key);
            if !stays {
                unsafe { (api.obs_set_output_source)(*ch, std::ptr::null_mut()) };
            }
            stays
        });
        for (key, src) in wanted {
            if self.audio_channels.iter().any(|(_, k)| k == key) {
                continue;
            }
            let Some(ch) = AUDIO_CHANNELS.clone().find(|c| !self.audio_channels.iter().any(|(used, _)| used == c)) else {
                return Err(CoreError::Engine(format!("This scene has more than {} sounds at once; the last ones stay silent.", AUDIO_CHANNELS.len())));
            };
            unsafe { (self.api.obs_set_output_source)(ch, *src) };
            self.audio_channels.push((ch, key.clone()));
        }
        Ok(())
    }

    fn apply_audio(&mut self, key: &str, src: Ptr, props: &rogue_studio_core::media::AudioProps) {
        unsafe {
            (self.api.obs_source_set_audio_mixers)(src, props.tracks as u32);
            (self.api.obs_source_set_volume)(src, props.multiplier());
            (self.api.obs_source_set_muted)(src, props.muted);
            (self.api.obs_source_set_monitoring_type)(
                src,
                match props.monitoring {
                    Monitoring::Off => 0,
                    Monitoring::MonitorOnly => 1,
                    Monitoring::MonitorAndOutput => 2,
                },
            );
        }
        if !self.meters.contains_key(key)
            && let Some(m) = meter::Meter::attach(&self.api, src)
        {
            self.meters.insert(key.to_string(), m);
        }
    }

    fn build_source(&self, spec: &SourceSpec, name: &str) -> CoreResult<Ptr> {
        match spec {
            SourceSpec::ColorFill { rgba } => {
                let id = self.first_available(platform::COLOR_SOURCE_IDS, &self.input_types).ok_or_else(|| CoreError::Engine("Colour source plugin missing.".into()))?;
                // libobs stores colours as 0xAABBGGRR.
                let [r, g, b, a] = rgba.to_be_bytes();
                let abgr = u32::from_be_bytes([a, b, g, r]);
                let d = self.data();
                d.int("color", abgr as i64)?.int("width", self.canvas.0 as i64)?.int("height", self.canvas.1 as i64)?;
                self.create_source(id, name, &d)
            }
            SourceSpec::Display { device_id } => self.create_device_source(DeviceKind::Display, device_id.as_deref(), name),
            SourceSpec::Camera { device_id } => self.create_device_source(DeviceKind::Camera, Some(device_id), name),
            SourceSpec::Image { path } => {
                let id = self.first_available(platform::IMAGE_SOURCE_IDS, &self.input_types).ok_or_else(|| CoreError::Engine("Image source plugin missing.".into()))?;
                let d = self.data();
                d.str("file", path)?;
                self.create_source(id, name, &d)
            }
            SourceSpec::MediaFile { path, looping } => {
                let id = self.first_available(platform::MEDIA_SOURCE_IDS, &self.input_types).ok_or_else(|| CoreError::Engine("Media source plugin (obs-ffmpeg) missing.".into()))?;
                let d = self.data();
                d.bool("is_local_file", true)?.str("local_file", path)?.bool("looping", *looping)?.bool("restart_on_activate", true)?;
                self.create_source(id, name, &d)
            }
            SourceSpec::Microphone { device_id } => {
                self.create_device_source(DeviceKind::Microphone, Some(device_id.as_deref().unwrap_or("default")), name)
            }
            SourceSpec::DesktopAudio { device_id } => {
                self.create_device_source(DeviceKind::AudioOutput, Some(device_id.as_deref().unwrap_or("default")), name)
            }
            SourceSpec::GameCapture { window, capture_cursor } => {
                if !self.input_types.iter().any(|t| t == platform::GAME_CAPTURE_ID) {
                    return Err(CoreError::Engine("Game capture works on Windows only. On this computer, use Window capture or Display capture.".into()));
                }
                let d = self.data();
                match window {
                    None => d.str("capture_mode", "any_fullscreen")?,
                    // Match by executable: game window titles change.
                    Some(w) => d.str("capture_mode", "window")?.str("window", w)?.int("priority", platform::WINDOW_PRIORITY_EXE)?,
                };
                d.bool("capture_cursor", *capture_cursor)?.bool("anti_cheat_hook", true)?.bool("capture_overlays", false)?.bool("allow_transparency", false)?;
                self.create_source(platform::GAME_CAPTURE_ID, name, &d)
            }
            SourceSpec::WindowCapture { window, capture_cursor } => {
                let map = platform::input(DeviceKind::Window);
                let id = self.first_available(map.ids, &self.input_types).ok_or_else(|| CoreError::Engine("The window capture plugin is missing.".into()))?;
                let d = self.data();
                platform::window_capture_settings(window, *capture_cursor, &mut |k, v| match v {
                    platform::Setting::Str(s) => d.str(k, s).map(|_| ()),
                    platform::Setting::Int(n) => d.int(k, n).map(|_| ()),
                    platform::Setting::Bool(b) => d.bool(k, b).map(|_| ()),
                })?;
                self.create_source(id, name, &d)
            }
            SourceSpec::ApplicationAudio { window } => {
                if !self.input_types.iter().any(|t| t == platform::APP_AUDIO_ID) {
                    return Err(CoreError::Engine("Application audio needs Windows 10 (version 2004) or later.".into()));
                }
                let d = self.data();
                d.str("window", window)?.int("priority", platform::WINDOW_PRIORITY_EXE)?;
                self.create_source(platform::APP_AUDIO_ID, name, &d)
            }
            SourceSpec::Browser { url, css, width, height, close_when_hidden } => {
                if !self.input_types.iter().any(|t| t == platform::BROWSER_ID) {
                    return Err(CoreError::Engine("Web pages aren't available in this version of Rogue Studio.".into()));
                }
                let d = self.data();
                // obs-browser's own default makes the page see-through; a
                // person's CSS comes on top. The page may not steer or read
                // anything of the program (level 0).
                d.str("url", url.trim())?
                    .str("css", &format!("body {{ background-color: rgba(0, 0, 0, 0); margin: 0px auto; overflow: hidden; }}\n{css}"))?
                    .int("width", *width as i64)?
                    .int("height", *height as i64)?
                    .bool("shutdown", *close_when_hidden)?
                    .bool("reroute_audio", true)?
                    .int("webpage_control_level", 0)?;
                self.create_source(platform::BROWSER_ID, name, &d)
            }
            SourceSpec::Overlay { overlay_id } => {
                let d = self.data();
                d.str(overlay::SETTING, overlay_id)?;
                let src = self.create_source(overlay::SOURCE_ID, name, &d)?;
                self.overlays.add(overlay_id, src);
                Ok(src)
            }
        }
    }

}

/// RAII wrapper for obs_data_t.
struct Data<'a> {
    api: &'a Api,
    ptr: Ptr,
}

impl Data<'_> {
    fn str(&self, k: &str, v: &str) -> CoreResult<&Self> {
        let (k, v) = (cstr(k)?, cstr(v)?);
        unsafe { (self.api.obs_data_set_string)(self.ptr, k.as_ptr(), v.as_ptr()) };
        Ok(self)
    }
    fn int(&self, k: &str, v: i64) -> CoreResult<&Self> {
        let k = cstr(k)?;
        unsafe { (self.api.obs_data_set_int)(self.ptr, k.as_ptr(), v) };
        Ok(self)
    }
    fn dbl(&self, k: &str, v: f64) -> CoreResult<&Self> {
        let k = cstr(k)?;
        unsafe { (self.api.obs_data_set_double)(self.ptr, k.as_ptr(), v) };
        Ok(self)
    }
    fn bool(&self, k: &str, v: bool) -> CoreResult<&Self> {
        let k = cstr(k)?;
        unsafe { (self.api.obs_data_set_bool)(self.ptr, k.as_ptr(), v) };
        Ok(self)
    }
}

impl Drop for Data<'_> {
    fn drop(&mut self) {
        unsafe { (self.api.obs_data_release)(self.ptr) };
    }
}

impl MediaEngine for ObsEngine {
    fn status(&self) -> EngineStatus {
        let i = self.lock();
        let has_out = |id: &str| i.output_types.iter().any(|t| t == id);
        EngineStatus {
            engine_id: "libobs".into(),
            engine_name: format!("libobs {}", i.version),
            version: Some(i.version.clone()),
            license: Some("GPL-2.0-or-later".into()),
            state: EngineState::Ready,
            capabilities: EngineCapabilities {
                camera_capture: i.has_input(DeviceKind::Camera),
                display_capture: i.has_input(DeviceKind::Display),
                window_capture: i.has_input(DeviceKind::Window),
                game_capture: i.input_types.iter().any(|t| t == platform::GAME_CAPTURE_ID),
                audio_input: i.has_input(DeviceKind::Microphone),
                audio_output_capture: i.has_input(DeviceKind::AudioOutput),
                application_audio_capture: i.input_types.iter().any(|t| t == platform::APP_AUDIO_ID),
                browser: i.input_types.iter().any(|t| t == platform::BROWSER_ID),
                rtmp_output: has_out("rtmp_output"),
                recording: has_out("ffmpeg_muxer"),
                replay_buffer: has_out("replay_buffer"),
                hardware_encoders: i.hardware_encoders(),
                video_encoders: i.video_encoders(),
            },
        }
    }

    fn list_devices(&self, kind: DeviceKind) -> CoreResult<Vec<Device>> {
        let i = self.lock();
        let map = platform::input(kind);
        let id = i.first_available(map.ids, &i.input_types).ok_or_else(|| {
            CoreError::Engine(format!("No capture plugin for this device type is installed (looked for {}).", map.ids.join(", ")))
        })?;
        let cid = cstr(id)?;
        let probe_name = cstr("device-probe")?;
        let prop_name = cstr(map.device_property)?;
        let api = &i.api;
        let mut out = Vec::new();
        unsafe {
            // Plugins build device lists from a live instance (as OBS's own
            // UI does); a private source never reaches the output.
            let probe = (api.obs_source_create_private)(cid.as_ptr(), probe_name.as_ptr(), std::ptr::null_mut());
            if probe.is_null() {
                return Err(CoreError::Engine(format!("The \"{id}\" plugin could not be started to list devices.")));
            }
            let props = (api.obs_source_properties)(probe);
            if props.is_null() {
                (api.obs_source_release)(probe);
                return Err(CoreError::Engine(format!("The \"{id}\" plugin did not report any properties.")));
            }
            let prop = (api.obs_properties_get)(props, prop_name.as_ptr());
            if !prop.is_null() {
                let fmt = (api.obs_property_list_format)(prop);
                for idx in 0..(api.obs_property_list_item_count)(prop) {
                    if (api.obs_property_list_item_disabled)(prop, idx) {
                        continue;
                    }
                    let name = from_c((api.obs_property_list_item_name)(prop, idx)).unwrap_or_default();
                    let dev_id = match fmt {
                        ffi::OBS_COMBO_FORMAT_INT => Some((api.obs_property_list_item_int)(prop, idx).to_string()),
                        ffi::OBS_COMBO_FORMAT_STRING => from_c((api.obs_property_list_item_string)(prop, idx)),
                        _ => None,
                    };
                    if let Some(dev_id) = dev_id.filter(|d| !d.is_empty()) {
                        let is_default = dev_id == "default" || (map.device_is_int && dev_id == "0");
                        out.push(Device { id: dev_id, name, kind, is_default });
                    }
                }
            }
            (api.obs_properties_destroy)(props);
            (api.obs_source_release)(probe);
        }
        Ok(out)
    }

    fn apply_profile(&self, settings: &ProfileSettings) -> CoreResult<()> {
        settings.validate()?;
        let mut i = self.lock();
        if i.outputs.any_active(&i.api) {
            return Err(CoreError::Conflict("Stop the stream before changing video settings.".into()));
        }
        if i.recording.is_some() || i.replay.is_some() {
            return Err(CoreError::Conflict("Stop recording and the replay buffer before changing video settings.".into()));
        }
        let studio = i.studio_program.clone();
        i.drop_studio_view();
        // Raw-video consumers (the preview) count as "video active", which
        // blocks a reset: pause the preview around it.
        let had_preview = i.preview.take().map(|p| p.stop()).is_some();
        let old = std::mem::replace(&mut i.profile, settings.clone());
        let canvas = i.canvas;
        let result = reset_video(&i.api, settings, i.rate());
        if result.is_ok() {
            let v = &settings.video;
            i.canvas = (v.base_width, v.base_height);
            i.output = (v.output_width, v.output_height);
        } else {
            i.profile = old;
        }
        if i.canvas != canvas {
            i.lay_out_again();
        }
        if had_preview {
            i.start_preview();
        }
        if let Some(program) = studio {
            let _ = i.set_studio(Some(&program));
        }
        result
    }

    fn set_program(&self, program: &ProgramSpec) -> CoreResult<()> {
        self.lock().show_program(program, false)
    }

    fn transition_to(&self, program: &ProgramSpec) -> CoreResult<()> {
        self.lock().show_program(program, true)
    }

    fn layer_sizes(&self, program: &ProgramSpec) -> Vec<LayerSize> {
        let i = self.lock();
        let size = |item: &ProgramItem| {
            let src = *i.cache.get(&studio::source_key(&item.source, &item.filters))?;
            // SAFETY: sources in the cache are alive while the lock is held.
            let (width, height) = unsafe { ((i.api.obs_source_get_width)(src), (i.api.obs_source_get_height)(src)) };
            (width > 0 && height > 0).then(|| LayerSize { id: item.id.clone(), width, height })
        };
        program.items.iter().filter(|x| !x.source.is_audio()).filter_map(size).collect()
    }

    fn set_transition(&self, transition: &TransitionSpec) -> CoreResult<()> {
        self.lock().set_transition_spec(transition)
    }

    fn push_overlay_frame(&self, overlay_id: &str, picture: &OverlayPicture) {
        self.lock().overlays.push(overlay_id, picture);
    }

    fn active_overlays(&self) -> Vec<String> {
        self.lock().overlays.active()
    }

    fn play_sound(&self, path: &str, volume: f32, route: Monitoring) -> CoreResult<()> {
        self.lock().play_sound(path, volume, route)
    }

    fn sounds_playing(&self) -> usize {
        let mut i = self.lock();
        i.reap_sounds(false);
        i.sounds.len()
    }

    fn forget_overlay(&self, overlay_id: &str) {
        self.lock().overlays.drop_frame(overlay_id);
    }

    fn set_studio_preview(&self, program: Option<&ProgramSpec>) -> CoreResult<()> {
        self.lock().set_studio(program)
    }

    fn preview_feed(&self, studio: bool) -> Option<Arc<PreviewFeed>> {
        let i = self.lock();
        if studio { i.studio.as_ref()?.preview.as_ref().map(|p| p.feed()) } else { i.preview.as_ref().map(|p| p.feed()) }
    }

    fn settle(&self) -> bool {
        self.lock().settle()
    }

    fn picture_in_use(&self) -> bool {
        !self.lock().pace.resting
    }

    fn on_layers_changed(&self, notify: Arc<dyn Fn() + Send + Sync>) {
        self.lock().notify = Some(notify);
    }

    fn start_recording(&self, request: &RecordingRequest) -> CoreResult<()> {
        self.lock().start_recording(request)
    }

    fn stop_recording(&self) -> CoreResult<()> {
        self.lock().release_recording();
        Ok(())
    }

    fn recording_stats(&self) -> RecordingStats {
        self.lock().recording_stats()
    }

    fn start_replay_buffer(&self, request: &ReplayRequest) -> CoreResult<()> {
        self.lock().start_replay(request)
    }

    fn stop_replay_buffer(&self) -> CoreResult<()> {
        self.lock().release_replay();
        Ok(())
    }

    fn save_replay(&self) -> CoreResult<()> {
        self.lock().save_replay()
    }

    fn replay_status(&self) -> ReplayStatus {
        self.lock().replay_status()
    }

    fn start_stream(&self, target: &StreamTarget, enc: &StreamEncoding) -> CoreResult<()> {
        self.lock().start_output(TEST_OUTPUT, target, enc, Reconnect::default())
    }

    fn start_output(&self, id: &str, target: &StreamTarget, enc: &StreamEncoding, reconnect: Reconnect) -> CoreResult<()> {
        if id.is_empty() || id == TEST_OUTPUT {
            return Err(CoreError::validation("Invalid output id."));
        }
        self.lock().start_output(id, target, enc, reconnect)
    }

    fn stop_output(&self, id: &str) -> CoreResult<()> {
        self.lock().stop_output(id);
        Ok(())
    }

    fn output_stats(&self, id: &str) -> CoreResult<OutputStats> {
        Ok(self.lock().output_stats(id))
    }

    fn set_preview(&self, enabled: bool) -> CoreResult<()> {
        let mut i = self.lock();
        if enabled {
            i.wake();
            i.start_preview();
        } else {
            if let Some(p) = i.preview.take() {
                p.stop();
            }
            // Both previews share one page; Studio mode itself stays on.
            if let Some(p) = i.studio.as_mut().and_then(|s| s.preview.take()) {
                p.stop();
            }
        }
        Ok(())
    }

    fn audio_levels(&self) -> Vec<AudioLevel> {
        let mut i = self.lock();
        // Microphones and desktop audio have meters without a picture.
        if i.pace.sounding {
            i.pace.meters_read = Some(std::time::Instant::now());
            i.wake();
        }
        i.audio_items
            .iter()
            .filter_map(|(id, key, muted)| {
                let (peak_db, magnitude_db) = i.meters.get(key)?.read(i.speakers);
                Some(AudioLevel { id: id.clone(), muted: *muted, peak_db, magnitude_db })
            })
            .collect()
    }

    fn stop_stream(&self) -> CoreResult<()> {
        self.lock().stop_output(TEST_OUTPUT);
        Ok(())
    }

    fn stream_stats(&self) -> CoreResult<OutputStats> {
        Ok(self.lock().output_stats(TEST_OUTPUT))
    }
}

impl Inner {
    fn layers_changed(&self) {
        if let Some(n) = &self.notify {
            n();
        }
    }

    /// Starts whichever previews are missing: the program's and, in Studio
    /// mode, the off-air scene's.
    fn start_preview(&mut self) {
        let every = self.preview_every();
        if self.preview.is_none() {
            self.preview = Some(preview::Preview::start(&self.api, preview::Picture::Program, self.canvas, self.output, every));
        }
        if let Some(s) = &mut self.studio
            && s.preview.is_none()
        {
            let src = unsafe { (self.api.obs_scene_get_source)(s.scene) };
            s.preview = Some(preview::Preview::start(&self.api, preview::Picture::Scene(src), self.canvas, self.output, every));
        }
    }

    fn create_device_source(&self, kind: DeviceKind, device_id: Option<&str>, name: &str) -> CoreResult<Ptr> {
        let map = platform::input(kind);
        let id = self
            .first_available(map.ids, &self.input_types)
            .ok_or_else(|| CoreError::Engine(format!("No capture plugin installed for {kind:?}.")))?;
        let d = self.data();
        if let Some(dev) = device_id {
            if map.device_is_int {
                let n: i64 = dev.parse().map_err(|_| CoreError::validation("Invalid device id."))?;
                d.int(map.device_property, n)?;
            } else {
                d.str(map.device_property, dev)?;
            }
        }
        self.create_source(id, name, &d)
    }
}

impl Drop for ObsEngine {
    fn drop(&mut self) {
        let mut i = self.lock();
        i.notify = None;
        if let Some(p) = i.preview.take() {
            p.stop();
        }
        i.release_recording();
        i.release_replay();
        i.drop_studio_view();
        i.release_all_outputs();
        i.clear_program();
        unsafe {
            (i.api.obs_set_output_source)(0, std::ptr::null_mut());
            (i.api.obs_transition_set)(i.transition, std::ptr::null_mut());
            (i.api.obs_source_release)(i.transition);
            (i.api.obs_scene_release)(i.scene);
            (i.api.obs_shutdown)();
            overlay::unregister();
            (i.api.base_set_log_handler)(None, std::ptr::null_mut());
        }
        drop(i);
        ENGINE_ALIVE.store(false, Ordering::SeqCst);
        tracing::info!("libobs engine shut down");
    }
}

#[cfg(test)]
mod stop_tests {
    use super::stop_reason;

    #[test]
    fn stop_codes_become_specific_messages() {
        assert_eq!(stop_reason(0, None), None);
        assert!(stop_reason(-2, None).unwrap().contains("Could not connect"));
        assert!(stop_reason(-3, None).unwrap().contains("stream key"));
        let with_detail = stop_reason(-4, Some("rtmp://h/app/SECRETKEY failed")).unwrap();
        assert!(!with_detail.contains("SECRETKEY"), "details are redacted: {with_detail}");
    }
}

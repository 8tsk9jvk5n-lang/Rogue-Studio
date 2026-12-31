//! IPC commands. Thin by design: validation and persistence live in
//! `rogue-studio-core`; this layer only adapts types and errors.
//!
//! All commands are `async` so Tauri runs them off the main (UI) thread.

use serde::{Deserialize, Serialize};
use rogue_studio_core::error::ErrorPayload;
use rogue_studio_core::media::{
    AudioLevel, Device, DeviceKind, EngineStatus, LayerSize, OutputStats, RecordingRequest, RecordingState, RecordingStats, ReplayRequest,
    ReplayStatus, SourceSpec, StreamEncoding, StreamTarget,
};
use rogue_studio_core::recordings::{self, RecordingEntry};
use rogue_studio_core::mixer;
use rogue_studio_core::scenes::{self, Collection, CollectionSummary, ItemPatch};
use rogue_studio_core::secrets::SecretString;
use rogue_studio_core::profiles::{self, Profile};
use rogue_studio_core::secrets::{self, SelfTestReport};
use rogue_studio_core::settings::{
    self, AppSettings, AppSettingsPatch, ProfileSettings, ProfileTemplate, TemplateInfo,
};
use rogue_studio_core::system::{HardwareInfo, SystemSnapshot};
use rogue_studio_core::CoreError;
use tauri::State;

use crate::state::{AppPaths, AppState};

type CmdResult<T> = Result<T, ErrorPayload>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
    pub schema_version: Option<i64>,
    pub paths: AppPaths,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub app: AppInfo,
    /// Present when the database could not be opened.
    pub startup_error: Option<ErrorPayload>,
    pub settings: Option<AppSettings>,
    pub profiles: Vec<Profile>,
    pub engine: EngineStatus,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesChanged {
    pub settings: AppSettings,
    pub profiles: Vec<Profile>,
}

fn app_info(state: &AppState) -> AppInfo {
    AppInfo {
        name: "Rogue Studio",
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        schema_version: state.with_db(|db| db.schema_version()).ok(),
        paths: state.paths.clone(),
    }
}

#[tauri::command]
pub async fn get_bootstrap(state: State<'_, AppState>) -> CmdResult<Bootstrap> {
    let engine = state.engine().status();
    if let Some(err) = state.startup_error() {
        return Ok(Bootstrap {
            app: app_info(&state),
            startup_error: Some(err.clone()),
            settings: None,
            profiles: vec![],
            engine,
        });
    }
    let (settings, profiles) = state.with_db(|db| {
        Ok((settings::load_app_settings(db.conn())?, profiles::list(db.conn())?))
    })?;
    Ok(Bootstrap { app: app_info(&state), startup_error: None, settings: Some(settings), profiles, engine })
}

#[tauri::command]
pub async fn update_app_settings(state: State<'_, AppState>, patch: AppSettingsPatch) -> CmdResult<AppSettings> {
    let transition_changed = patch.transition.is_some();
    let s = state.with_db(|db| settings::update_app_settings(db.conn(), patch))?;
    if transition_changed
        && let Err(e) = state.engine().set_transition(&s.transition)
        && e.code() != "engine"
    {
        return Err(ErrorPayload::from(&e));
    }
    Ok(s)
}

#[tauri::command]
pub async fn list_profiles(state: State<'_, AppState>) -> CmdResult<Vec<Profile>> {
    state.with_db(|db| profiles::list(db.conn()))
}

#[tauri::command]
pub async fn create_profile(
    state: State<'_, AppState>,
    name: String,
    template: ProfileTemplate,
) -> CmdResult<Profile> {
    state.with_db(|db| profiles::create(db.conn(), &name, template))
}

#[tauri::command]
pub async fn rename_profile(state: State<'_, AppState>, id: String, name: String) -> CmdResult<Profile> {
    state.with_db(|db| profiles::rename(db.conn(), &id, &name))
}

#[tauri::command]
pub async fn duplicate_profile(state: State<'_, AppState>, id: String, name: String) -> CmdResult<Profile> {
    state.with_db(|db| profiles::duplicate(db.conn(), &id, &name))
}

#[tauri::command]
pub async fn delete_profile(state: State<'_, AppState>, id: String) -> CmdResult<ProfilesChanged> {
    let r = state.with_db(|db| {
        let settings = profiles::delete(db.conn_mut(), &id)?;
        Ok(ProfilesChanged { settings, profiles: profiles::list(db.conn())? })
    })?;
    state.apply_active_profile();
    Ok(r)
}

#[tauri::command]
pub async fn set_active_profile(state: State<'_, AppState>, id: String) -> CmdResult<AppSettings> {
    let s = state.with_db(|db| profiles::set_active(db.conn(), &id))?;
    state.apply_active_profile();
    Ok(s)
}

#[tauri::command]
pub async fn update_profile_settings(
    state: State<'_, AppState>,
    id: String,
    settings: ProfileSettings,
) -> CmdResult<Profile> {
    let p = state.with_db(|db| profiles::update_settings(db.conn(), &id, &settings))?;
    state.apply_active_profile();
    Ok(p)
}

#[tauri::command]
pub async fn list_profile_templates() -> CmdResult<Vec<TemplateInfo>> {
    Ok(settings::templates())
}

#[tauri::command]
pub async fn get_engine_status(state: State<'_, AppState>) -> CmdResult<EngineStatus> {
    Ok(state.engine().status())
}

#[tauri::command]
pub async fn list_devices(state: State<'_, AppState>, kind: DeviceKind) -> CmdResult<Vec<Device>> {
    state.engine().list_devices(kind).map_err(|e| ErrorPayload::from(&e))
}

/// Streams the active scene to one custom RTMP server. Saved,
/// multi-destination streaming is Milestone 4.
/// Deliberately not `Debug`: it carries the stream key.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartStreamRequest {
    pub server_url: String,
    pub stream_key: String,
    pub video_bitrate_kbps: u32,
    pub video_encoder: Option<String>,
}

#[tauri::command]
pub async fn start_stream(state: State<'_, AppState>, request: StartStreamRequest) -> CmdResult<()> {
    let target = StreamTarget { server_url: request.server_url, stream_key: SecretString::new(request.stream_key) };
    let encoding = StreamEncoding {
        video_bitrate_kbps: request.video_bitrate_kbps,
        video_encoder: request.video_encoder.filter(|e| !e.is_empty()),
        ..Default::default()
    };
    let to_payload = |e: CoreError| ErrorPayload::from(&e);
    target.validate().map_err(to_payload)?;
    encoding.validate().map_err(to_payload)?;
    if let Some(w) = state.push_program() {
        tracing::warn!(warning = %w, "streaming with a partly unavailable scene");
    }
    state.engine().start_stream(&target, &encoding).map_err(|e| {
        tracing::warn!(code = e.code(), error = %e, "stream did not start");
        to_payload(e)
    })
}

// ------------------------------------------------------------------ scenes

/// Everything the Studio needs after any scene change.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenesState {
    pub collections: Vec<CollectionSummary>,
    pub collection: Collection,
    pub active_scene_id: String,
    /// Sound that plays in every scene, see `rogue_studio_core::mixer`.
    pub mixer: Vec<scenes::SceneItem>,
    /// Studio mode's off-air scene, when Studio mode is on.
    pub studio_scene_id: Option<String>,
    /// Set when the engine could not build part of the active scene.
    pub engine_warning: Option<String>,
}

fn scenes_state(state: &AppState, push: bool) -> CmdResult<ScenesState> {
    scenes_state_with(state, push, false)
}

/// `push`: send the active scene to the engine (`animate`: with the transition).
/// The Studio-mode preview is refreshed after every change while it is on.
pub(crate) fn scenes_state_with(state: &AppState, push: bool, animate: bool) -> CmdResult<ScenesState> {
    let mut engine_warning = if push { state.push_program_with(animate) } else { None };
    let studio_scene_id = state.studio_scene.lock().unwrap_or_else(|p| p.into_inner()).clone();
    if studio_scene_id.is_some() {
        engine_warning = engine_warning.or(state.push_studio());
    }
    state.with_db(|db| {
        let app = rogue_studio_core::settings::load_app_settings(db.conn())?;
        let cid = app.active_collection_id.ok_or_else(|| CoreError::NotFound("Active scene collection".into()))?;
        let sid = app.active_scene_id.ok_or_else(|| CoreError::NotFound("Active scene".into()))?;
        Ok(ScenesState {
            collections: scenes::list_collections(db.conn())?,
            collection: scenes::load_collection(db.conn(), &cid)?,
            active_scene_id: sid,
            mixer: mixer::list(db.conn())?,
            studio_scene_id: studio_scene_id.clone(),
            engine_warning: engine_warning.clone(),
        })
    })
}

fn active_collection(state: &AppState) -> CmdResult<String> {
    state.with_db(|db| {
        rogue_studio_core::settings::load_app_settings(db.conn())?
            .active_collection_id
            .ok_or_else(|| CoreError::NotFound("Active scene collection".into()))
    })
}

pub(crate) fn is_active_scene(state: &AppState, scene_id: &str) -> bool {
    state
        .with_db(|db| Ok(rogue_studio_core::settings::load_app_settings(db.conn())?.active_scene_id))
        .ok()
        .flatten()
        .is_some_and(|s| s == scene_id)
}

#[tauri::command]
pub async fn get_scenes(state: State<'_, AppState>) -> CmdResult<ScenesState> {
    scenes_state(&state, false)
}

#[tauri::command]
pub async fn create_scene(state: State<'_, AppState>, name: Option<String>) -> CmdResult<ScenesState> {
    let cid = active_collection(&state)?;
    state.with_db(|db| scenes::create_scene(db.conn(), &cid, name.as_deref()))?;
    scenes_state(&state, false)
}

#[tauri::command]
pub async fn rename_scene(state: State<'_, AppState>, id: String, name: String) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::rename_scene(db.conn(), &id, &name))?;
    scenes_state(&state, false)
}

#[tauri::command]
pub async fn duplicate_scene(state: State<'_, AppState>, id: String, name: String) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::duplicate_scene(db.conn_mut(), &id, &name))?;
    scenes_state(&state, false)
}

#[tauri::command]
pub async fn delete_scene(state: State<'_, AppState>, id: String) -> CmdResult<ScenesState> {
    let was_active = is_active_scene(&state, &id);
    state.with_db(|db| scenes::delete_scene(db.conn_mut(), &id))?;
    scenes_state(&state, was_active)
}

#[tauri::command]
pub async fn reorder_scenes(state: State<'_, AppState>, ids: Vec<String>) -> CmdResult<ScenesState> {
    let cid = active_collection(&state)?;
    state.with_db(|db| scenes::reorder_scenes(db.conn_mut(), &cid, &ids))?;
    scenes_state(&state, false)
}

#[tauri::command]
pub async fn set_active_scene(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::set_active_scene(db.conn(), &id))?;
    let r = scenes_state_with(&state, true, true)?;
    crate::automation::scene_changed(&app, &id, None);
    Ok(r)
}

#[tauri::command]
pub async fn add_scene_item(
    state: State<'_, AppState>,
    scene_id: String,
    name: Option<String>,
    source: SourceSpec,
) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::add_item(db.conn(), &scene_id, name.as_deref(), &source))?;
    scenes_state(&state, is_active_scene(&state, &scene_id))
}

/// Puts sound in the mixer for every scene. It isn't a source of one.
#[tauri::command]
pub async fn add_mixer_channels(state: State<'_, AppState>, channels: Vec<mixer::NewChannel>) -> CmdResult<ScenesState> {
    state.with_db(|db| mixer::add(db.conn_mut(), &channels))?;
    scenes_state(&state, true)
}

#[tauri::command]
pub async fn update_scene_item(state: State<'_, AppState>, id: String, patch: ItemPatch) -> CmdResult<ScenesState> {
    // A channel of the mixer changes like a source.
    if state.with_db(|db| mixer::update(db.conn(), &id, &patch))? {
        return scenes_state(&state, true);
    }
    let scene = state.with_db(|db| scenes::update_item(db.conn(), &id, patch))?;
    scenes_state(&state, is_active_scene(&state, &scene))
}

#[tauri::command]
pub async fn remove_scene_item(state: State<'_, AppState>, id: String) -> CmdResult<ScenesState> {
    if state.with_db(|db| mixer::remove(db.conn(), &id))? {
        return scenes_state(&state, true);
    }
    let scene = state.with_db(|db| scenes::remove_item(db.conn(), &id))?;
    scenes_state(&state, is_active_scene(&state, &scene))
}

/// Puts layers in this order (bottom to top) and in these folders.
#[tauri::command]
pub async fn arrange_scene_items(state: State<'_, AppState>, scene_id: String, placed: Vec<scenes::Placed>) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::arrange_items(db.conn_mut(), &scene_id, &placed))?;
    scenes_state(&state, is_active_scene(&state, &scene_id))
}

/// Undo and redo: the scene's sources as they were, bottom to top.
#[tauri::command]
pub async fn restore_scene_items(state: State<'_, AppState>, scene_id: String, items: Vec<scenes::SceneItem>) -> CmdResult<ScenesState> {
    state.with_db(|db| {
        let app = rogue_studio_core::settings::load_app_settings(db.conn())?;
        let collection = app.active_collection_id.ok_or_else(|| CoreError::NotFound("Scene collection".into()))?;
        let now = scenes::load_collection(db.conn(), &collection)?.scenes.into_iter().find(|s| s.id == scene_id).ok_or_else(|| CoreError::NotFound("Scene".into()))?;
        scenes::restore_items(db.conn_mut(), &scene_id, &now.items, &items)
    })?;
    scenes_state(&state, is_active_scene(&state, &scene_id))
}

/// Shows, hides, locks or unlocks a whole folder of layers.
#[tauri::command]
pub async fn update_layer_folder(state: State<'_, AppState>, scene_id: String, folder: String, visible: Option<bool>, locked: Option<bool>) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::update_folder(db.conn(), &scene_id, &folder, visible, locked))?;
    scenes_state(&state, is_active_scene(&state, &scene_id))
}

/// The canvas and the size of every layer's own picture, for the frame around
/// the chosen layer in the preview.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneLayout {
    pub width: u32,
    pub height: u32,
    pub layers: Vec<LayerSize>,
    /// Layers whose file isn't on the computer any more.
    pub missing: Vec<String>,
}

#[tauri::command]
pub async fn get_scene_layout(state: State<'_, AppState>, scene_id: String) -> CmdResult<SceneLayout> {
    let (video, program) = state.with_db(|db| Ok((rogue_studio_core::profiles::active(db.conn())?.settings.video, scenes::program_for_scene(db.conn(), &scene_id)?)))?;
    let files: Vec<_> = program.items.iter().map(|i| (i.id.clone(), i.source.clone())).collect();
    let gone = |s: &SourceSpec| match s {
        SourceSpec::Image { path } | SourceSpec::MediaFile { path, .. } => !std::path::Path::new(path).is_file(),
        _ => false,
    };
    let missing = files.into_iter().filter(|(_, s)| gone(s)).map(|(id, _)| id).collect();
    Ok(SceneLayout { width: video.base_width, height: video.base_height, layers: state.engine().layer_sizes(&program), missing })
}

#[tauri::command]
pub async fn reorder_scene_items(state: State<'_, AppState>, scene_id: String, ids: Vec<String>) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::reorder_items(db.conn_mut(), &scene_id, &ids))?;
    scenes_state(&state, is_active_scene(&state, &scene_id))
}

#[tauri::command]
pub async fn create_collection(state: State<'_, AppState>, name: String) -> CmdResult<ScenesState> {
    state.with_db(|db| {
        let c = scenes::create_collection(db.conn_mut(), &name, false)?;
        scenes::set_active_collection(db.conn(), &c.id)
    })?;
    scenes_state(&state, true)
}

#[tauri::command]
pub async fn rename_collection(state: State<'_, AppState>, id: String, name: String) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::rename_collection(db.conn(), &id, &name))?;
    scenes_state(&state, false)
}

#[tauri::command]
pub async fn delete_collection(state: State<'_, AppState>, id: String) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::delete_collection(db.conn_mut(), &id))?;
    scenes_state(&state, true)
}

#[tauri::command]
pub async fn set_active_collection(state: State<'_, AppState>, id: String) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::set_active_collection(db.conn(), &id))?;
    scenes_state(&state, true)
}

#[tauri::command]
pub async fn stop_stream(state: State<'_, AppState>) -> CmdResult<()> {
    state.engine().stop_stream().map_err(|e| ErrorPayload::from(&e))?;
    state.apply_waiting_profile();
    Ok(())
}

/// Changed settings that are used once nothing is being sent or recorded.
#[tauri::command]
pub async fn profile_waits(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.profile_waits.load(std::sync::atomic::Ordering::SeqCst))
}

#[tauri::command]
pub async fn get_stream_stats(state: State<'_, AppState>) -> CmdResult<OutputStats> {
    state.engine().stream_stats().map_err(|e| ErrorPayload::from(&e))
}

#[tauri::command]
pub async fn get_system_snapshot(state: State<'_, AppState>) -> CmdResult<SystemSnapshot> {
    let m = state
        .monitor
        .as_ref()
        .ok_or_else(|| ErrorPayload::from(&CoreError::System("not supported on this system".into())))?;
    Ok(m.lock().unwrap_or_else(|p| p.into_inner()).snapshot())
}

#[tauri::command]
pub async fn get_hardware_info(state: State<'_, AppState>) -> CmdResult<HardwareInfo> {
    let m = state
        .monitor
        .as_ref()
        .ok_or_else(|| ErrorPayload::from(&CoreError::System("not supported on this system".into())))?;
    Ok(m.lock().unwrap_or_else(|p| p.into_inner()).hardware())
}

#[tauri::command]
pub async fn run_secure_storage_self_test(state: State<'_, AppState>) -> CmdResult<SelfTestReport> {
    let report = secrets::self_test(state.secrets.as_ref());
    if report.ok {
        tracing::info!(backend = %report.backend, "secure storage self-test passed");
    } else {
        tracing::warn!(backend = %report.backend, detail = %report.detail, "secure storage self-test failed");
    }
    Ok(report)
}

#[tauri::command]
pub async fn set_preview(state: State<'_, AppState>, enabled: bool) -> CmdResult<()> {
    state.engine().set_preview(enabled).map_err(|e| ErrorPayload::from(&e))
}

#[tauri::command]
pub async fn set_scene_folder(state: State<'_, AppState>, id: String, folder: Option<String>) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::set_scene_folder(db.conn(), &id, folder.as_deref()))?;
    scenes_state(&state, false)
}

/// Writes a collection to a user-chosen file. Only `.json` files are
/// written, whatever path the frontend sends.
#[tauri::command]
pub async fn export_collection_to_file(state: State<'_, AppState>, id: String, path: String) -> CmdResult<()> {
    let mut path = std::path::PathBuf::from(path);
    if path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) != Some("json".into()) {
        path.set_extension("json");
    }
    if path.is_dir() {
        return Err(ErrorPayload::from(&CoreError::validation("Choose a file name, not a folder.")));
    }
    let json = state.with_db(|db| scenes::export_collection(db.conn(), &id))?;
    std::fs::write(&path, json).map_err(|e| ErrorPayload::from(&CoreError::Io(e)))?;
    tracing::info!(path = %path.display(), "scene collection exported");
    Ok(())
}

#[tauri::command]
pub async fn import_collection_from_file(state: State<'_, AppState>, path: String) -> CmdResult<ScenesState> {
    let path = std::path::PathBuf::from(path);
    let meta = std::fs::metadata(&path).map_err(|e| ErrorPayload::from(&CoreError::Io(e)))?;
    if !meta.is_file() || meta.len() as usize > scenes::MAX_IMPORT_BYTES {
        return Err(ErrorPayload::from(&CoreError::validation("This is not a Rogue Studio scene collection file.")));
    }
    let json = std::fs::read_to_string(&path)
        .map_err(|_| ErrorPayload::from(&CoreError::validation("This file is not readable text.")))?;
    state.with_db(|db| {
        let c = scenes::import_collection(db.conn_mut(), &json)?;
        scenes::set_active_collection(db.conn(), &c.id)
    })?;
    scenes_state(&state, true)
}

#[tauri::command]
pub async fn get_audio_levels(state: State<'_, AppState>) -> CmdResult<Vec<AudioLevel>> {
    Ok(state.engine().audio_levels())
}

// ------------------------------------------------------------ studio mode

#[tauri::command]
pub async fn set_studio_mode(state: State<'_, AppState>, enabled: bool) -> CmdResult<ScenesState> {
    let start = if enabled {
        state.with_db(|db| Ok(settings::load_app_settings(db.conn())?.active_scene_id))?
    } else {
        None
    };
    *state.studio_scene.lock().unwrap_or_else(|p| p.into_inner()) = start;
    if !enabled {
        let _ = state.engine().set_studio_preview(None);
    }
    scenes_state(&state, false)
}

#[tauri::command]
pub async fn set_studio_scene(state: State<'_, AppState>, id: String) -> CmdResult<ScenesState> {
    state.with_db(|db| scenes::program_for_scene(db.conn(), &id))?; // existence check
    *state.studio_scene.lock().unwrap_or_else(|p| p.into_inner()) = Some(id);
    scenes_state(&state, false)
}

/// Sends the Studio-mode preview scene to the program with the transition.
#[tauri::command]
pub async fn studio_transition(app: tauri::AppHandle, state: State<'_, AppState>) -> CmdResult<ScenesState> {
    let scene = state
        .studio_scene
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .ok_or_else(|| ErrorPayload::from(&CoreError::Conflict("Studio mode is off.".into())))?;
    state.with_db(|db| scenes::set_active_scene(db.conn(), &scene))?;
    let r = scenes_state_with(&state, true, true)?;
    crate::automation::scene_changed(&app, &scene, None);
    Ok(r)
}

// ------------------------------------------------------------ recording

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStarted {
    pub path: String,
    pub warning: Option<String>,
}

fn recording_dir(state: &AppState, s: &ProfileSettings) -> CmdResult<std::path::PathBuf> {
    match &s.recording.directory {
        Some(d) => Ok(std::path::PathBuf::from(d)),
        None => state.paths.default_recording_dir.clone().ok_or_else(|| {
            ErrorPayload::from(&CoreError::validation("No default videos folder was found. Choose a recording folder in Settings › Recording."))
        }),
    }
}

#[tauri::command]
pub async fn start_recording(app: tauri::AppHandle, state: State<'_, AppState>) -> CmdResult<RecordingStarted> {
    let r = start_recording_now(&state)?;
    crate::automation::emit(&app, rogue_studio_core::automation::Event::new(rogue_studio_core::automation::EventKind::RecordingStarted));
    Ok(r)
}

pub(crate) fn start_recording_now(state: &AppState) -> CmdResult<RecordingStarted> {
    state.apply_waiting_profile();
    let profile = state.with_db(|db| profiles::active(db.conn()))?;
    let r = &profile.settings.recording;
    let dir = recording_dir(state, &profile.settings)?;
    let warning = recordings::check_destination(&dir, r.low_disk_warning_gb).map_err(|e| ErrorPayload::from(&e))?;
    let path = recordings::unique_path(&dir, &recordings::file_stem(&r.filename_pattern, chrono::Local::now()), recordings::extension(r.container));
    let request = RecordingRequest {
        path: path.clone(),
        container: r.container,
        video_bitrate_kbps: r.video_bitrate_kbps,
        audio_tracks: r.audio_tracks,
        video_encoder: None,
    };
    state.engine().start_recording(&request).map_err(|e| ErrorPayload::from(&e))?;
    let v = &profile.settings.video;
    let fps = serde_json::to_value(v.fps).ok().and_then(|f| f.as_str().map(str::to_string)).unwrap_or_default();
    let id = state.with_db(|db| recordings::start(db.conn(), "recording", &path, r.container, v.output_width, v.output_height, &fps))?;
    *state.current_recording.lock().unwrap_or_else(|p| p.into_inner()) = Some(id);
    Ok(RecordingStarted { path: path.to_string_lossy().into_owned(), warning })
}

#[tauri::command]
pub async fn stop_recording(app: tauri::AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    stop_recording_now(&state)?;
    crate::automation::emit(&app, rogue_studio_core::automation::Event::new(rogue_studio_core::automation::EventKind::RecordingStopped));
    Ok(())
}

pub(crate) fn stop_recording_now(state: &AppState) -> CmdResult<()> {
    state.engine().stop_recording().map_err(|e| ErrorPayload::from(&e))?;
    state.finish_recording(None);
    state.apply_waiting_profile();
    Ok(())
}

#[tauri::command]
pub async fn get_recording_status(state: State<'_, AppState>) -> CmdResult<RecordingStats> {
    let stats = state.engine().recording_stats();
    if let RecordingState::Stopped { error } = &stats.state {
        state.finish_recording(error.as_deref().or(Some("Recording stopped unexpectedly.")));
    }
    Ok(stats)
}

#[tauri::command]
pub async fn list_recordings(state: State<'_, AppState>) -> CmdResult<Vec<RecordingEntry>> {
    state.with_db(|db| recordings::list(db.conn(), 200))
}

#[tauri::command]
pub async fn remove_recording(state: State<'_, AppState>, id: String) -> CmdResult<Vec<RecordingEntry>> {
    state.with_db(|db| {
        recordings::remove(db.conn(), &id)?;
        recordings::list(db.conn(), 200)
    })
}

/// Plays a recording in the computer's own player, or shows it in its folder.
#[tauri::command]
pub async fn open_recording(app: tauri::AppHandle, state: State<'_, AppState>, id: String, in_folder: bool) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let path = state.with_db(|db| recordings::path_of(db.conn(), &id))?;
    if !path.is_file() {
        return Err(ErrorPayload::from(&CoreError::validation("The file isn't there any more. It was moved, renamed or deleted.")));
    }
    let done = if in_folder { app.opener().reveal_item_in_dir(&path) } else { app.opener().open_path(path.to_string_lossy(), None::<&str>) };
    done.map_err(|e| ErrorPayload::from(&CoreError::validation(format!("Your computer couldn't open it: {e}"))))
}

// ------------------------------------------------------------ replay buffer

#[tauri::command]
pub async fn start_replay_buffer(state: State<'_, AppState>) -> CmdResult<ReplayStatus> {
    state.apply_waiting_profile();
    let profile = state.with_db(|db| profiles::active(db.conn()))?;
    let r = &profile.settings.recording;
    let dir = recording_dir(&state, &profile.settings)?;
    recordings::check_destination(&dir, r.low_disk_warning_gb).map_err(|e| ErrorPayload::from(&e))?;
    let request = ReplayRequest { directory: dir, max_seconds: r.replay_seconds, max_mb: r.replay_max_mb, video_bitrate_kbps: r.video_bitrate_kbps };
    state.engine().start_replay_buffer(&request).map_err(|e| ErrorPayload::from(&e))?;
    *state.replay_since.lock().unwrap_or_else(|p| p.into_inner()) = Some(std::time::Instant::now());
    Ok(state.engine().replay_status())
}

#[tauri::command]
pub async fn stop_replay_buffer(state: State<'_, AppState>) -> CmdResult<()> {
    state.engine().stop_replay_buffer().map_err(|e| ErrorPayload::from(&e))?;
    state.apply_waiting_profile();
    Ok(())
}

#[tauri::command]
pub async fn save_replay(state: State<'_, AppState>) -> CmdResult<()> {
    state.engine().save_replay().map_err(|e| ErrorPayload::from(&e))
}

/// Replay status; newly saved files are added to the recording history.
#[tauri::command]
pub async fn get_replay_status(state: State<'_, AppState>) -> CmdResult<ReplayStatus> {
    let status = state.engine().replay_status();
    log_replays(&state, &status);
    Ok(status)
}

pub fn log_replays(state: &AppState, status: &ReplayStatus) {
    let mut logged = state.logged_replays.lock().unwrap_or_else(|p| p.into_inner());
    let fresh: Vec<String> = status.saved.iter().filter(|p| !logged.contains(p)).cloned().collect();
    if fresh.is_empty() {
        return;
    }
    let profile = state.with_db(|db| profiles::active(db.conn())).ok();
    // A buffer that just started holds less than its full length.
    let running_ms = state.replay_since.lock().unwrap_or_else(|p| p.into_inner()).map_or(0, |t| t.elapsed().as_millis() as i64);
    let length_ms = profile.as_ref().map_or(running_ms, |p| running_ms.min(p.settings.recording.replay_seconds as i64 * 1000));
    for path in fresh {
        let (w, h, fps) = profile
            .as_ref()
            .map(|p| (p.settings.video.output_width, p.settings.video.output_height, serde_json::to_value(p.settings.video.fps).ok().and_then(|f| f.as_str().map(str::to_string)).unwrap_or_default()))
            .unwrap_or((0, 0, String::new()));
        let _ = state.with_db(|db| {
            recordings::add_replay(db.conn(), std::path::Path::new(&path), w, h, &fps, length_ms)
        });
        logged.push(path);
    }
}

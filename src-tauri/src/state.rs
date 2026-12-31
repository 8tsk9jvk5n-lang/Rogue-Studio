//! Process-wide application state managed by Tauri.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use serde::Serialize;
use rogue_studio_core::db::Database;
use rogue_studio_core::error::ErrorPayload;
use rogue_studio_core::media::MediaEngine;
use rogue_studio_core::secrets::SecretStore;
use rogue_studio_core::system::SystemMonitor;
use rogue_studio_core::{CoreError, profiles, recordings, scenes};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub database: PathBuf,
    pub log_file: Option<PathBuf>,
    /// OS default for recordings when a profile does not override it.
    pub default_recording_dir: Option<PathBuf>,
}

pub struct AppState {
    /// `Err` when the database could not be opened. The UI shows a recovery
    /// screen instead of crashing; every data command returns this error.
    db: Result<Mutex<Database>, ErrorPayload>,
    /// Swapped from `StartingEngine` to the real engine once libobs is up.
    engine: RwLock<Arc<dyn MediaEngine>>,
    pub secrets: Box<dyn SecretStore>,
    pub monitor: Option<Mutex<SystemMonitor>>,
    pub paths: AppPaths,
    /// Studio mode: the scene shown in the off-air preview, if enabled.
    pub studio_scene: Mutex<Option<String>>,
    /// The active profile's settings changed while something was being sent or
    /// recorded, and still have to reach the engine.
    pub profile_waits: std::sync::atomic::AtomicBool,
    /// History row of the recording in progress.
    pub current_recording: Mutex<Option<String>>,
    /// Replay files already written to history.
    pub logged_replays: Mutex<Vec<String>>,
    /// When the replay buffer started.
    pub replay_since: Mutex<Option<std::time::Instant>>,
}

impl AppState {
    pub fn new(
        paths: AppPaths,
        engine: Arc<dyn MediaEngine>,
        secrets: Box<dyn SecretStore>,
    ) -> Self {
        let db = Database::open(&paths.database)
            .and_then(|mut db| {
                profiles::ensure_initialized(db.conn_mut())?;
                scenes::ensure_initialized(db.conn_mut())?;
                let streams = rogue_studio_core::sessions::close_interrupted(db.conn())?;
                if streams > 0 {
                    tracing::warn!(streams, "live sessions interrupted by a previous crash were closed");
                }
                let closed = recordings::close_interrupted(db.conn())?;
                if closed > 0 {
                    tracing::warn!(closed, "recordings interrupted by a previous crash were closed");
                }
                Ok(db)
            })
            .map(Mutex::new)
            .map_err(|e| {
                tracing::error!(code = e.code(), error = %e, "database unavailable at startup");
                ErrorPayload::from(&e)
            });
        let monitor = match SystemMonitor::new() {
            Ok(m) => Some(Mutex::new(m)),
            Err(e) => {
                tracing::warn!(error = %e, "system monitor unavailable");
                None
            }
        };
        AppState {
            db,
            engine: RwLock::new(engine),
            secrets,
            monitor,
            paths,
            studio_scene: Mutex::new(None),
            profile_waits: std::sync::atomic::AtomicBool::new(false),
            current_recording: Mutex::new(None),
            logged_replays: Mutex::new(Vec::new()),
            replay_since: Mutex::new(None),
        }
    }

    pub fn engine(&self) -> Arc<dyn MediaEngine> {
        self.engine.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Replaces the engine; returns the previous one so the caller decides
    /// where it is dropped (dropping the libobs engine shuts libobs down).
    pub fn set_engine(&self, engine: Arc<dyn MediaEngine>) -> Arc<dyn MediaEngine> {
        std::mem::replace(&mut *self.engine.write().unwrap_or_else(|p| p.into_inner()), engine)
    }

    /// Sends the active scene to the engine. Returns a user-facing warning
    /// when part of the scene could not be built (e.g. a missing camera);
    /// "engine unavailable" is not a warning, the Studio already says so.
    pub fn push_program(&self) -> Option<String> {
        self.push_program_with(false)
    }

    /// `animate`: use the configured transition (scene switches).
    pub fn push_program_with(&self, animate: bool) -> Option<String> {
        let program = self.with_db(|db| {
            let app = rogue_studio_core::settings::load_app_settings(db.conn())?;
            let scene = app.active_scene_id.ok_or_else(|| CoreError::NotFound("Active scene".into()))?;
            scenes::program_for_scene(db.conn(), &scene)
        });
        let engine = self.engine();
        match program.map(|p| if animate { engine.transition_to(&p) } else { engine.set_program(&p) }) {
            Ok(Ok(())) => None,
            Ok(Err(e)) if e.code() == "engine" && matches!(self.engine().status().state, rogue_studio_core::media::EngineState::Ready) => {
                Some(e.to_string())
            }
            Ok(Err(e)) if e.code() != "engine" => Some(e.to_string()),
            Ok(Err(_)) => None,
            Err(e) => Some(e.message),
        }
    }

    /// Rebuilds the Studio-mode preview scene (or clears it).
    pub fn push_studio(&self) -> Option<String> {
        let scene = self.studio_scene.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let program = match &scene {
            Some(id) => match self.with_db(|db| scenes::program_for_scene(db.conn(), id)) {
                Ok(p) => Some(p),
                Err(e) => return Some(e.message),
            },
            None => None,
        };
        self.engine().set_studio_preview(program.as_ref()).err().filter(|e| e.code() != "engine").map(|e| e.to_string())
    }

    /// Closes the history row of a recording that ended.
    pub fn finish_recording(&self, error: Option<&str>) {
        if let Some(id) = self.current_recording.lock().unwrap_or_else(|p| p.into_inner()).take() {
            let _ = self.with_db(|db| recordings::finish(db.conn(), &id, error));
        }
    }

    /// Applies the active profile to the engine. Failures are logged, not
    /// fatal: the profile is saved either way. While something is being sent
    /// or recorded the engine can't change; the profile then waits.
    pub fn apply_active_profile(&self) {
        let Ok(p) = self.with_db(|db| profiles::active(db.conn())) else { return };
        let result = self.engine().apply_profile(&p.settings);
        let waits = matches!(&result, Err(e) if e.code() == "conflict");
        self.profile_waits.store(waits, std::sync::atomic::Ordering::SeqCst);
        if let Err(e) = result
            && e.code() != "engine"
        {
            tracing::warn!(error = %e, waits, "could not apply profile to the media engine");
        }
    }

    /// After an output stopped, and before one starts.
    pub fn apply_waiting_profile(&self) {
        if self.profile_waits.load(std::sync::atomic::Ordering::SeqCst) {
            self.apply_active_profile();
        }
    }

    pub fn startup_error(&self) -> Option<&ErrorPayload> {
        self.db.as_ref().err()
    }

    /// Runs `f` with the database, mapping core errors to IPC payloads.
    pub fn with_db<T>(
        &self,
        f: impl FnOnce(&mut Database) -> Result<T, CoreError>,
    ) -> Result<T, ErrorPayload> {
        let lock = self.db.as_ref().map_err(Clone::clone)?;
        let mut db = lock.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut db).map_err(|e| {
            match &e {
                CoreError::Validation(_) | CoreError::Conflict(_) | CoreError::NotFound(_) => {
                    tracing::debug!(code = e.code(), error = %e, "command rejected")
                }
                _ => tracing::error!(code = e.code(), error = %e, "command failed"),
            }
            ErrorPayload::from(&e)
        })
    }
}

//! Rogue Studio desktop shell: wires the core crate into Tauri.

mod about;
mod automation;
mod backups;
mod bot;
mod stream_info;
mod closing;
mod commands;
mod crash;
mod integrations;
mod live;
mod logging;
mod one;
mod overlays;
mod plugins;
mod power;
mod state;
mod streamdeck;
mod updates;
mod voice;

use std::sync::Arc;

use rogue_studio_core::media::{FailedEngine, MediaEngine, StartingEngine};
use rogue_studio_core::profiles;
use rogue_studio_core::secrets::KeyringStore;
use rogue_studio_core::settings::ProfileSettings;
use rogue_studio_engine_obs::{ObsConfig, ObsEngine, StartError};
use tauri::{Emitter, Manager, RunEvent};

use crate::state::{AppPaths, AppState};

pub const DATABASE_FILE: &str = "rogue-studio.db";
/// Global hotkey that saves the replay buffer.
pub const SAVE_REPLAY_SHORTCUT: &str = "CommandOrControl+Alt+R";

/// Lets the engine go and waits until it has: work that still runs may hold it
/// for a moment, and ending the process in the middle of a picture crashes.
fn shut_down(engine: Arc<dyn rogue_studio_core::media::MediaEngine>) {
    let left = Arc::downgrade(&engine);
    drop(engine);
    let since = std::time::Instant::now();
    while left.strong_count() > 0 {
        if since.elapsed() > std::time::Duration::from_secs(3) {
            tracing::warn!("the media engine was still in use at exit");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// `ROGUE_STUDIO_DATA_DIR` keeps all of Rogue Studio's data in another
/// folder (end-to-end tests, a portable copy). Keychain secrets still go to
/// the system keychain.
fn data_dir_override() -> Option<std::path::PathBuf> {
    std::env::var_os("ROGUE_STUDIO_DATA_DIR").filter(|v| !v.is_empty()).map(std::path::PathBuf::from)
}

/// Where Rogue Studio keeps its database, models, plugins and reports.
pub(crate) fn data_dir(app: &tauri::AppHandle) -> tauri::Result<std::path::PathBuf> {
    match data_dir_override() {
        Some(d) => Ok(d),
        None => app.path().app_data_dir(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    // The updater is only part of builds that carry an update key (release workflow).
    let updater = updates::configured(context.config()).then(|| tauri_plugin_updater::Builder::new().build());
    let mut builder = tauri::Builder::default();
    // A copy with its own data folder may run beside the normal one.
    if data_dir_override().is_none() {
        builder = builder.plugin(one::plugin());
    }
    if let Some(plugin) = updater {
        builder = builder.plugin(plugin);
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            // Global "save replay" hotkey, works while a game has focus.
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let pressed = event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed;
                    if voice::on_shortcut(app, shortcut, pressed) {
                        return;
                    }
                    if !pressed {
                        return;
                    }
                    let replay: tauri_plugin_global_shortcut::Shortcut = SAVE_REPLAY_SHORTCUT.parse().expect("static shortcut");
                    if shortcut.id() != replay.id() {
                        automation::on_shortcut(app, shortcut);
                        return;
                    }
                    if let Some(state) = app.try_state::<AppState>() {
                        let result = state.engine().save_replay();
                        let _ = app.emit("replay-hotkey", result.err().map(|e| e.to_string()));
                    }
                })
                .build(),
        )
        // Serves preview JPEGs at preview://localhost/frame and /studio
        // (http://preview.localhost/… on Windows). Each request waits for a
        // picture the window hasn't had yet, so a still scene costs nothing;
        // `n` ≤ 0 is a new viewer and gets the current one. 204 when none yet.
        .register_asynchronous_uri_scheme_protocol("preview", |ctx, request, responder| {
            let studio = request.uri().path().starts_with("/studio");
            let fresh = request.uri().query().and_then(|q| q.strip_prefix("n=")?.parse::<i64>().ok()).is_none_or(|n| n <= 0);
            let feed = ctx.app_handle().try_state::<AppState>().and_then(|s| s.engine().preview_feed(studio));
            tauri::async_runtime::spawn_blocking(move || {
                let frame = match feed {
                    Some(f) => f.next(fresh, std::time::Duration::from_secs(2)),
                    None => {
                        // Off or restarting: don't let the window ask in a tight loop.
                        std::thread::sleep(std::time::Duration::from_millis(200));
                        None
                    }
                };
                let builder = tauri::http::Response::builder().header("Cache-Control", "no-store");
                let r = match frame {
                    Some(f) => builder.header("Content-Type", "image/jpeg").header("X-Preview-Sequence", f.sequence.to_string()).body(f.jpeg.as_ref().clone()),
                    None => builder.status(204).body(Vec::new()),
                };
                responder.respond(r.unwrap_or_default());
            });
        })
        .on_window_event(|window, event| {
            power::on_window_event(window, event);
            closing::on_window_event(window, event);
        })
        .setup(|app| {
            let resolver = app.path();
            let data_dir = data_dir(app.handle())?;
            let log_dir = if data_dir_override().is_some() {
                data_dir.join("logs")
            } else {
                resolver.app_log_dir().unwrap_or_else(|_| data_dir.join("logs"))
            };
            crash::init(&data_dir, Some(&log_dir.join(logging::LOG_FILE)), resolver.home_dir().ok().as_deref());
            let log_file = logging::init(&log_dir);
            // Crash reports start the log tail at this line (core::crash::SESSION_START_LINE).
            tracing::info!(version = env!("CARGO_PKG_VERSION"), os = std::env::consts::OS, "Rogue Studio starting");

            let obs_config_dir = data_dir.join("obs-config");
            let paths = AppPaths {
                database: data_dir.join(DATABASE_FILE),
                data_dir,
                log_file,
                // Some Linux setups define no Videos folder; fall back to ~/Videos.
                default_recording_dir: resolver.video_dir().ok().or_else(|| resolver.home_dir().ok().map(|h| h.join("Videos"))),
            };
            app.manage(live::LiveState::default());
            app.manage(bot::BotState::default());
            app.manage(overlays::OverlayHub::default());
            app.manage(automation::AutomationState::default());
            app.manage(voice::VoiceState::default());
            app.manage(plugins::PluginsState::default());
            app.manage(integrations::IntegrationsState::default());
            app.manage(streamdeck::DeckState::default());
            app.manage(updates::UpdateState::default());
            app.manage(backups::BackupState::default());
            app.manage(AppState::new(paths, Arc::new(StartingEngine), Box::new(KeyringStore)));
            bot::init(app.handle());
            overlays::init(app.handle());
            automation::init(app.handle());
            voice::init(app.handle());
            plugins::init(app.handle());
            integrations::init(app.handle());
            streamdeck::init(app.handle());
            power::init(app.handle());
            updates::init(app.handle());
            {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                if let Err(e) = app.global_shortcut().register(SAVE_REPLAY_SHORTCUT) {
                    tracing::warn!(error = %e, "save-replay shortcut unavailable (another app may use it)");
                }
            }

            // libobs takes a moment to start; do it off the UI thread and tell
            // the frontend when the engine's state changes.
            let handle = app.handle().clone();
            std::thread::Builder::new().name("engine-start".into()).spawn(move || {
                let state = handle.state::<AppState>();
                let profile = state
                    .with_db(|db| profiles::active(db.conn()))
                    .map(|p| p.settings)
                    .unwrap_or_else(|_| ProfileSettings::default());
                let app_dir = std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                    .unwrap_or_default();
                let config = ObsConfig::detect(&app_dir, obs_config_dir);
                let engine: Arc<dyn MediaEngine> = match ObsEngine::start(&config, &profile) {
                    Ok(e) => Arc::new(e),
                    Err(StartError::NotInstalled(reason)) => {
                        tracing::warn!(%reason, "libobs not available");
                        Arc::new(FailedEngine { not_installed: true, reason })
                    }
                    Err(StartError::Failed(reason)) => {
                        tracing::error!(%reason, "libobs failed to start");
                        Arc::new(FailedEngine { not_installed: false, reason })
                    }
                };
                let bell = handle.state::<overlays::OverlayHub>().bell.clone();
                engine.on_layers_changed(Arc::new(move || bell.ring()));
                let status = engine.status();
                let transition = state.with_db(|db| rogue_studio_core::settings::load_app_settings(db.conn())).map(|s| s.transition);
                if let Ok(t) = transition
                    && let Err(e) = engine.set_transition(&t)
                    && e.code() != "engine"
                {
                    tracing::warn!(error = %e, "saved transition could not be applied");
                }
                state.set_engine(engine);
                if let Some(w) = state.push_program() {
                    tracing::warn!(warning = %w, "active scene partly unavailable");
                }
                let _ = handle.emit("engine-status", status);
            })?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::update_app_settings,
            commands::list_profiles,
            commands::create_profile,
            commands::rename_profile,
            commands::duplicate_profile,
            commands::delete_profile,
            commands::set_active_profile,
            commands::update_profile_settings,
            commands::list_profile_templates,
            commands::get_engine_status,
            commands::list_devices,
            commands::get_scenes,
            commands::create_scene,
            commands::rename_scene,
            commands::duplicate_scene,
            commands::delete_scene,
            commands::reorder_scenes,
            commands::set_active_scene,
            commands::add_scene_item,
            commands::update_scene_item,
            commands::remove_scene_item,
            commands::reorder_scene_items,
            commands::arrange_scene_items,
            commands::add_mixer_channels,
            commands::open_recording,
            about::open_download_page,
            commands::profile_waits,
            commands::restore_scene_items,
            commands::update_layer_folder,
            commands::get_scene_layout,
            commands::create_collection,
            commands::rename_collection,
            commands::delete_collection,
            commands::set_active_collection,
            commands::set_scene_folder,
            commands::export_collection_to_file,
            commands::import_collection_from_file,
            commands::start_stream,
            commands::stop_stream,
            commands::get_stream_stats,
            commands::set_preview,
            commands::get_audio_levels,
            commands::set_studio_mode,
            commands::set_studio_scene,
            commands::studio_transition,
            commands::start_recording,
            commands::stop_recording,
            commands::get_recording_status,
            commands::list_recordings,
            commands::remove_recording,
            commands::start_replay_buffer,
            commands::stop_replay_buffer,
            commands::save_replay,
            commands::get_replay_status,
            commands::get_system_snapshot,
            commands::get_hardware_info,
            commands::run_secure_storage_self_test,
            live::list_platforms,
            live::list_destinations,
            live::create_destination,
            live::update_destination,
            live::set_destination_enabled,
            live::delete_destination,
            live::go_live,
            live::end_live,
            live::get_live_status,
            live::list_stream_sessions,
            live::delete_stream_session,
            about::about,
            about::legal_text,
            updates::update_status,
            updates::check_for_updates,
            updates::install_update,
            backups::backup_overview,
            backups::save_backup_file,
            backups::look_at_backup_file,
            backups::restore_backup_file,
            backups::online_sign_in,
            backups::online_cancel_sign_in,
            backups::online_sign_out,
            backups::online_backups,
            backups::save_backup_online,
            backups::look_at_online_backup,
            backups::restore_online_backup,
            backups::delete_online_backup,
            backups::coming_up,
            backups::open_coming_up,
            crash::crash_reports,
            crash::read_crash_report,
            crash::delete_crash_report,
            crash::dismiss_crash_notice,
            crash::open_crash_folder,
            crash::report_crash,
            integrations::get_integrations,
            integrations::save_integration,
            integrations::set_integration_enabled,
            integrations::integration_sign_in,
            integrations::integration_cancel_sign_in,
            integrations::integration_sign_out,
            integrations::integration_test,
            integrations::integration_catalog,
            streamdeck::get_stream_deck,
            streamdeck::answer_pairing,
            streamdeck::remove_controller,
            streamdeck::install_stream_deck_plugin,
            plugins::list_plugins,
            plugins::inspect_plugin,
            plugins::install_plugin,
            plugins::set_plugin_enabled,
            plugins::restart_plugin,
            plugins::uninstall_plugin,
            plugins::save_plugin_settings,
            plugins::plugin_log,
            plugins::clear_plugin_log,
            plugins::plugin_widget,
            voice::get_voice,
            voice::set_voice_settings,
            voice::list_microphones,
            voice::check_voice_phrases,
            voice::download_voice_model,
            voice::cancel_voice_download,
            voice::delete_voice_model,
            voice::clear_voice_log,
            automation::get_automation,
            automation::create_workflow,
            automation::update_workflow,
            automation::set_workflow_enabled,
            automation::delete_workflow,
            automation::run_workflow,
            automation::set_automation_var,
            automation::delete_automation_var,
            automation::clear_automation_runs,
            automation::workflow_webhook,
            overlays::list_overlays,
            overlays::get_overlay,
            overlays::create_overlay,
            overlays::save_overlay,
            overlays::duplicate_overlay,
            overlays::delete_overlay,
            overlays::overlay_runtime,
            overlays::overlay_watch,
            overlays::overlay_test_alert,
            overlays::overlay_clear_alerts,
            bot::get_bot,
            bot::bot_connect,
            bot::bot_disconnect,
            bot::get_chat_log,
            bot::bot_say,
            bot::bot_test_message,
            stream_info::get_stream_info,
            stream_info::search_stream_categories,
            stream_info::set_stream_info,
            bot::bot_set_credentials,
            bot::bot_set_option,
            bot::bot_start_sign_in,
            bot::bot_cancel_sign_in,
            bot::bot_sign_out,
            bot::facebook_choose_page,
            bot::create_bot_command,
            bot::update_bot_command,
            bot::delete_bot_command,
            bot::create_bot_timer,
            bot::update_bot_timer,
            bot::delete_bot_timer,
            bot::set_bot_moderation,
            bot::set_bot_loyalty,
            bot::list_bot_points,
            bot::set_bot_points,
            bot::reset_bot_points,
            bot::start_giveaway,
            bot::close_giveaway,
            bot::draw_giveaway,
            bot::list_giveaways,
            bot::delete_giveaway,
        ])
        .build(context)
        .expect("error while building Rogue Studio")
        .run(|app, event| {
            // macOS hands a clicked rogue-studio:// link to the copy that runs.
            #[cfg(target_os = "macos")]
            if let RunEvent::Opened { .. } = event {
                one::show(app);
            }
            if let RunEvent::Exit = event {
                // Stop outputs and shut libobs down before the process ends.
                bot::shutdown(app);
                if let Some(state) = app.try_state::<AppState>() {
                    // Destinations first, while the real engine still holds them.
                    if let Some(live) = app.try_state::<live::LiveState>() {
                        live::stop_everything(&state, &live);
                    }
                    let engine = state.set_engine(Arc::new(StartingEngine));
                    let _ = engine.stop_recording();
                    state.finish_recording(None);
                    commands::log_replays(&state, &engine.replay_status());
                    let _ = engine.stop_replay_buffer();
                    let _ = engine.stop_stream();
                    shut_down(engine);
                }
                tracing::info!("Rogue Studio exiting");
                crash::end_session();
            }
        });
}

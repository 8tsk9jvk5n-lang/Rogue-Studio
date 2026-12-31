# Rogue Studio architecture

Status: Milestones 1–6 complete. This document describes what exists; planned
parts are marked as such.

## Layers

```
┌──────────────────────────────────────────────────────────────┐
│ Frontend  (React 19 + TypeScript, Vite, Tailwind 4)          │
│  src/app        shell, state (AppContext), section registry   │
│  src/features   one folder per product area                   │
│  src/lib        Backend interface + IPC adapter, types        │
└──────────────▲───────────────────────────────────────────────┘
               │ Tauri IPC (invoke) — JSON, camelCase
┌──────────────┴───────────────────────────────────────────────┐
│ Desktop shell  (src-tauri, crate rogue-studio-desktop)         │
│  commands.rs  thin command handlers, error → ErrorPayload     │
│  state.rs     AppState: DB, media engine, secret store,       │
│               system monitor, resolved paths                  │
│  logging.rs   file logging through the redaction filter       │
└──────────────▲───────────────────────────────────────────────┘
               │ plain Rust calls
┌──────────────┴───────────────────────────────────────────────┐
│ Core  (crates/rogue-studio-core) — no Tauri, no engine types   │
│  db        SQLite + versioned, checksummed migrations         │
│  settings  typed, validated AppSettings / ProfileSettings     │
│  profiles  CRUD + startup invariants                          │
│  secrets   SecretStore trait → OS keychain                    │
│  media     MediaEngine trait + engine-neutral data types      │
│  redact    log sanitisation                                   │
│  system    real CPU / memory / hardware measurements          │
│  bot       chatbot rules (M5)   overlays  overlay model (M6)   │
└──────────────────────────────────────────────────────────────┘
  Also on the core: crates/rogue-studio-chat (platform chat and
  events) and crates/rogue-studio-overlay (overlay renderer).
               ▲
               │ implements MediaEngine
┌──────────────┴───────────────────────────────────────────────┐
│ Engine adapter  (crates/rogue-studio-engine-obs)              │
│  ffi.rs       libobs C API loaded at runtime (libloading)     │
│  platform.rs  per-OS source ids, plugin allowlist, encoders   │
│  log.rs       libobs log → tracing, through redaction         │
│  lib.rs       ObsEngine: startup, devices, program, RTMP      │
└──────────────────────────────────────────────────────────────┘
```

### Why a separate core crate

Everything that can be tested without a window lives in `rogue-studio-core`.
`cargo test -p rogue-studio-core` runs in seconds on any machine, including CI
runners without a display. The Tauri crate only adapts types and errors.

## Media engine (libobs)

- **Runtime-loaded.** libobs is opened with `libloading`, not linked. The app
  builds anywhere and, when libobs is missing, starts normally and reports
  "not installed" with the paths it tried. Every symbol used is verified to
  exist in libobs 30; struct layouts are checked by a unit test.
- **Background start.** The desktop shell starts the engine on a thread at
  launch (`StartingEngine` placeholder meanwhile) and emits `engine-status`
  when done. On exit it stops outputs and shuts libobs down.
- **Plugin allowlist.** Only the capture, encoder and output plugins Rogue
  Studio uses are loaded (`obs_add_safe_module`). OBS's Qt UI plugins abort
  outside OBS and are never loaded.
- **Program model.** `ProgramSpec` is an ordered list of engine-neutral
  `SourceSpec`s (colour, display, camera, image, microphone, desktop audio).
  Video layers are fitted to the canvas; audio goes to libobs mixer channels.
  The full scene editor (next) builds on this.
- **Streaming.** `rtmp_custom` service + `rtmp_output`, hardware encoder first
  (NVENC, QSV, AMF, VideoToolbox), x264 fallback, AAC audio, CBR, libobs's
  own reconnect with growing delays. Statistics (bytes, frames, dropped,
  bitrate over the last interval) are read from libobs, never estimated.
- **Stream keys** are wrapped in `SecretString` from the IPC boundary onward,
  never logged (libobs log lines also pass through `redact::sanitize`), and
  the test-stream key is not stored.
- `ROGUE_OBS_LIB_DIR`, `ROGUE_OBS_PLUGIN_BIN`, `ROGUE_OBS_PLUGIN_DATA`,
  `ROGUE_OBS_DATA` override where libobs and its plugins are looked for;
  `ROGUE_OBS_DEFAULT_LOG=1` leaves libobs's own console logger in place for
  debugging.

## Scenes

- Tables (migration 0002): `scene_collections` → `scenes` → `scene_items`.
  Items store a `SourceSpec` and a `Transform` as validated JSON; unreadable
  rows (e.g. from a newer build) are skipped, not fatal.
- Invariants: at least one collection, each with at least one scene; the
  active collection/scene ids in `AppSettings` always point at real rows.
- Every scene command returns the full active collection (`ScenesState`);
  changes to the active scene are pushed to the engine as a `ProgramSpec`.
- The engine keeps one program scene and caches live sources by spec, so
  switching scenes reuses captures instead of reopening devices.

## Preview

About ten times a second, right after libobs has composed the program, the GPU
draws it into a texture of at most as many pixels as full HD and copies that to memory
(`preview.rs`, libobs's main-rendered callback). A worker thread JPEG-encodes
it if the picture changed. The desktop shell serves it at
`preview://localhost/frame` (`http://preview.localhost/frame` on Windows); each
request waits until there is a picture the window hasn't had yet. The preview
runs only while Studio is mounted and the window is visible.

The engine itself slows down or rests when nothing is live or recorded:
[docs/PERFORMANCE.md](PERFORMANCE.md), ADR-0016.

## Transitions, Studio mode, filters, recording

- Every program change builds a fresh libobs scene from cached sources and
  shows it through the transition source on output channel 0
  (`obs_transition_set` for edits, `obs_transition_start` for scene switches).
- Sources are cached by `(SourceSpec, filters)`, so the program scene, the
  Studio-mode scene and a scene mid-transition share captures.
- Studio mode's off-air scene is drawn only when its preview needs a picture,
  the same way as the program's.
- Recording (`ffmpeg_muxer`) and the replay buffer (`replay_buffer`) share an
  encoder when their settings match, and can share a stream's hardware encoder. Stopping waits for libobs's "stop"
  signal so files are complete. History lives in the `recordings` table.

## Multistreaming (Milestone 4)

- One `rtmp_output` per destination (`outputs.rs`); encoders pooled and
  reference-counted by settings, so equal settings share one encode
  (ADR-0006). Each output has its own reconnect settings and stop signal.
- Keys go keychain → engine only: `destinations::stream_plan` reads the key
  just before the output starts; commands return `hasKey`.
- `src-tauri/src/live.rs` keeps the current session, polls each output,
  counts reconnects, and writes `stream_sessions` / `stream_session_outputs`.
  The frontend shares one `LiveProvider` between the top bar, Destinations
  and Analytics, polling once a second only while a session exists.
- Linux loads the allowlisted plugins one by one (`obs_open_module`) to avoid
  libobs's per-plugin fork, which could deadlock with the webview.

## Chatbot (Milestone 5)

- `rogue-studio-core::bot`: platform-neutral rules. `Bot::handle(message)` and
  `Bot::tick()` return actions (say, delete, timeout, note); clock and
  randomness are injected, so every rule is unit-tested.
- `crates/rogue-studio-chat`: one connector per platform, all producing the
  same `ChatEvent`s (state, message, notice, error, refreshed tokens):
  - `twitch` + `irc` + `helix`: IRC over TLS, device-code sign-in, Helix moderation.
  - `youtube`: device-flow sign-in, live chat polling, insert/delete/ban.
  - `kick`: PKCE sign-in with a loopback listener, Pusher websocket feed,
    official API for chat and moderation.
  - `facebook`: device login, Page selection, SSE live comments, replies and deletes.
  - `common`: `Outbound` actions, `PlatformHandle`, reconnect backoff
    (1 → 60 s), echo suppression for the bot's own messages.
  Endpoints are injectable; tests run every connector against local stand-ins.
- `src-tauri/src/bot.rs`: one connection per platform, any number of
  platforms at once. Each connection's event loop feeds messages to the
  shared bot; replies and moderation go back to the originating platform,
  timers and announcements to all. One 5 s ticker drives timers and loyalty.
  A 300-entry activity log (tagged by platform) is polled by the UI. Tokens
  are read from the keychain per connection and written back when refreshed.
  Design decisions: ADR-0007, ADR-0008.

## Overlays (Milestone 6)

Design decisions: ADR-0009. User guide and widget API: docs/OVERLAYS.md.

```
chat / EventSub / YouTube / Kick / Facebook ──► bot.rs event loops
                                                 │ chat lines, alerts, viewer counts
                                                 ▼
                       OverlayHub (src-tauri/src/overlays.rs) ◄── loyalty leaderboard (DB)
                                                 │ one render thread
                            rogue-studio-overlay::Renderer per overlay in use
                               │ RGBA frame (straight alpha), only when it changed
              ┌────────────────┴───────────────────┐
              ▼                                    ▼
  MediaEngine::push_overlay_frame       local server 127.0.0.1:7470 (+key)
  → "rogue_overlay" libobs source       → browser-source page: changed areas as PNG
    source in scenes / Studio mode        + custom-code widgets in sandboxed iframes
                                          (also the editor's live preview)
```

- `rogue-studio-core::overlays`: overlays and widgets (migration 0009),
  validation, templates, `Activity` (follow, sub, cheer, raid, Super Chat…).
  Deleting an overlay a scene uses is refused.
- `crates/rogue-studio-overlay`: tiny-skia shapes and images, cosmic-text
  text with system-font fallback (emoji, other scripts), bundled Inter (OFL).
  `update(live, now)` redraws the areas that changed; `next_wake` says when an animation,
  clock or watched file next changes the picture, so idle overlays cost
  nothing. Widgets without real data (no viewer count, no song) draw nothing.
- Engine: a small libobs source type registered at startup
  (`obs_register_source_s`) that draws one texture per group of widgets, not
  the whole canvas. The engine keeps the last picture per overlay so a layer
  added later starts with it.
- Hub: overlays are drawn only while a scene, a browser source or the editor
  shows them. Viewer counts expire after 3 minutes without an update.
- Server: GET (plus the signed `POST /hook/{id}` for automation), `Host` must be the loopback name, constant-time key check.
  Routes: page, `/layout`, `/patches` (changed areas; what the page uses), `/frames` (multipart PNG), `/frame.png`,
  `/events` (SSE), `/widget/{id}` (served with a no-network CSP).

## Automation (Milestone 7, part 1)

Design decisions: ADR-0010. User guide: docs/AUTOMATION.md.

```
chat / alerts (bot.rs) ─┐
go live / end, record   │
scene switches          ├─► automation::emit(Event{kind, user, amount…, chain})
global hotkeys          │        │ Situation: live?, active scene, variables, local time
POST /hook/{id} (HMAC) ─┤        ▼
5 s ticker (intervals) ─┘   core::automation::Guard::decide ─► Run / Queued / Skip(reason)
                                 │ one task per run, steps in order
                                 ▼
          perform(): scenes, sources, overlays, chat (bot), recording, replay, live, variables
                                 │ events caused by a step carry the chain
                                 └──► back into emit (loop and depth checks)
```

- `rogue-studio-core::automation`: workflows and variables (migration 0010),
  validation, trigger matching, conditions, placeholders, and the `Guard`
  (cooldown, per-workflow and total rate limits, queue while running,
  loop and chain-depth protection, interval timing). Pure and unit-tested.
- `src-tauri/src/automation.rs`: collects events from the bot, live,
  recording and scene commands, registers hotkeys, verifies webhooks
  (secret per workflow in the keychain, ±5 min timestamp, replay set),
  performs steps through the same functions as the UI, and keeps the last
  200 runs in memory for the run log. Tauri events `scenes-changed` and
  `overlay-changed` refresh the Studio and overlay editor when a workflow
  changes them.

## Voice commands

Design decisions: ADR-0011. User guide: docs/VOICE.md.

```
microphone (cpal: WASAPI / Core Audio / ALSA) ─► mono i16 chunks
        │                          enabled Voice command workflows
        ▼                                     │ core::voice::build_grammar
Vosk recognizer (libvosk loaded at runtime) ◄─┘ phrases (+ wake word, numbers
        │ only grammar phrases or [unk]          expanded), unknown words reported
        ▼
core::voice::Grammar::find (whole phrases, confidence) ─► automation::emit(Voice(id))
```

- `crates/rogue-studio-voice`: `Vosk` (libloading; model, grammar
  recognizer, vocabulary lookup), `Capture` (cpal on its own thread, drops
  audio rather than block when behind), WAV reader for tests, and an
  example that listens to a microphone.
- `rogue-studio-core::voice`: settings (stored in `AppSettings.voice`),
  the language catalogue with pinned model URLs, sizes and SHA-256,
  phrase validation, number words per language, grammar building and
  matching. Pure and unit-tested.
- `src-tauri/src/voice.rs`: one listening thread; refreshes run one at a
  time and restart only when the phrases, mode, microphone or language
  change. Push-to-talk is a global shortcut (pressed/released). Model
  downloads go through `rogue_studio_chat::download::download_verified`
  (streamed, size and SHA-256 checked) and are unpacked with zip-slip
  protection. Events: `voice-status`, `voice-heard`, `voice-model`.
- Overlays: `LiveState.vars` holds automation variables; text widgets fill
  `{var.NAME}`; automation publishes variables whenever one changes.

## Plugins (Milestone 7, part 2)

Design decisions: ADR-0012. User and author guide: docs/PLUGINS.md.

```
app events (automation::emit) ─► plugins::forward ─► PluginHandle::event (only if subscribed)
                                                          │ channel
                                          plugin thread: QuickJS runtime (32 MB, interrupt deadline)
                                             prelude.js `rogue` API ─► host.call(op, json)
                                                          │ grant, declarations, rate limits (Rust)
                                                          ▼
                                     AppHost (src-tauri/src/plugins.rs): chat, scenes, recording,
                                     variables, storage, settings/keychain, emit → automation,
                                     widgets → OverlayHub SSE, http → guarded_http (allowlist, public IPs)
automation PluginAction ─► PluginHandle::call_action ─► rogue.action handler ─► result / error
```

- `rogue-studio-core::plugins`: manifest parsing and validation, the
  permission catalogue, grants, setting/parameter values, installed plugins
  and per-plugin storage (migration 0011).
- `crates/rogue-studio-plugins`: `Package` (zip/folder checks), the sandbox
  (`PluginHandle`, `Limits`, `check_url`) and the `Host` trait.
- `rogue_studio_chat::guarded_http`: HTTPS for plugins with a resolver that
  refuses non-public addresses and redirects off the allowlist.
- Plugins are installed to `<app data>/plugins/<id>/`; examples are bundled
  as resources (`plugins/`).

## Integrations (Milestone 10)

Design: ADR-0015. User guide: INTEGRATIONS.md.

- `core::integrations`: the services, their settings fields and checks,
  storage (migration 0014), and paired controllers (token hashes only).
- `crates/rogue-studio-integrations`: one module per service. `spawn` starts a
  connection under a supervisor; it reports `Update`s (state, heart rate,
  activity, charity total, Streamer.bot event, renewed token), and
  `Handle::request` asks an app to do something.
- `src-tauri/src/integrations.rs`: starts what is switched on, hands updates to
  the overlay hub, automation and the bot, and runs browser sign-ins.
- `src-tauri/src/streamdeck.rs`: `/streamdeck` on the local server. After
  pairing it sends the state (compared every 250 ms, only while a device is
  connected) and performs a fixed list of actions through the same code as
  automation steps.
- `streamdeck/`: the plugin itself.
- Sounds: `MediaEngine::play_sound` uses libobs channels 40–47.
- Debug builds accept `ROGUE_INTEGRATIONS_TEST=http://127.0.0.1:PORT` to use
  local stand-ins; release builds ignore it.

## Release (Milestone 8)

ADR-0013; publishing steps in docs/RELEASING.md.

- **Installers** come from the Tauri bundler: NSIS on Windows
  (`tauri.windows.conf.json`, per-user, `windows/hooks.nsh` registers and
  removes OBS's Vulkan layer for game capture), `.app`/`.dmg` on macOS
  (`tauri.macos.conf.json`, hardened runtime, `macos/entitlements.plist`).
  Both carry LICENSE and THIRD-PARTY-NOTICES.md as resources.
- **Release builds** run in `.github/workflows/release.yml` on a version tag.
  `scripts/release-config.mjs` writes a config overlay that adds Windows
  signing and the updater only when their secrets exist, so forks and local
  builds stay unsigned and working.
- **Updates** (`src-tauri/src/updates.rs`): `tauri-plugin-updater` is only
  registered when the build has an updater public key. One check at start
  (setting `checkUpdates`), `update-available` event → startup notice and
  Settings › Updates; installing is refused while live or recording,
  verifies the minisign signature, then restarts.
- **Crash reports** (`core::crash`, `src-tauri/src/crash.rs`): a panic hook
  writes a scrubbed report; a `session.running` marker turns a missing clean
  exit into an "unclean shutdown" report with the crashed session's log.
  Reports stay in `<data>/crash-reports` (max 20); sharing is copy, or a
  pre-filled issue the user reviews in the browser. Nothing is sent
  automatically.
- **Stream events**: `live::sync_events` emits "stream started/stopped"
  once per change of the live state, from Go Live, End, status polls,
  automation steps, and a watcher that notices when every destination has
  given up after a drop.
- **Notices**: `npm run notices` builds THIRD-PARTY-NOTICES.md from
  `cargo metadata` (the desktop app's dependency graph) and the npm lockfile;
  CI fails if it's out of date.

## Packaging libobs

`npm run fetch-obs` downloads the official OBS 30.2.3 release, verifies a
pinned SHA-256 and copies only libobs and the allowlisted plugins:

| Platform | Placed at | Bundled by |
|---|---|---|
| Windows | `src-tauri/obs/{bin/64bit,obs-plugins/64bit,data}` | `tauri.windows.conf.json` resources → next to the .exe |
| macOS | `src-tauri/obs-macos/{Frameworks,PlugIns,Resources/data/libobs}` | `tauri.macos.conf.json` → `Contents/…`, mirroring OBS.app |

Debug builds fall back to these folders so `npm run tauri dev` works.

## Key rules

1. **Engine neutrality.** No libobs, GStreamer or FFmpeg type crosses the
   `media` module boundary. Adapters translate. This keeps ADR-0002 (licensing)
   reversible.
2. **Secrets never touch SQLite or logs.** The database stores secret
   *references*; values live in the OS keychain behind `SecretStore`.
   `SecretString` cannot be `Display`ed or serialised. All log output passes
   through `redact::sanitize`.
3. **Nothing invented.** Measurements that cannot be taken are `None` and the
   UI says so. The placeholder `UnavailableEngine` returns errors instead of
   devices. Disabled controls carry an explanation (`aria-describedby` and a
   tooltip).
4. **Validation lives in Rust.** The UI shows the backend's message. The only
   client-side check guards against empty numeric fields that cannot be
   serialised.
5. **Startup cannot be bricked by data.** A corrupt settings document falls
   back to defaults; a dangling active-profile id is repaired; a database that
   cannot open (for example, written by a newer build) produces a recovery
   screen, not a crash.

## Persistence

- One SQLite file: `<app data dir>/rogue-studio.db`, WAL mode.
- Migrations are embedded SQL files, applied in order, each in its own
  transaction, each recorded with an FNV-1a checksum. Editing a shipped
  migration fails startup loudly. A newer schema than the build supports is
  refused (no silent downgrade).
- Settings are JSON documents with `#[serde(default)]` on every struct, so
  adding a field needs no migration. Structural changes (new tables) do.

| Platform | Data dir (Tauri `app_data_dir`) |
|---|---|
| Windows | `%APPDATA%\app.roguestudio.desktop\` |
| macOS | `~/Library/Application Support/app.roguestudio.desktop/` |

## IPC contract

All commands are `async` (they run off the UI thread) and return
`Result<T, ErrorPayload { code, message }>`. `code` is a stable identifier
(`validation`, `conflict`, `not_found`, `engine`, `secret_store`, …); `message`
is safe to show the user.

| Command | Purpose |
|---|---|
| `get_bootstrap` | app info, settings, profiles, engine status, or the startup error |
| `update_app_settings` | partial update of global settings |
| `list_profiles` / `create_profile` / `rename_profile` / `duplicate_profile` / `delete_profile` / `set_active_profile` | profile management |
| `update_profile_settings` | validated write of a profile's settings |
| `list_profile_templates` | preset definitions (the single source of preset numbers) |
| `get_engine_status` / `list_devices` | media-engine boundary |
| `start_stream` / `stop_stream` / `get_stream_stats` | test stream to one RTMP server, live statistics |
| `get_system_snapshot` / `get_hardware_info` | real local measurements |
| `run_secure_storage_self_test` | write/read/delete a throwaway keychain entry |

TypeScript mirrors live in `src/lib/types.ts`. The frontend reaches the backend
only through the `Backend` interface (`src/lib/backend.ts`), which components
get from context. Tests inject an in-memory implementation; production uses
`tauriBackend`. Outside the Tauri runtime the adapter fails with
`no_desktop_runtime` rather than returning fake data.

## Frontend structure

- `AppContext` holds bootstrap data and exposes actions that call the backend
  and update state from the backend's response (no optimistic writes, except
  the last-opened section, which is cosmetic).
- Sections are registered in `src/app/sections.ts`; ids match `SECTIONS` in
  `settings.rs`. Studio, Settings and the planned-section page are lazy-loaded.
- Beginner and Professional modes share components. Professional adds fields;
  it never changes behaviour. Switching modes loses nothing.
- Resource polling (`usePolling`) pauses while the window is hidden.

## Security posture

- Strict CSP in `tauri.conf.json` (no remote scripts, no inline scripts).
- Tauri capabilities are added one by one as features need them.
- Stream keys and tokens live in the OS keychain and are removed from logs
  and crash reports.
- Plugins run in the QuickJS sandbox with explicit permissions (ADR-0012).
- Updates are accepted only with a valid signature from the project's key;
  no telemetry (docs/BACKUPS.md: a backup goes online only when somebody asks); crash reports are never sent automatically.

## Testing

| Layer | Command | What it covers |
|---|---|---|
| Core unit + integration | `cargo test --workspace` | migrations, settings validation, profiles, secrets, redaction, engine placeholder, restart persistence, "no secret in DB file" |
| Real engine | `ROGUE_OBS_TEST=1 cargo test -p rogue-studio-engine-obs` (needs libobs + a display) | engine start/shutdown, device listing, program, RTMP stream to local ffmpeg verified with ffprobe, unreachable-server error |
| OS keychain | `cargo test -p rogue-studio-core -- --ignored` | real Keychain / Credential Manager round-trip (run on a developer machine) |
| Frontend | `npm test` | navigation, persistence of mode and section, profile flows, settings validation, onboarding, honest empty states, IPC adapter |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings`, `npm run typecheck` | |
| Notices | `npm run notices -- --check` | THIRD-PARTY-NOTICES.md matches the dependencies |
| CI | `.github/workflows/ci.yml` | all of the above on `windows-latest` and `macos-latest`, plus a debug `tauri build` |
| Release | `.github/workflows/release.yml` | installers for Windows and both Macs on a version tag |
| End-to-end | `npm run e2e` (needs tauri-driver and a built app) | the real app through its window; see below |

### End-to-end tests (Milestone 9)

`e2e/` drives the real app (built with `npx tauri build --debug --no-bundle`)
through tauri-driver and WebdriverIO: first-run setup with the real keychain
check, the media engine, every section, About, a workflow run, then a
restart that must keep the workflow, its run log and the variable. Each run
uses a fresh folder (`ROGUE_STUDIO_DATA_DIR`). CI runs it on Windows (Edge
WebDriver) and Linux (WebKitWebDriver); a failing step saves a screenshot.
Tauri has no WebDriver for macOS, so macOS relies on the other tests.

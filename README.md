# Rogue Studio

**Your stream. Your studio. Your rules.**

A free desktop streaming studio for Windows 10/11 and macOS 13+ by
Rogue Infinite, built with Tauri 2, Rust and React.

**[Download Rogue Studio](https://github.com/8tsk9jvk5n-lang/Rogue-Studio/releases/latest)** ·
[Code signing policy](CODE_SIGNING_POLICY.md) · [Privacy](PRIVACY.md)

Windows code signing: applying for free code signing provided by
[SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org). Releases up to now are unsigned.

### Install and uninstall

- **Windows:** run `Rogue Studio_<version>_x64-setup.exe`. Windows may warn
  about an unknown app: choose **More info › Run anyway**. To uninstall:
  **Settings › Apps › Installed apps › Rogue Studio › Uninstall**.
- **macOS:** open the `.dmg` for your Mac (`aarch64` = Apple chip, `x64` =
  Intel) and drag Rogue Studio to Applications. The first time, macOS blocks
  it: open **System Settings › Privacy & Security** and choose **Open Anyway**.
  To uninstall, move Rogue Studio from Applications to the Bin.

Your settings stay after uninstalling, in `%APPDATA%\app.roguestudio.desktop`
(Windows) or `~/Library/Application Support/app.roguestudio.desktop` (macOS),
until you delete that folder.

> **An early version.** Tested on Linux, and not yet on real Windows and macOS
> computers. Keep your other streaming program at hand.

What's in it:

- **Studio**: laid out like OBS, any resolution (also vertical and ultrawide), scenes, sources in folders that you move and resize in the preview (display, game and window capture, web pages, cameras,
  microphones, per-application audio, media, images), transitions, Studio
  mode, filters, an audio mixer, recording and replay buffer.
- **Going live**: multistreaming with shared encoders and stream history.
- **Chat bot** for Twitch, YouTube, Kick and Facebook at once: commands,
  timers, moderation, loyalty points, giveaways ([docs/PLATFORMS.md](docs/PLATFORMS.md)).
- **Overlays** with a visual editor, in Rogue Studio's scenes and as browser
  sources ([docs/OVERLAYS.md](docs/OVERLAYS.md)).
- **Automation**: "when something happens, do something" workflows with
  chat, alert, hotkey, timer and webhook triggers ([docs/AUTOMATION.md](docs/AUTOMATION.md)).
- **Integrations**: an Elgato Stream Deck plugin, Pulsoid and HypeRate heart
  rate, Streamlabs and StreamElements tips, Tiltify and Extra Life charity,
  Crowd Control, Streamer.bot, VTube Studio and Discord
  ([docs/INTEGRATIONS.md](docs/INTEGRATIONS.md)).
- **Voice commands**, offline: "rogue, death counter add one" ([docs/VOICE.md](docs/VOICE.md)).
- **Backups** of your settings in a file, and online for who signs in with a
  Rogue ID, which is always optional ([docs/BACKUPS.md](docs/BACKUPS.md)).
- **Plugins** in a sandbox with explicit permissions ([docs/PLUGINS.md](docs/PLUGINS.md)).
- **Light**: draws, polls and encodes only what someone sees, records or streams
  ([docs/PERFORMANCE.md](docs/PERFORMANCE.md)).
- **Releases**: installers, signed self-updates, crash reports that stay on
  your computer, licence notices ([docs/RELEASING.md](docs/RELEASING.md)).

### Privacy

Rogue Studio needs no account and has no telemetry. It connects to what you
set up (your streaming platforms, chats, integrations, voice-model and plugin downloads
you start, websites your plugins were allowed); in releases that can update
themselves, to the release server to check for updates (Settings › Updates);
and at start, two OBS components download updated lists of streaming services
and game-capture settings from OBS's servers. The full list is in
[PRIVACY.md](PRIVACY.md). Crash reports
are saved on your computer and never sent unless you share one. If you sign in
with a Rogue ID (Settings › Backup), your browser does that, and a backup goes
online only when you press the button, without your viewers' names. If you also
switch on "What's coming up" there, Overview asks for your own next events and
work in Rogue products while you look at it. Stream keys
and tokens are kept in your system's keychain and removed from logs.

## Prerequisites

- Node.js 22+
- Rust stable (1.88+), via rustup
- Platform tools from the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/):
  - **Windows:** Microsoft C++ Build Tools ("Desktop development with C++"),
    and WebView2 (already present on Windows 11)
  - **macOS:** Xcode Command Line Tools (`xcode-select --install`)

## Media engine (libobs)

Rogue Studio uses libobs (OBS Studio's engine) and loads it at runtime. Without
it the app still runs and the Studio page explains what is missing.

- **Linux (development):** `sudo apt install libobs-dev obs-plugins obs-studio` (Ubuntu 24.04+).
- **Windows / macOS:** run `npm run fetch-obs` once. It downloads the
  official OBS 30.2.3 release, checks its SHA-256, and copies only libobs
  and the plugins Rogue Studio uses into `src-tauri/obs/` (Windows) or
  `src-tauri/obs-macos/` (macOS). `npm run tauri build` then bundles them.
  `npm run tauri dev` finds it there too. To use an existing OBS install
  instead, set:
  - Windows: `set ROGUE_OBS_LIB_DIR=C:\Program Files\obs-studio\bin\64bit`,
    `set ROGUE_OBS_PLUGIN_BIN=C:\Program Files\obs-studio\obs-plugins\64bit`,
    `set ROGUE_OBS_PLUGIN_DATA=C:\Program Files\obs-studio\data\obs-plugins\%module%`,
    `set ROGUE_OBS_DATA=C:\Program Files\obs-studio\data\libobs`
  - macOS: `ROGUE_OBS_LIB_DIR=/Applications/OBS.app/Contents/Frameworks`,
    `ROGUE_OBS_PLUGIN_BIN=/Applications/OBS.app/Contents/PlugIns`,
    `ROGUE_OBS_PLUGIN_DATA=/Applications/OBS.app/Contents/Resources/data/obs-plugins/%module%`,
    `ROGUE_OBS_DATA=/Applications/OBS.app/Contents/Resources/data/libobs`

## Run

```bash
npm install
npm run tauri dev
```

## Test

```bash
npm test                       # frontend (Vitest + Testing Library)
npm run typecheck
cargo test --workspace         # Rust core + desktop crate
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p rogue-studio-core --test persistence -- --ignored   # real OS keychain
ROGUE_OBS_TEST=1 cargo test -p rogue-studio-engine-obs -- --nocapture  # real libobs (needs a display)

# The real app through its window (Windows and Linux; see e2e/run.mjs):
cargo install tauri-driver --locked
npx tauri build --debug --no-bundle
npm run e2e
```

## Build an installer

Releases are built by GitHub Actions from a version tag; see
[docs/RELEASING.md](docs/RELEASING.md) for signing and self-update. To
build one on your own computer:

```bash
npm run tauri build            # NSIS installer on Windows, .app + DMG on macOS
```

Local builds are unsigned and can't update themselves; that's expected.

## Layout

```
crates/rogue-studio-core/   domain logic: DB, settings, profiles, secrets, media trait
crates/rogue-studio-engine-obs/  libobs adapter (the only crate with engine code)
scripts/fetch-obs.mjs      downloads and verifies the libobs runtime for Windows/macOS
assets/brand/              Rogue Studio logo (transparent, app icon source)
crates/rogue-studio-integrations/  connections to other apps and services
streamdeck/                the Stream Deck plugin (npm run streamdeck)
src-tauri/                 Tauri shell: IPC commands, logging, app state
src/                       React frontend
docs/ARCHITECTURE.md       how it fits together
docs/adr/                  architecture decision records
```

## Where data lives

| | Windows | macOS |
|---|---|---|
| Settings database | `%APPDATA%\app.roguestudio.desktop\rogue-studio.db` | `~/Library/Application Support/app.roguestudio.desktop/rogue-studio.db` |
| Logs | `%LOCALAPPDATA%\app.roguestudio.desktop\logs\` | `~/Library/Logs/app.roguestudio.desktop/` |
| Stream keys, tokens | Windows Credential Manager | macOS Keychain |

Set `ROGUE_STUDIO_LOG=debug` for verbose logs. Logs never contain stream keys
or tokens.

## Licence

Rogue Studio is free software, licensed under the GNU General Public License,
version 2 or (at your option) any later version. See [LICENSE](LICENSE) and
[ADR-0005](docs/adr/0005-gpl-and-libobs.md). Builds that include the Vosk
speech library (Apache-2.0) are distributed under GPL version 3
([ADR-0011](docs/adr/0011-voice-commands.md)).

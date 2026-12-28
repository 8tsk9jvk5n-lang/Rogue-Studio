# ADR-0013: Release: installers, updates, crash reports

- Status: Accepted
- Date: 2026-12-19

## Context

Milestone 8. Users should install Rogue Studio like any app, get updates
safely, and get help when it crashes, without the app phoning home. Code
signing needs certificates that only the project owner can obtain.

## Decision

1. **Installers via the Tauri bundler**: NSIS `.exe` on Windows (per-user,
   no admin; GPL page first; WebView2 bootstrapper) and `.app`/`.dmg` on
   macOS (hardened runtime, entitlements for camera, microphone and
   libobs's bundled plug-ins). MSI was dropped: the NSIS installer is what
   the updater uses and where the Vulkan hook runs.
2. **Vulkan game capture**: an NSIS hook registers OBS's
   `obs-vulkan64.json`/`obs-vulkan32.json` (shipped in the OBS release next
   to `graphics-hook64/32.dll`) as implicit layers under
   `HKCU\Software\Khronos\Vulkan\ImplicitLayers` and removes them on
   uninstall, mirroring OBS's installer (which uses HKLM for its
   per-machine install).
3. **Signing is configuration, not code**: `scripts/release-config.mjs`
   adds Windows signing (certificate thumbprint or Azure Trusted Signing)
   and the updater only when their GitHub secrets exist; macOS signing and
   notarization use the bundler's standard `APPLE_*` variables. Forks and
   local builds stay unsigned and work.
4. **Updates** use `tauri-plugin-updater` with the project's own minisign
   key: the plugin is only registered when the build has an updater
   `pubkey` (otherwise the plugin's config would be incomplete); the app
   checks once at start (setting, default on, sends only the request), shows
   the version and notes, refuses to install while live or recording, then
   installs and restarts. Endpoint: the repository's latest GitHub release
   `latest.json` (from `tauri-action`).
5. **Crash reports stay on the computer** (`core::crash`): a panic hook
   writes the message, place and backtrace; a session marker detects an
   unclean exit (native crash in libobs, power loss) and saves the end of
   the previous log. Reports are scrubbed with the log redactor plus the
   home folder, capped at 20, listed in Settings › Crash reports with view,
   copy, delete and open-folder. A one-time notice mentions a new report.
   Sharing is a user action: copy, or (builds with an issues address) open a
   pre-filled issue in the browser to review before posting. No crash
   reporting service, no automatic upload.
6. **Licence compliance**: `THIRD-PARTY-NOTICES.md` is generated from Cargo
   and npm metadata (547 crates, their licence texts grouped) plus the
   bundled runtimes, bundled with `LICENSE`, shown in Settings › About, and
   checked in CI. The About page links to the source repository in release
   builds.

## Consequences

- Without certificates, Windows SmartScreen and macOS Gatekeeper warn on
  first launch; RELEASING.md explains what to buy and where to put it.
- Native crashes produce an "unclean shutdown" report without a stack
  trace (capturing native minidumps would need a crash handler process).
- Losing the update key means installed copies can't be updated; it must
  be backed up.

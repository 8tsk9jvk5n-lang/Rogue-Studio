# ADR-0014: Hardening and end-to-end tests

- Status: Accepted
- Date: 2026-12-20

## Context

Milestone 9 closes limits found in earlier milestones and adds tests that
drive the real app, because nobody has run Rogue Studio on Windows yet and
CI should catch what unit tests can't (packaging, the webview, IPC, the
database on a real disk).

## Decision

1. **End-to-end tests with tauri-driver and WebdriverIO** (`e2e/`), a
   dev-only dependency. They run the debug app with the UI built in, in a
   fresh data folder chosen by the new `ROGUE_STUDIO_DATA_DIR` override (also
   usable for a portable copy). CI runs them on Windows (Edge WebDriver) and
   Linux (WebKitWebDriver). Tauri has no macOS WebDriver. On Windows CI a
   media engine that can't start is a warning (runners may have no usable
   graphics adapter); locally it fails the test. A failing step saves a
   screenshot that CI uploads.
2. **The automation run log is saved** (migration 0012, last 200 runs); a run
   cut off by closing the app is shown as failed. It can be cleared.
3. **Voice numbers 0–100** in all seven languages, generated with each
   language's spellings (and Belgian/Swiss French); the model's vocabulary
   filters spellings it doesn't know. A word the recognizer hears twice in a
   row counts once unless a phrase repeats it, found with the real model.
   The grammar limit rose to 10,000 phrases (building the recognizer stays
   instant at that size).
4. **Command cooldowns per platform** as an option (migration 0013); shared
   stays the default. Per-viewer cooldowns are now kept per platform too.

## Consequences

- CI takes longer (an extra Linux job and the Windows E2E step).
- The E2E tests cover the main paths, not every screen; component tests
  still carry the detail.

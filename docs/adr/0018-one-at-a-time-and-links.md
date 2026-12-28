# ADR-0018: One Rogue Studio at a time, and starting it from a web page

- Status: Accepted
- Date: 2026-12-26

## Context

The Rogue Launcher is a web page with all Rogue products. It could open every product except Rogue Studio, because a web page can't start a program that the system doesn't know a link for. And starting Rogue Studio twice gave two copies on the same database, overlay port and camera.

## Decision

1. **Installers register `rogue-studio://`** (`plugins.deep-link` in `tauri.conf.json`; the bundler writes it for Windows, macOS and Linux). There's no extra library for that.
2. **A second start shows the first window and ends** (`tauri-plugin-single-instance`, `src-tauri/src/one.rs`). A link starts the program the same way, so it does the same.
3. **What's behind `rogue-studio://` isn't read.** Any web page can use such a link. So a link can bring the program to the front and nothing else: no scene, no stream, no setting.
4. A copy with its own data folder (`ROGUE_STUDIO_DATA_DIR`) runs beside the normal one, as before.

## Consequences

- Browsers ask before they start a program. When it isn't installed nothing happens, and the page can't know that; so the page says it in words.
- On Linux this uses the session bus. Without one, a second copy starts as before.

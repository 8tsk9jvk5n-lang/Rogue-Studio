# ADR-0001: Desktop stack and workspace layout

- Status: Accepted
- Date: 2026-12-19

## Context

The specification asks for Tauri 2, Rust, React, TypeScript and Vite, with low
idle resource use, on Windows 10/11 and macOS 13+.

## Decision

- **Tauri 2.13** shell, **React 19 + TypeScript**, **Vite 8**, **Tailwind CSS 4**
  (CSS-first `@theme` tokens, no config file), **lucide-react** icons.
- **Cargo workspace** with two members:
  - `crates/rogue-studio-core`: all domain logic, no Tauri dependency.
  - `src-tauri` (`rogue-studio-desktop`): IPC adapter only.
- **No state-management or routing library.** A reducer in React context and a
  section registry cover current needs. Reconsider when the studio needs
  high-frequency shared state (meters, preview stats); that state will likely
  live in Rust and stream over Tauri channels anyway.
- **Rust edition 2024**, release profile with LTO, `codegen-units = 1`,
  `panic = "abort"`, stripped symbols.
- Bundle targets: NSIS + MSI (Windows), `.app` + DMG (macOS), with
  `minimumSystemVersion = 13.0`. WebView2 installed via bootstrapper.

## Consequences

- Core tests run headless in seconds; CI does not need a display for them.
- The frontend has six runtime dependencies (`react`, `react-dom`,
  `@tauri-apps/api`, `lucide-react`; Tailwind is build-time).
- Linux is not a release target, but the app builds and runs there for
  development (verified under Xvfb; WebKitGTK needs
  `WEBKIT_DISABLE_DMABUF_RENDERER=1` in headless sessions).

# ADR-0012: Sandboxed plugins

- Status: Accepted
- Date: 2026-12-19

## Context

Milestone 7, part 2. The master rule: "Never execute untrusted plugin code
with unrestricted application privileges." Plugins should be able to react
to chat and alerts, add automation steps and triggers, and feed overlay
widgets, and they should be easy to write for streamers, not only for
Rust developers.

Options considered:

- **Native libraries (DLL/dylib)**: full process privileges. Rejected outright.
- **Node.js or a separate process with an IPC API**: process isolation is
  real, but the child still has the user's file system and network unless
  each OS's sandbox (AppContainer, sandbox-exec, seccomp) is configured,
  and it adds a large runtime.
- **WebAssembly (wasmtime)**: excellent isolation, but authors need a
  toolchain that compiles to wasm; no quick "edit a .js file" path.
- **JavaScript in an embedded engine (QuickJS via rquickjs, MIT)**: a
  small engine with no built-in I/O at all, a memory limit and an interrupt
  hook for time limits; plugins are plain .js files.

## Decision

1. **One QuickJS runtime per plugin, on its own thread** (`crates/rogue-studio-plugins`).
   The runtime gets no modules (`import` is refused), no file, process or
   network objects; its only way out is one native function behind the
   `rogue` API (`prelude.js`). That function is removed from the global
   scope before plugin code runs.
2. **Every request is checked in Rust** against the plugin's **grant**: the
   permissions the user approved at install (`events:chat`, `events:alerts`,
   `events:stream`, `chat:send`, `scenes:read`, `scenes:control`,
   `recording:control`, `variables:read`, `variables:write`,
   `overlays:send`, `network`). Events are only delivered for subscriptions
   made with the matching permission. Triggers, actions, widgets and
   settings must be declared in `plugin.json`.
3. **Install = consent.** The install dialog shows each permission in plain
   words (with a risk level), the network hosts and the package checksum;
   install grants exactly that, matched by checksum. An update that asks
   for more highlights what's new.
4. **Network only to listed public hosts**, HTTPS on port 443, no user info
   in URLs, a few safe headers forbidden (Host, Cookie…), 10 s, 1 MB
   responses, 30 requests a minute, 4 at once. Manifests can't list IP
   addresses or local names; when the app connects directly, resolved
   addresses must be public (so a public name can't point at the user's
   network); redirects must stay on listed hosts.
5. **Resource limits**: 32 MB of memory; 500 ms per event, timer or promise
   chain, 2 s to start, 10 s per automation step; 50 timers (intervals at
   least 1 s); rate limits per kind of request (e.g. 20 chat messages a
   minute). Overruns are logged; three within ten minutes stop the plugin.
   Out-of-memory errors are caught and the plugin keeps running.
6. **Data stays scoped**: per-plugin key/value storage (1 MB) in SQLite;
   secret settings in the OS keychain (`plugin/<id>/<key>`), never in the
   database or shown again in the UI; uninstall removes files, data and
   secrets.
7. **Packages** are zips (`.rogueplugin`) or folders with `plugin.json`:
   at most 5 MB and 200 files, only scripts, styles, text and images, UTF-8
   text, safe relative paths, no links. Bundled examples install through
   the same dialog.
8. **Widgets** reuse the custom code widget sandbox (iframe, no network);
   plugins send them data with `rogue.widgets.send` (`overlays:send`).

## Consequences

- Plugin code can still misbehave *within* its permissions (e.g. send
  silly chat messages with `chat:send`); the dialog says so, rate limits
  bound it, and the log shows what it did.
- QuickJS is ES2023 without browser APIs; `fetch` is `rogue.http.fetch`.
- No signing or plugin store yet: users install files they trust.
- Builds compile QuickJS's C code (MSVC, clang or gcc; bindings are
  pre-generated for Windows, macOS and Linux targets).

# ADR-0009: Overlays drawn by Rogue Studio, served to browser sources

- Status: Accepted
- Date: 2026-12-19

## Context

Milestone 6: a visual editor for overlays (chat box, alerts, recent events,
goals, countdown, viewer count, leaderboard, now playing, text, images,
custom code) that work in Rogue Studio's own scenes and as a browser source
in other apps.

OBS shows web overlays through its browser plugin (CEF, about 200 MB). That
plugin is not packaged on Linux, and on macOS it runs CEF's message loop
through OBS's Qt event loop, which Rogue Studio does not have (no Qt, by
design: ADR-0005). It would also put a full browser engine in the app for
what are mostly text and shapes.

## Decision

1. **Rogue Studio draws overlays itself** (`crates/rogue-studio-overlay`:
   tiny-skia for shapes and images, cosmic-text for text with system-font
   fallback, Inter bundled under the OFL). One renderer per overlay in use,
   redrawing only when data changed or an animation, clock or watched file
   needs it.
2. **Into scenes through a tiny libobs source type** (`rogue_overlay`,
   asynchronous and unbuffered; since ADR-0016 synchronous, one texture per
   group of widgets) registered by the engine at startup. Frames
   are straight-alpha RGBA; libobs composites them exactly like its own
   image source (verified against the image source in the real-engine test).
3. **To other apps through a local server**: 127.0.0.1 only, ports 7470–7489,
   a per-install key in every address (kept in the OS keychain), `Host`
   checked against the loopback name to block DNS rebinding, GET only. The
   page shows the same rendered frames as a multipart PNG stream, so OBS,
   Meld, vMix… see exactly what Rogue Studio's scenes show.
4. **Custom code widgets run only where a browser exists**: browser sources
   and the editor preview. Each runs in an `<iframe sandbox="allow-scripts">`
   (opaque origin) served with `default-src 'none'`, so it has no network
   access and cannot reach the page, the server or other widgets. Data
   arrives by `postMessage` (`Rogue.on("chat" | "activity" | "viewers" |
   "chatDeleted", fn)`). Rogue Studio's own scenes don't show them, and the
   editor says so.
5. **Events from the platforms' documented APIs only**: Twitch EventSub over
   WebSocket (follows, subs, resubs, gifts, cheers, raids), YouTube live chat
   event types (Super Chats, Super Stickers, memberships, gifted
   memberships). Viewer counts: Twitch Helix streams, YouTube
   `liveStreamingDetails`, Kick's official channels API (signed in),
   Facebook `live_views`. Kick's undocumented feed is used for chat only, not
   for events, and Facebook offers no follow or sub events to apps. Giveaway
   winners and first messages come from the bot itself.

## Consequences

- No browser engine in the app; overlays add about 2.4 MB (fonts) and run on
  the CPU. A full 1080p redraw takes a few milliseconds; an idle overlay
  costs nothing.
- Twitch alerts need new permissions (`moderator:read:followers`,
  `channel:read:subscriptions`, `bits:read`): existing sign-ins keep working
  for chat, and the app says which alerts need signing in again. Subs and
  cheers reach only the channel owner's sign-in.
- Web fonts, CSS animation and arbitrary HTML are available only in custom
  widgets. Built-in widgets support the styling the renderer implements.
- The browser-source address contains the key. Apps it is pasted into store
  it, and so does the webview's cache (the editor preview loads it). The key
  only guards overlay data on this computer, not any account.
- If no port in 7470–7489 is free, browser sources are unavailable and the
  editor says why; Rogue Studio's own scenes still work.

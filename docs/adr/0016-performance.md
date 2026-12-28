# ADR-0016: Doing nothing when nobody looks

- Status: Accepted
- Date: 2026-12-23

## Context

Profiling the release build showed that libobs composed the full scene at the
full frame rate all the time, also on pages without a preview and with the
window minimised. The preview read back every full-size frame to use one in
six. Studio mode ran a second full-size pipeline. Overlays were redrawn whole
on any change and blended as one canvas-sized texture. On Windows the web view
wasn't told that its window was minimised, so the interface never paused.

## Decision

1. **Three engine speeds** (`pace.rs`): full, preview and resting. libobs has
   no pause, so resting takes the program off output channel 0 and composes an
   empty picture at a sixth of the rate. Up at once, down after 8 s of calm.
2. **The preview is drawn by the GPU at its own size** in libobs's
   main-rendered callback, a few times a second, then copied. No raw video
   output is active, so nothing full-size leaves the GPU. The Studio-mode scene
   is drawn the same way, so the second pipeline and the use of internal libobs
   functions are gone.
3. **Overlay layers are synchronous sources with one texture per group of
   widgets**, premultiplied like libobs's own images. Replaces the
   asynchronous source of ADR-0009.
4. **The renderer redraws areas, not canvases.** Each widget hashes the live
   data it shows; the areas of widgets whose hash changed are redrawn. Browser
   sources get those areas (`/patches`) and draw them on a canvas.
5. **The recording and the replay buffer share an encoder** when their
   settings match, and share the stream's with a hardware encoder.
6. **On air, Windows may not throttle the process** (efficiency mode and coarse
   timers for minimised apps on Windows 11), and App Nap is off on macOS.
7. **Voice recognition sleeps through silence.** A gate keeps the last 400 ms,
   so the start of a word isn't lost, and always opens above -46 dBFS.

## Consequences

- Starting an output from rest takes about 0.35 s, and captures reconnect.
- The preview is scaled with the GPU's bilinear filter, as in OBS.
- libobs offers no way to stop its hotkey thread (40 checks a second) or audio
  thread; they are most of what remains at rest.
- A window fully covered by another, but not minimised, still counts as
  visible on Windows.

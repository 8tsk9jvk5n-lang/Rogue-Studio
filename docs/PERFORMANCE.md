# Performance

Rogue Studio runs beside a game, so what it doesn't do matters most. The rule:
**nothing is drawn, copied, encoded or polled unless someone sees, records or
streams it.** Design decisions: ADR-0016.

## What runs when

| Situation | Engine | Interface |
|---|---|---|
| Live, recording or replay buffer on | Profile's frame rate, exactly | Only what the open page shows |
| Studio page open, nothing on air | About 10 fps, for the preview | Draws a preview picture only when it changed |
| Any other page | Resting after about 10 s: no picture, captures stop | Only what the open page shows |
| Window minimised | Resting after about 10 s | No timers at all |

- Microphones and desktop audio stay connected while the engine rests; so do
  chat, automation, voice commands and integrations.
- Starting a stream or recording returns to full speed first (about 0.35 s from
  rest). Display, window and game captures reconnect then. Video files in the
  scene start from the beginning, as they do on a scene switch.
- A video layer you monitor on your own headphones keeps the engine awake.
- `ROGUE_ENGINE_ALWAYS_ON=1` turns slowing down off, to rule it out when
  looking for a problem.

## Measurements

Release builds, 1080p30 profile, a screen capture plus a 1080p overlay with a
countdown. The test machine has 2 cores and **no graphics card: its graphics
work runs on the processor**, so these figures include what a real computer's
GPU does. Compare before with after; don't read them as what a PC will show.

| Percent of one core, app and web view together | Before | After |
|---|---|---|
| Overview page | 177% | 5% |
| Bot page | 176% | 4% |
| Audio page | 177% | 5% |
| Overlays page (live overlay preview) | 176%, preview broken | 9% |
| Studio page, preview constantly moving | 180% | 100% |
| Window minimised | 177% | 3% |

"Before" was limited by the machine: it needed more than there was.

| | Before | After |
|---|---|---|
| Frames drawn too late while recording 1080p30 (x264, average of 3 runs) | 48% | 16% |
| Extra cost of a mostly empty 1080p overlay layer, 1080p30 | +119 points | +1 to +4 points |
| Redrawing a 1080p overlay for a heartbeat | 4.1 ms | 0.1 ms |
| … for a chat message | 5.4 ms | 1.5 ms |
| … when nothing changed | 4.3 ms | 0.002 ms |
| Sent to a browser source for a countdown | 72 KB/s | 25 KB/s |

Repeat them with `cargo test --release -p rogue-studio-overlay -- --ignored
--nocapture`, and with `ROGUE_OBS_TEST=1`: `cargo test --release -p
rogue-studio-engine-obs --test overlay_cost -- --ignored --nocapture` and
`--test pace -- --nocapture`.

## Rules for new code

- Repeating work in the interface goes through `whileVisible`
  (`src/lib/visible.ts`); a test refuses a plain `setInterval`.
- Animate `transform` and `opacity` only, and nothing that repeats.
- Values that change many times a second bypass page state (see `Levels` in
  `AudioPage.tsx` and the preview's `<img>`).
- Rust loops wait for an event or a due time. A tick needs a reason.
- An overlay widget's live data must be part of `Renderer::content`, and
  everything it can draw on inside `Renderer::area`. The test
  `partial_redraw_equals_full_redraw` catches mistakes in both.
- Outputs call `full_speed()` before creating encoders.

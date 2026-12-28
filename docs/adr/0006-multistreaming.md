# ADR-0006: Multistreaming with shared encoders

- Status: Accepted
- Date: 2026-12-19

## Context

Streaming to several platforms at once multiplies encoder cost if each
destination encodes separately. Most creators use the same settings
everywhere, so they gain nothing from separate encodes; some need a lower
bitrate for one platform.

## Decision

- One libobs `rtmp_output` per destination, keyed by the destination id.
- Encoders are pooled by their settings: video by `(encoder, bitrate,
  keyframe interval)`, audio by `(encoder, bitrate)`. Destinations with equal
  settings share one encode; different settings get their own. Encoders are
  reference-counted and released with their last output.
- Each output has its own reconnect settings (libobs retries with growing
  delays) and its own stop signal, so a destination that fails or drops
  never stops the others.
- Health is read per output from libobs counters (bytes, frames, dropped
  frames, connect time). Nothing is estimated. The UI shows when a
  destination shares its encoder.
- Every Go Live opens a session in `stream_sessions`; each destination gets a
  row with final counters, reconnect count and the reason it stopped.
  Sessions open after a crash are closed and marked at the next start.
- Platform presets use only published, account-independent ingest URLs.
  Where a platform issues a per-account URL (Kick, TikTok), the user pastes
  it. Sign-in (OAuth) is not offered until developer applications exist;
  the UI says so.

## Consequences

- A change of video canvas or FPS is blocked while any destination is live
  (all outputs share the canvas).
- Per-destination resolution (e.g. 720p for one platform) needs scaled
  encoders and is not offered yet.

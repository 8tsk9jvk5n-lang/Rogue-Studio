# ADR-0005: GPL licence and libobs media engine

- Status: Accepted
- Date: 2026-12-19
- Supersedes: [ADR-0002](0002-media-engine-and-licensing.md) (options analysis)

## Decision

1. **Rogue Studio is licensed GPL-2.0-or-later** and distributed with full
   source. This matches libobs's own licence, so the combined work is
   straightforward to comply with.
2. **libobs is the media engine.** It is wrapped by the adapter crate
   `crates/rogue-studio-engine-obs`, which implements
   `rogue_studio_core::media::MediaEngine`. No libobs type crosses that boundary.

## Why this option

The product owner chose the route that does not depend on legal review to get
started. Of the options in ADR-0002, the GPL route is the simplest to comply
with:

- One licence for everything we ship, with a well-trodden path (OBS Studio and
  Streamlabs Desktop are both GPL applications built on libobs).
- Compliance comes down to: ship source for every binary release (the public
  repository at the release tag), keep the GPL notice and LICENSE file, list
  third-party components and their licences, and do not add restrictions.
- It is also the fastest path to OBS-level capture and encoder coverage.

## What this means in practice

- **Free stays free.** The specification already makes core broadcasting free;
  the GPL guarantees it.
- **Future cloud features remain possible.** The GPL covers software we
  distribute. Server-side services that users only connect to (cloud bot, relay)
  are not distributed and can be licensed separately. The desktop client code
  that talks to them is GPL.
- **Plugins** loaded into the app process must be GPL-compatible. The plugin
  sandbox (Milestone 7) should run third-party plugins out-of-process with a
  documented IPC API, which also improves security.
- **Release checklist item:** a `THIRD_PARTY_NOTICES` file generated from
  `cargo about` / `license-checker` and the OBS dependency list.

## What it does not settle

- **Codec patents** (H.264, HEVC, AAC) are independent of copyright licence.
  OBS ships the same encoders worldwide; Rogue Studio follows the same approach
  and prefers hardware/OS encoders (NVENC, QSV, AMF, VideoToolbox) where
  available. This is noted as a known, industry-standard risk rather than a
  blocker.

## Packaging plan for libobs

| Platform | Source of libobs binaries |
|---|---|
| Linux (development) | distribution packages (`libobs-dev`, `obs-plugins`) |
| Windows | official OBS Studio release build of the same major version; `obs.dll`, `libobs-d3d11.dll`, plugins and data bundled next to the app via Tauri `resources` |
| macOS | `libobs.framework` and plugin bundles from the official OBS release, embedded in the `.app` and signed with it |

The adapter loads plugins from configurable paths (`ObsPaths`) so the same code
serves all three layouts.

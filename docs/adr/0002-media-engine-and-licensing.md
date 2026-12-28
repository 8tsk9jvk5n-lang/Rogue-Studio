# ADR-0002: Media engine and product licence

- Status: **Superseded by [ADR-0005](0005-gpl-and-libobs.md)** (2026-12-19): GPL + libobs chosen.
- Date: 2026-12-19

## Context

The media engine determines what Rogue Studio can capture and encode, how fast,
and which licences the product can ship under. The specification forbids
committing to GPL or proprietary distribution before both are investigated.
This ADR records the preliminary analysis and the constraint it places on code
written now. It is engineering analysis, not legal advice: the final decision
needs review by a lawyer familiar with open-source licensing and codec patents.

## What is already decided

All engine access goes through `rogue_studio_core::media::MediaEngine` and its
engine-neutral types. Engine-specific code lives only in an adapter crate.
Switching engines therefore means writing one adapter, not refactoring the
application.

## Options

### A. libobs (OBS Studio's engine)

- Licence: GPL-2.0-or-later. Linking it makes the distributed application a
  combined work that must be distributed under the GPL (source available,
  no additional restrictions). Plugins loaded into the same process are
  generally treated the same way.
- Strengths: the most complete, battle-tested capture stack on both target OSes
  (game capture hooks, window/display capture, WASAPI and CoreAudio, NVENC, QSV,
  AMF and VideoToolbox encoders, the browser source via CEF, and the filter
  ecosystem). Reaching feature parity fastest.
- Weaknesses: forces the GPL; large native build (CEF, Qt-free libobs builds are
  possible but take extra build-system work); its threading and scene model
  must be wrapped carefully behind the trait.
- Fit: best if Rogue Studio is distributed as GPL open-source software.

### B. GStreamer (LGPL core) plus platform capture

- Licence: core and the "base" and "good" plugin sets are LGPL. Some plugins
  (for example in "ugly") are GPL or have patent concerns; a curated plugin set
  is required. LGPL permits proprietary distribution with dynamic linking and
  the right to relink.
- Strengths: mature pipelines, RTMP/SRT/WebRTC sinks, hardware encoders through
  plugins (`nvcodec`, `qsv`, `va`, `vtenc`, `mfh264enc`), and good Rust bindings
  (`gstreamer-rs`).
- Weaknesses: no game capture; window, display and application-audio capture on
  Windows and macOS need custom work (Windows.Graphics.Capture, DXGI duplication,
  ScreenCaptureKit, WASAPI process loopback). The compositor and scene graph
  must be built by us.

### C. Custom engine: wgpu compositor + platform capture + FFmpeg (LGPL build)

- Licence: FFmpeg is LGPL-2.1-or-later by default. Builds with `--enable-gpl`
  (x264, x265, and others) become GPL; `--enable-nonfree` (for example fdk-aac)
  makes binaries non-redistributable. An LGPL build with hardware encoders
  (NVENC, QSV, AMF, VideoToolbox, Media Foundation) is redistributable in
  proprietary software when dynamically linked.
- Strengths: full control over performance (GPU-resident compositing, zero-copy
  paths to hardware encoders), small footprint, licence-neutral.
- Weaknesses: the largest engineering effort; game capture (graphics API hooks)
  is a significant, security-sensitive project on its own.

## Codec patents (applies to every option)

H.264, HEVC and AAC are patent-encumbered in some jurisdictions. Using the
operating system's encoders (Media Foundation, VideoToolbox) or GPU vendor
encoders shifts much of this to the OS or hardware vendor; shipping software
encoders such as x264 or x265 does not. AV1 and Opus are royalty-free. Needs
legal review before release.

## Preliminary recommendation

1. Decide the product licence first, because it decides the engine:
   - **GPL open source** → Option A (libobs) for speed to parity.
   - **Proprietary or permissive** → Option B for the first release (pipelines,
     RTMP, encoders), with Option C components (wgpu compositor, native capture)
     replacing pieces over time.
2. Milestone 2 starts with a two-week spike: build a minimal adapter for A and
   for B that captures one display and one microphone, composites them,
   encodes with a hardware encoder, and pushes RTMP to a local test server.
   Measure CPU, GPU, memory and latency on low-, mid- and high-end machines.
3. Record the decision as ADR-0005 and update this ADR to "Superseded" or
   "Accepted".

## Consequences for code written now

- No engine type outside an adapter crate. Reviewers reject violations.
- Plugin APIs (Milestone 7) must not assume in-process native plugins, since
  that choice interacts with the GPL question.
- The product is marked `UNLICENSED` in manifests until this is decided.

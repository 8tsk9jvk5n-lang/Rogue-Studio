# ADR-0011: Offline voice commands

- Status: Accepted
- Date: 2026-12-19

## Context

Requested: voice assistance, e.g. say "death counter add one" to add one to a
counter. A streamer's microphone is live during a stream, so voice control
must not turn everything they say into text, must not send audio anywhere,
must cope with game audio and chat in the room, and must work on Windows
and macOS without accounts or cloud keys.

Options considered:

- **Cloud speech APIs** (Google, Azure, Deepgram): accurate, but audio leaves
  the computer, need keys and billing, and add latency. Rejected.
- **OS speech APIs** (Windows.Media.SpeechRecognition, macOS
  SFSpeechRecognizer): free, but two different engines, languages depend on
  installed OS packs, macOS may use Apple's servers, and neither has
  command-only grammars on both systems.
- **whisper.cpp**: excellent free-form transcription, but it transcribes
  everything (the opposite of what we want), is heavy without a GPU, and has
  no phrase grammar.
- **Vosk** (Apache-2.0, Kaldi-based): offline, about 40 MB per language,
  real-time on a laptop CPU, and **grammar-limited recognition**: the
  recognizer can only output the phrases it is given, everything else is
  `[unk]`.

## Decision

1. **Vosk with a grammar built from the enabled Voice command workflows.**
   Ordinary speech is never transcribed; the Heard list can only ever contain
   command words. Audio is processed in memory and dropped.
2. **Voice is an automation trigger** (`Trigger::VoiceCommand { phrases }`),
   so everything automation can do can be done by voice, with the same
   safeguards (cooldowns, rate limits, run log). `{number}` in a phrase
   expands to the language's number words (zero to twenty, thirty, forty,
   fifty, a hundred) and the spoken number becomes `{number}`/`{amount}`.
3. **Three listening modes.** Wake word (default; "rogue, …" in English),
   push-to-talk (a global key held while speaking; works in games), and
   always (phrases need at least two words). In wake-word mode speech
   without the wake word is ignored and not logged.
4. **Matching is whole-phrase and confidence-gated** (pure logic in
   `rogue-studio-core::voice`, unit-tested). Vosk can return several phrases
   in one breath and `[unk]` around them; only complete phrases count, each
   word must reach the confidence threshold (default 60%).
5. **Phrases are checked against the model's vocabulary** (`vosk_model_find_word`);
   a phrase with an unknown word, or an unknown wake word, is reported in the
   editor and on the Voice panel instead of silently never matching.
6. **Packaging.** The Vosk library is loaded at runtime (like libobs), so the
   app runs without it. `npm run fetch-voice` (also run by `npm run
   fetch-obs`) downloads it from the official PyPI packages with pinned
   SHA-256 (Windows and Linux 0.3.45, macOS 0.3.44 universal, the last macOS
   build) into the bundle. **Models are not bundled**: the user downloads the
   language they choose from alphacephei.com in the app; size and SHA-256 are
   pinned in the code, the file is checked before it is unpacked, and paths
   that would leave the models folder are refused.
7. **Microphone capture with cpal** (Apache-2.0): WASAPI on Windows,
   Core Audio on macOS, ALSA/PulseAudio on Linux. Independent of the libobs
   mic source, so voice works with the stream mic muted and before the engine
   starts. The device list is the system's; ALSA software plugins are hidden.
8. **Overlay text shows variables** (`{var.NAME}`), so a voice-driven counter
   can be on stream.

## Licensing

Vosk, its models and cpal are Apache-2.0; the Windows build of Vosk ships
MinGW runtime DLLs (GPL-3.0 with the GCC Runtime Library Exception, and
winpthreads under MIT/ZPL). Apache-2.0 is compatible with GPL-3.0 but not
GPL-2.0-only. Rogue Studio is GPL-2.0-or-later (ADR-0005), so builds that
include Vosk are distributed under GPL-3.0. Source files keep their
GPL-2.0-or-later notices.

## Consequences

- One small model per language: accuracy is good for short commands, not
  for long free-form sentences (by design).
- A voice-model download (about 40 MB) is needed once per language.
- Push-to-talk keys are global shortcuts: another app may already own one.

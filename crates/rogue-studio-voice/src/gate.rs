//! Lets the recogniser sleep through silence.
//!
//! Recognition is the expensive part of voice commands and a quiet room says
//! nothing, so after a pause the audio is held back until there is sound
//! again. The moment before that sound is kept and passed on too, so the
//! start of a word isn't lost. The gate errs on the side of listening:
//! anything louder than a whisper across the room always opens it.

use std::collections::VecDeque;

/// Always sound, however noisy the room (about -46 dBFS).
const SURELY_SOUND: f32 = 0.005;
/// Never sound (about -66 dBFS): below this only a muted or gated microphone.
const SURELY_QUIET: f32 = 0.0005;
/// Sound is this much louder than the room.
const ABOVE_ROOM: f32 = 1.6;
/// The recogniser needs a pause to end a phrase, so it hears this much of it.
const LISTEN_ON_MS: usize = 2_000;
/// Kept from before the sound.
const LEAD_IN_MS: usize = 400;

pub struct SilenceGate {
    rate: usize,
    /// Loudness of the room: falls at once, rises slowly.
    room: f32,
    /// Samples since the last sound.
    quiet: usize,
    held: VecDeque<i16>,
}

impl SilenceGate {
    pub fn new(sample_rate: u32) -> Self {
        SilenceGate { rate: sample_rate.max(1) as usize, room: SURELY_SOUND, quiet: 0, held: VecDeque::new() }
    }

    fn samples(&self, ms: usize) -> usize {
        self.rate * ms / 1000
    }

    /// `level`: loudness of `samples`, 0–1. Returns what to recognise now.
    pub fn pass<'a>(&mut self, samples: &'a [i16], level: f32) -> Option<std::borrow::Cow<'a, [i16]>> {
        let sound = level > (self.room * ABOVE_ROOM).clamp(SURELY_QUIET, SURELY_SOUND);
        // About 3 s to follow a room that got louder (a fan switched on).
        let rise = 1.0 + samples.len() as f32 / self.rate as f32 / 3.0;
        self.room = level.clamp(SURELY_QUIET / 4.0, self.room.max(SURELY_QUIET / 4.0) * rise);
        self.quiet = if sound { 0 } else { self.quiet.saturating_add(samples.len()) };
        if self.quiet <= self.samples(LISTEN_ON_MS) {
            if self.held.is_empty() {
                return Some(samples.into());
            }
            let mut out: Vec<i16> = self.held.drain(..).collect();
            out.extend_from_slice(samples);
            return Some(out.into());
        }
        self.held.extend(samples);
        let extra = self.held.len().saturating_sub(self.samples(LEAD_IN_MS));
        self.held.drain(..extra);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 16_000;

    /// Feeds `ms` of 10 ms chunks; returns how many samples got through.
    fn feed(g: &mut SilenceGate, ms: usize, level: f32) -> usize {
        (0..ms / 10).filter_map(|_| g.pass(&[1; 160], level).map(|s| s.len())).sum()
    }

    #[test]
    fn silence_is_skipped_and_the_start_of_speech_kept() {
        let mut g = SilenceGate::new(RATE);
        feed(&mut g, 3_000, 0.0003);
        assert_eq!(feed(&mut g, 5_000, 0.0003), 0, "a quiet room isn't recognised");
        // First chunk of speech comes with the 400 ms before it.
        assert_eq!(g.pass(&[1; 160], 0.05).unwrap().len(), 6_400 + 160);
        assert_eq!(feed(&mut g, 1_000, 0.05), 16_000, "speech passes whole");
        assert_eq!(feed(&mut g, 2_000, 0.0003), 32_000, "and the pause that ends the phrase");
        assert_eq!(feed(&mut g, 1_000, 0.0003), 0);
    }

    #[test]
    fn quiet_speech_and_noisy_rooms_are_heard() {
        let mut g = SilenceGate::new(RATE);
        feed(&mut g, 8_000, 0.001);
        assert!(g.pass(&[1; 160], 0.002).is_some(), "soft speech above a quiet room");
        let mut g = SilenceGate::new(RATE);
        assert_eq!(feed(&mut g, 10_000, 0.006), 160_000, "a loud room is never skipped");
    }

    #[test]
    fn every_recorded_command_gets_through_whole() {
        for f in ["add-one", "add-three", "add-ninety-nine", "brb", "chatter", "es-sumar-dos"] {
            let bytes = std::fs::read(format!("{}/tests/fixtures/{f}.wav", env!("CARGO_MANIFEST_DIR"))).unwrap();
            let (rate, said) = crate::read_wav(&bytes).unwrap();
            // A room with a little noise, then the command, 20 dB quieter than recorded.
            let quiet = |n: usize| (0..n).map(|i| ((i * 7919) % 7) as i16 - 3).collect::<Vec<_>>();
            let said: Vec<i16> = said.iter().map(|s| s / 10).collect();
            let mut g = SilenceGate::new(rate);
            let mut heard = Vec::new();
            for (audio, keep) in [(quiet(rate as usize * 6), false), (said.clone(), true), (quiet(rate as usize), true)] {
                for c in audio.chunks(rate as usize / 100) {
                    let out = g.pass(c, crate::capture::rms(c));
                    if keep {
                        heard.extend(out.into_iter().flat_map(|o| o.into_owned()));
                    }
                }
            }
            let first = said.iter().position(|s| s.abs() > 60).unwrap();
            let whole = &said[first..];
            assert!(heard.windows(whole.len()).any(|w| w == whole), "{f} arrives complete");
        }
    }
}

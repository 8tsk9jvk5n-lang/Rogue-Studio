//! Offline voice commands: microphone capture (cpal) and grammar-limited
//! speech recognition (Vosk, loaded at runtime). Audio never leaves the
//! computer and is not stored; only the recognised command words are kept.

pub mod capture;
pub mod gate;
pub mod vosk;

pub use gate::SilenceGate;
pub use capture::{Capture, InputDevice, input_devices};
pub use vosk::{Heard, Model, Recognizer, Vosk};

/// Reads a 16-bit PCM WAV file (mono or the first channel), for tests and
/// the "test with a recording" tool. Returns (sample rate, samples).
pub fn read_wav(bytes: &[u8]) -> Result<(u32, Vec<i16>), String> {
    let bad = || "Not a 16-bit PCM WAV file.".to_string();
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad());
    }
    let (mut pos, mut rate, mut channels, mut bits) = (12usize, 0u32, 0u16, 0u16);
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().map_err(|_| bad())?) as usize;
        let body = bytes.get(pos + 8..(pos + 8 + len).min(bytes.len())).ok_or_else(bad)?;
        if id == b"fmt " && body.len() >= 16 {
            if u16::from_le_bytes([body[0], body[1]]) != 1 {
                return Err(bad());
            }
            channels = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            if bits != 16 || channels == 0 {
                return Err(bad());
            }
            let step = channels as usize * 2;
            let samples = body.chunks_exact(step).map(|f| i16::from_le_bytes([f[0], f[1]])).collect();
            return Ok((rate, samples));
        }
        pos += 8 + len + (len & 1);
    }
    Err(bad())
}

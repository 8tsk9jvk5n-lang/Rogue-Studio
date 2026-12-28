//! Microphone capture with cpal: mono 16-bit samples at the device's own
//! rate (Vosk resamples), delivered in chunks over a channel.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::Arc;
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;

/// A microphone the system reports.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InputDevice {
    /// Stable id to save and reopen (cpal's device id).
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// The system's microphones. Empty when there are none (never invented).
pub fn input_devices() -> Result<Vec<InputDevice>, String> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.id().ok()).map(|id| id.to_string());
    let mut out = Vec::new();
    for d in host.input_devices().map_err(|e| format!("Could not list microphones: {e}"))? {
        let Ok(id) = d.id() else { continue };
        let id = id.to_string();
        if is_alsa_plugin(&id) {
            continue;
        }
        let name = d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| id.clone());
        out.push(InputDevice { is_default: default.as_deref() == Some(id.as_str()), id, name });
    }
    Ok(out)
}

/// ALSA lists software plugins (resamplers, mixers, "discard") as devices;
/// they aren't microphones.
fn is_alsa_plugin(id: &str) -> bool {
    const PLUGINS: &[&str] = &["null", "lavrate", "samplerate", "speexrate", "speex", "upmix", "vdownmix", "oss", "jack", "a52", "usbstream"];
    id.strip_prefix("alsa:").is_some_and(|name| PLUGINS.contains(&name))
}

/// A chunk of microphone audio.
pub struct Chunk {
    pub samples: Vec<i16>,
}

/// A running capture. Dropping it stops the microphone.
pub struct Capture {
    pub sample_rate: u32,
    pub device_name: String,
    pub audio: Receiver<Chunk>,
    level: Arc<AtomicU32>,
    stop: Option<SyncSender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    /// Opens the microphone with this id, or the system default.
    pub fn open(device_id: Option<&str>) -> Result<Capture, String> {
        let (ready_tx, ready_rx) = sync_channel::<Result<(u32, String), String>>(1);
        let (audio_tx, audio_rx) = sync_channel::<Chunk>(64);
        let (stop_tx, stop_rx) = sync_channel::<()>(1);
        let level = Arc::new(AtomicU32::new(0));
        let level2 = level.clone();
        let id = device_id.map(str::to_string);
        // cpal streams can't move between threads on every system, so one
        // thread owns the stream for its whole life.
        let thread = std::thread::Builder::new()
            .name("voice-mic".into())
            .spawn(move || {
                let stream = match build(id.as_deref(), audio_tx, level2) {
                    Ok((stream, rate, name)) => {
                        let _ = ready_tx.send(Ok((rate, name)));
                        stream
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let _ = stop_rx.recv();
                drop(stream);
            })
            .map_err(|e| e.to_string())?;
        let (sample_rate, device_name) = ready_rx.recv().map_err(|_| "The microphone thread stopped.".to_string())??;
        Ok(Capture { sample_rate, device_name, audio: audio_rx, level, stop: Some(stop_tx), thread: Some(thread) })
    }

    /// Recent loudness, 0–1 (RMS of the last chunk).
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

type Built = (cpal::Stream, u32, String);

fn build(device_id: Option<&str>, tx: SyncSender<Chunk>, level: Arc<AtomicU32>) -> Result<Built, String> {
    let host = cpal::default_host();
    let device = match device_id {
        Some(id) => {
            let parsed = id.parse().map_err(|_| "The saved microphone id is not valid; choose the microphone again.".to_string())?;
            host.device_by_id(&parsed).ok_or_else(|| "The chosen microphone isn't connected.".to_string())?
        }
        None => host.default_input_device().ok_or_else(|| "No microphone found.".to_string())?,
    };
    let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "Microphone".into());
    let config = device.default_input_config().map_err(|e| format!("{name} can't be opened: {e}"))?;
    let rate = config.sample_rate();
    let channels = config.channels() as usize;
    let err = |e: cpal::Error| tracing::warn!(error = %e, "microphone");
    macro_rules! stream {
        ($t:ty, $conv:expr) => {{
            let tx = tx.clone();
            let level = level.clone();
            device.build_input_stream(
                config.clone().into(),
                move |data: &[$t], _: &cpal::InputCallbackInfo| {
                    let conv = $conv;
                    let samples: Vec<i16> = data.chunks(channels.max(1)).map(|f| {
                        let sum: i32 = f.iter().map(|s| conv(*s) as i32).sum();
                        (sum / f.len() as i32) as i16
                    }).collect();
                    level.store(rms(&samples).to_bits(), Ordering::Relaxed);
                    // A full channel means recognition is behind: drop audio
                    // rather than block the audio thread.
                    let _ = tx.try_send(Chunk { samples });
                },
                err,
                None,
            )
        }};
    }
    let stream = match config.sample_format() {
        cpal::SampleFormat::I16 => stream!(i16, |s: i16| s),
        cpal::SampleFormat::U16 => stream!(u16, |s: u16| (s as i32 - 32768) as i16),
        cpal::SampleFormat::I32 => stream!(i32, |s: i32| (s >> 16) as i16),
        cpal::SampleFormat::F32 => stream!(f32, |s: f32| (s.clamp(-1.0, 1.0) * 32767.0) as i16),
        f => return Err(format!("{name} uses an audio format Rogue Studio can't read ({f:?})."))
    }
    .map_err(|e| format!("{name} can't be opened: {e}"))?;
    stream.play().map_err(|e| format!("{name} can't start: {e}"))?;
    Ok((stream, rate, name))
}

/// Root-mean-square loudness, 0–1.
pub fn rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| (s as f64 / 32768.0).powi(2)).sum();
    (sum / samples.len() as f64).sqrt() as f32
}

//! Streaming outputs: any number at once, one per destination.
//!
//! Outputs whose encoding settings match share a video and an audio encoder
//! (one encode, several uploads), which is what keeps multistreaming cheap.
//! Encoders are reference-counted here and released with their last output.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use rogue_studio_core::media::{OutputState, OutputStats, Reconnect, StreamEncoding, StreamTarget};
use rogue_studio_core::{CoreError, CoreResult};

use crate::{Inner, NO_STOP, Ptr, cstr, from_c, on_output_stop, platform, stop_reason};

pub(crate) struct Stream {
    stop_code: Arc<AtomicI64>,
    output: Ptr,
    service: Ptr,
    video_key: String,
    audio_key: String,
    encoder_id: String,
    started: Instant,
    ever_live: bool,
    last_sample: Option<(Instant, u64)>,
    /// Shown until the next sample; asking twice in a row doesn't blank it.
    bitrate: Option<f64>,
    sent: Totals,
}

pub(crate) struct SharedEncoder {
    ptr: Ptr,
    users: usize,
}

#[derive(Default)]
pub(crate) struct Outputs {
    streams: HashMap<String, Stream>,
    encoders: HashMap<String, SharedEncoder>,
    /// Why an output stopped on its own, kept until it is restarted or cleared.
    last_errors: HashMap<String, String>,
}

/// Outputs with the same key share an encoder.
pub(crate) fn video_key(encoder: &str, kbps: u32, keyframe_sec: u32) -> String {
    format!("v|{encoder}|{kbps}|{keyframe_sec}")
}

impl Outputs {
    /// Any output that is live, or still trying to be.
    pub(crate) fn any_wanted(&self, api: &crate::ffi::Api) -> bool {
        self.any_active(api) || self.streams.values().any(|s| !s.ever_live && s.stop_code.load(Ordering::SeqCst) == NO_STOP && s.started.elapsed() < Duration::from_secs(30))
    }

    pub(crate) fn any_active(&self, api: &crate::ffi::Api) -> bool {
        self.streams.values().any(|s| unsafe { (api.obs_output_active)(s.output) || (api.obs_output_reconnecting)(s.output) })
    }
}

/// Bytes, frames and dropped frames of a whole stream: libobs starts counting
/// again after every reconnect.
#[derive(Default)]
struct Totals {
    before: [u64; 3],
    last: [u64; 3],
}

impl Totals {
    fn add(&mut self, now: [u64; 3]) -> (u64, u64, u64) {
        for (n, value) in now.into_iter().enumerate() {
            if value < self.last[n] {
                self.before[n] += self.last[n];
            }
            self.last[n] = value;
        }
        let sum = |n: usize| self.before[n] + self.last[n];
        (sum(0), sum(1), sum(2))
    }
}

impl Inner {
    fn encoder_users(&self, key: &str) -> usize {
        self.outputs.encoders.get(key).map_or(0, |e| e.users)
    }

    pub(crate) fn acquire_encoder(&mut self, key: &str, create: impl FnOnce() -> CoreResult<Ptr>) -> CoreResult<Ptr> {
        if let Some(e) = self.outputs.encoders.get_mut(key) {
            e.users += 1;
            return Ok(e.ptr);
        }
        let ptr = create()?;
        self.outputs.encoders.insert(key.to_string(), SharedEncoder { ptr, users: 1 });
        Ok(ptr)
    }

    pub(crate) fn release_encoder(&mut self, key: &str) {
        let last = match self.outputs.encoders.get_mut(key) {
            Some(e) => {
                e.users -= 1;
                e.users == 0
            }
            None => false,
        };
        if last && let Some(e) = self.outputs.encoders.remove(key) {
            unsafe { (self.api.obs_encoder_release)(e.ptr) };
        }
    }

    pub(crate) fn release_output(&mut self, id: &str) {
        let Some(s) = self.outputs.streams.remove(id) else { return };
        unsafe {
            let sh = (self.api.obs_output_get_signal_handler)(s.output);
            if !sh.is_null() {
                (self.api.signal_handler_disconnect)(sh, c"stop".as_ptr(), on_output_stop, Arc::as_ptr(&s.stop_code) as Ptr);
            }
            if (self.api.obs_output_active)(s.output) || (self.api.obs_output_reconnecting)(s.output) {
                (self.api.obs_output_stop)(s.output);
            }
            (self.api.obs_output_release)(s.output);
            (self.api.obs_service_release)(s.service);
        }
        self.release_encoder(&s.video_key);
        self.release_encoder(&s.audio_key);
    }

    pub(crate) fn release_all_outputs(&mut self) {
        let ids: Vec<String> = self.outputs.streams.keys().cloned().collect();
        for id in ids {
            self.release_output(&id);
        }
    }

    pub(crate) fn start_output(&mut self, id: &str, target: &StreamTarget, enc: &StreamEncoding, reconnect: Reconnect) -> CoreResult<()> {
        target.validate()?;
        enc.validate()?;
        if reconnect.retries > 100 || !(1..=60).contains(&reconnect.delay_sec) {
            return Err(CoreError::validation("Reconnect settings are out of range."));
        }
        if let Some(s) = self.outputs.streams.get(id) {
            let running = unsafe { (self.api.obs_output_active)(s.output) || (self.api.obs_output_reconnecting)(s.output) };
            let connecting = !s.ever_live && s.started.elapsed() < Duration::from_secs(30);
            if running || connecting {
                return Err(CoreError::Conflict("This destination is already live.".into()));
            }
            self.release_output(id);
        }
        if !self.output_types.iter().any(|t| t == "rtmp_output") {
            return Err(CoreError::Engine("The RTMP output plugin (obs-outputs) is not installed.".into()));
        }
        let video_id = match &enc.video_encoder {
            Some(e) if self.encoder_types.contains(e) => e.clone(),
            Some(e) => return Err(CoreError::validation(format!("The encoder \"{e}\" is not available on this computer."))),
            None => self
                .video_encoders()
                .into_iter()
                .find(|e| platform::VIDEO_ENCODER_PREFERENCE.contains(&e.as_str()))
                .ok_or_else(|| CoreError::Engine("No supported H.264 video encoder is available.".into()))?,
        };
        let audio_id = self
            .first_available(platform::AUDIO_ENCODER_PREFERENCE, &self.encoder_types)
            .ok_or_else(|| CoreError::Engine("No AAC audio encoder is available.".into()))?
            .to_string();
        let video_key = video_key(&video_id, enc.video_bitrate_kbps, enc.keyframe_interval_sec);
        let audio_key = format!("a|{audio_id}|{}", enc.audio_bitrate_kbps);

        self.full_speed()?;
        let api = self.api.clone();
        let null = std::ptr::null_mut();
        let venc = self.acquire_encoder(&video_key, || {
            let vs = crate::Data { api: &api, ptr: unsafe { (api.obs_data_create)() } };
            vs.str("rate_control", "CBR")?.int("bitrate", enc.video_bitrate_kbps as i64)?.int("keyint_sec", enc.keyframe_interval_sec as i64)?;
            if video_id == "obs_x264" {
                vs.str("preset", "veryfast")?.str("profile", "main")?;
            }
            let (vid, name) = (cstr(&video_id)?, cstr(&format!("stream-video {}k", enc.video_bitrate_kbps))?);
            let p = unsafe { (api.obs_video_encoder_create)(vid.as_ptr(), name.as_ptr(), vs.ptr, null) };
            if p.is_null() {
                return Err(CoreError::Engine(format!("Could not create the {video_id} video encoder.")));
            }
            unsafe { (api.obs_encoder_set_video)(p, (api.obs_get_video)()) };
            Ok(p)
        })?;
        let aenc = match self.acquire_encoder(&audio_key, || {
            let as_ = crate::Data { api: &api, ptr: unsafe { (api.obs_data_create)() } };
            as_.int("bitrate", enc.audio_bitrate_kbps as i64)?;
            let (aid, name) = (cstr(&audio_id)?, cstr(&format!("stream-audio {}k", enc.audio_bitrate_kbps))?);
            let p = unsafe { (api.obs_audio_encoder_create)(aid.as_ptr(), name.as_ptr(), as_.ptr, 0, null) };
            if p.is_null() {
                return Err(CoreError::Engine("Could not create the AAC audio encoder.".into()));
            }
            unsafe { (api.obs_encoder_set_audio)(p, (api.obs_get_audio)()) };
            Ok(p)
        }) {
            Ok(p) => p,
            Err(e) => {
                self.release_encoder(&video_key);
                return Err(e);
            }
        };
        let fail = |me: &mut Inner, msg: String| {
            me.release_encoder(&video_key);
            me.release_encoder(&audio_key);
            Err(CoreError::Engine(msg))
        };

        let ss = self.data();
        ss.str("server", target.server_url.trim())?.str("key", target.stream_key.expose_secret())?.bool("use_auth", false)?;
        let (svc_id, out_id) = (cstr("rtmp_custom")?, cstr("rtmp_output")?);
        let (svc_name, out_name) = (cstr(&format!("service {id}"))?, cstr(&format!("stream {id}"))?);
        unsafe {
            let svc = (api.obs_service_create)(svc_id.as_ptr(), svc_name.as_ptr(), ss.ptr, null);
            drop(ss);
            let out = (api.obs_output_create)(out_id.as_ptr(), out_name.as_ptr(), null, null);
            if svc.is_null() || out.is_null() {
                if !svc.is_null() {
                    (api.obs_service_release)(svc);
                }
                if !out.is_null() {
                    (api.obs_output_release)(out);
                }
                return fail(self, "libobs could not create the streaming output.".into());
            }
            (api.obs_output_set_video_encoder)(out, venc);
            (api.obs_output_set_audio_encoder)(out, aenc, 0);
            (api.obs_output_set_service)(out, svc);
            (api.obs_output_set_reconnect_settings)(out, reconnect.retries as i32, reconnect.delay_sec as i32);
            let stop_code = Arc::new(AtomicI64::new(NO_STOP));
            let sh = (api.obs_output_get_signal_handler)(out);
            if !sh.is_null() {
                (api.signal_handler_connect)(sh, c"stop".as_ptr(), on_output_stop, Arc::as_ptr(&stop_code) as Ptr);
            }
            if !(api.obs_output_start)(out) {
                let err = from_c((api.obs_output_get_last_error)(out));
                if !sh.is_null() {
                    (api.signal_handler_disconnect)(sh, c"stop".as_ptr(), on_output_stop, Arc::as_ptr(&stop_code) as Ptr);
                }
                (api.obs_output_release)(out);
                (api.obs_service_release)(svc);
                let msg = err.map(|e| rogue_studio_core::redact::sanitize(&e)).unwrap_or_else(|| "the output refused to start".into());
                return fail(self, format!("Could not start streaming: {msg}."));
            }
            tracing::info!(output = %id, encoder = %video_id, kbps = enc.video_bitrate_kbps, shared = self.encoder_users(&video_key) > 1, "output starting");
            self.outputs.last_errors.remove(id);
            self.outputs.streams.insert(
                id.to_string(),
                Stream {
                    stop_code,
                    output: out,
                    service: svc,
                    video_key,
                    audio_key,
                    encoder_id: video_id,
                    started: Instant::now(),
                    ever_live: false,
                    last_sample: None,
                    bitrate: None,
                    sent: Totals::default(),
                },
            );
        }
        Ok(())
    }

    pub(crate) fn stop_output(&mut self, id: &str) {
        if self.outputs.streams.contains_key(id) {
            tracing::info!(output = %id, "output stopping");
        }
        self.release_output(id);
        self.outputs.last_errors.remove(id);
    }

    pub(crate) fn output_stats(&mut self, id: &str) -> OutputStats {
        let api = self.api.clone();
        let shared = self.outputs.streams.get(id).map(|s| self.encoder_users(&s.video_key) > 1).unwrap_or(false);
        let Some(s) = self.outputs.streams.get_mut(id) else {
            let mut st = OutputStats::idle();
            if let Some(e) = self.outputs.last_errors.get(id) {
                st.state = OutputState::Stopped { error: Some(e.clone()) };
            }
            return st;
        };
        let (active, reconnecting, bytes, frames, dropped, connect, err) = unsafe {
            (
                (api.obs_output_active)(s.output),
                (api.obs_output_reconnecting)(s.output),
                (api.obs_output_get_total_bytes)(s.output),
                (api.obs_output_get_total_frames)(s.output).max(0) as u64,
                (api.obs_output_get_frames_dropped)(s.output).max(0) as u64,
                (api.obs_output_get_connect_time_ms)(s.output),
                from_c((api.obs_output_get_last_error)(s.output)),
            )
        };
        let now = Instant::now();
        let (bytes, frames, dropped) = s.sent.add([bytes, frames, dropped]);
        if let Some((t, b)) = s.last_sample {
            let ms = now.duration_since(t).as_millis() as f64;
            if ms >= 250.0 {
                s.bitrate = Some((bytes.saturating_sub(b) as f64 * 8.0) / ms);
            }
        }
        let bitrate = s.bitrate;
        if s.last_sample.is_none_or(|(t, _)| now.duration_since(t) >= Duration::from_millis(250)) {
            s.last_sample = Some((now, bytes));
        }
        if active && bytes > 0 {
            s.ever_live = true;
        }
        let elapsed = now.duration_since(s.started);
        let stop_code = s.stop_code.load(Ordering::SeqCst);
        let state = if stop_code != NO_STOP && !active && !reconnecting {
            OutputState::Stopped { error: stop_reason(stop_code, err.as_deref()) }
        } else if reconnecting {
            OutputState::Reconnecting
        } else if active {
            if s.ever_live { OutputState::Live } else { OutputState::Connecting }
        } else if s.ever_live || err.is_some() || elapsed > Duration::from_secs(30) {
            let msg = err
                .map(|e| rogue_studio_core::redact::sanitize(&e))
                .or_else(|| (!s.ever_live).then(|| "Could not connect to the server. Check the server URL and stream key.".to_string()));
            OutputState::Stopped { error: msg }
        } else {
            OutputState::Connecting
        };
        let stats = OutputStats {
            state: state.clone(),
            video_encoder: Some(s.encoder_id.clone()),
            total_bytes: bytes,
            total_frames: frames,
            dropped_frames: dropped,
            bitrate_kbps: if matches!(state, OutputState::Live) { bitrate } else { None },
            connect_time_ms: (connect > 0).then_some(connect as u32),
            uptime_ms: s.ever_live.then_some(elapsed.as_millis() as u64),
            encoder_shared: shared,
        };
        if let OutputState::Stopped { error } = state {
            if let Some(e) = error {
                self.outputs.last_errors.insert(id.to_string(), e);
            }
            self.release_output(id);
        }
        stats
    }
}

#[cfg(test)]
mod totals_tests {
    use super::Totals;

    #[test]
    fn a_reconnect_keeps_what_was_sent_before() {
        let mut t = Totals::default();
        assert_eq!(t.add([100, 10, 0]), (100, 10, 0));
        assert_eq!(t.add([500, 50, 2]), (500, 50, 2));
        // Reconnected: some counters start again, others may not.
        assert_eq!(t.add([0, 50, 0]), (500, 50, 2));
        assert_eq!(t.add([300, 60, 1]), (800, 60, 3));
    }
}

//! Milestone 3 engine features: scene building with transitions, Studio-mode
//! preview scene, filters, recording and the replay buffer.
//!
//! Every program change builds a fresh libobs scene from cached sources and
//! hands it to the transition source on output channel 0, either as a cut
//! (`obs_transition_set`) or animated (`obs_transition_start`). Sources are
//! cached by (spec, filters) and shared between the program scene, the
//! Studio-mode preview scene and a scene mid-transition.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Instant;

use rogue_studio_core::media::{
    FilterSpec, ProgramItem, ProgramSpec, RecordingRequest, RecordingState, RecordingStats, ReplayRequest, ReplayStatus,
    SourceSpec, TransitionKind, TransitionSpec,
};
use rogue_studio_core::settings::RecordingContainer;
use rogue_studio_core::{CoreError, CoreResult};

use crate::ffi::{self, Ptr};
use crate::preview::Preview;
use crate::{Inner, NO_STOP, cstr, from_c, on_output_stop, platform, stop_reason};

/// Cache key: a source is shared only where spec *and* filters match.
pub fn source_key(spec: &SourceSpec, filters: &[FilterSpec]) -> String {
    serde_json::to_string(&(spec, filters)).unwrap_or_default()
}

pub struct StudioView {
    pub scene: Ptr,
    /// Running while the Studio page is on screen.
    pub preview: Option<Preview>,
    pub keys: Vec<String>,
    /// Every source could be built.
    pub whole: bool,
}

pub struct Recording {
    pub output: Ptr,
    /// Shared encoder, see `Inner::video_encoder`.
    pub video_key: String,
    pub audio_encoders: Vec<Ptr>,
    pub path: PathBuf,
    pub started: Instant,
    pub stop_code: Arc<AtomicI64>,
}

pub struct Replay {
    pub output: Ptr,
    /// Shared encoder, see `Inner::video_encoder`.
    pub video_key: String,
    pub audio_encoder: Ptr,
    pub directory: PathBuf,
    pub max_seconds: u32,
    pub started: std::time::SystemTime,
    pub saved: Vec<String>,
    pub stop_code: Arc<AtomicI64>,
}

fn transition_id(kind: TransitionKind) -> &'static str {
    match kind {
        TransitionKind::Cut => "cut_transition",
        TransitionKind::Fade => "fade_transition",
        TransitionKind::Swipe => "swipe_transition",
        TransitionKind::Slide => "slide_transition",
        TransitionKind::FadeToColor => "fade_to_color_transition",
        TransitionKind::Stinger => "obs_stinger_transition",
    }
}

impl Inner {
    // -------------------------------------------------------- transitions

    pub(crate) fn create_transition(&self, spec: &TransitionSpec) -> CoreResult<Ptr> {
        let d = self.data();
        if spec.kind == TransitionKind::Stinger {
            d.str("path", spec.stinger_path.as_deref().unwrap_or_default())?
                .int("transition_point", spec.stinger_point_ms as i64)?
                .int("transition_point_type", 0)?;
        }
        let (id, name) = (cstr(transition_id(spec.kind))?, cstr("program-transition")?);
        let t = unsafe { (self.api.obs_source_create_private)(id.as_ptr(), name.as_ptr(), d.ptr) };
        if t.is_null() {
            return Err(CoreError::Engine(format!("The {:?} transition is not available.", spec.kind)));
        }
        Ok(t)
    }

    pub(crate) fn set_transition_spec(&mut self, spec: &TransitionSpec) -> CoreResult<()> {
        spec.validate()?;
        let new = self.create_transition(spec)?;
        unsafe {
            (self.api.obs_transition_set)(new, (self.api.obs_scene_get_source)(self.scene));
            if !self.pace.resting {
                (self.api.obs_set_output_source)(0, new);
            }
            (self.api.obs_source_release)(self.transition);
        }
        self.transition = new;
        self.transition_spec = spec.clone();
        Ok(())
    }

    // -------------------------------------------------------- sources

    fn filter_source(&self, f: &FilterSpec, name: &str) -> CoreResult<Ptr> {
        let d = self.data();
        let id = match *f {
            FilterSpec::NoiseSuppression => {
                d.str("method", "rnnoise")?;
                "noise_suppress_filter_v2"
            }
            FilterSpec::NoiseGate { open_db, close_db } => {
                d.dbl("open_threshold", open_db as f64)?.dbl("close_threshold", close_db as f64)?;
                "noise_gate_filter"
            }
            FilterSpec::Compressor { ratio, threshold_db } => {
                d.dbl("ratio", ratio as f64)?.dbl("threshold", threshold_db as f64)?;
                "compressor_filter"
            }
            FilterSpec::Limiter { threshold_db } => {
                d.dbl("threshold", threshold_db as f64)?;
                "limiter_filter"
            }
            FilterSpec::Gain { db } => {
                d.dbl("db", db as f64)?;
                "gain_filter"
            }
            FilterSpec::Equalizer { low_db, mid_db, high_db } => {
                d.dbl("low", low_db as f64)?.dbl("mid", mid_db as f64)?.dbl("high", high_db as f64)?;
                "basic_eq_filter"
            }
            FilterSpec::ChromaKey { color, similarity, smoothness } => {
                let [_, r, g, b] = color.to_be_bytes();
                let abgr = u32::from_be_bytes([0xFF, b, g, r]);
                d.str("key_color_type", "custom")?
                    .int("key_color", abgr as i64)?
                    .int("similarity", similarity as i64)?
                    .int("smoothness", smoothness as i64)?;
                "chroma_key_filter_v2"
            }
            FilterSpec::ColorCorrection { brightness, contrast, saturation, gamma, opacity } => {
                d.dbl("brightness", brightness as f64)?
                    .dbl("contrast", contrast as f64)?
                    .dbl("saturation", saturation as f64)?
                    .dbl("gamma", gamma as f64)?
                    .dbl("opacity", opacity as f64)?;
                "color_filter_v2"
            }
        };
        let (cid, cname) = (cstr(id)?, cstr(name)?);
        let filter = unsafe { (self.api.obs_source_create_private)(cid.as_ptr(), cname.as_ptr(), d.ptr) };
        if filter.is_null() {
            Err(CoreError::Engine(format!("The \"{id}\" filter is not available in this build of libobs.")))
        } else {
            Ok(filter)
        }
    }

    fn build_keyed(&self, item: &ProgramItem, name: &str) -> CoreResult<Ptr> {
        let src = self.build_source(&item.source, name)?;
        for (n, f) in item.filters.iter().enumerate() {
            match self.filter_source(f, &format!("{name}-filter-{n}")) {
                Ok(filter) => unsafe {
                    (self.api.obs_source_filter_add)(src, filter);
                    (self.api.obs_source_release)(filter);
                },
                Err(e) => {
                    unsafe { (self.api.obs_source_release)(src) };
                    return Err(e);
                }
            }
        }
        Ok(src)
    }

    /// Builds a libobs scene for `program` using (and filling) the source
    /// cache. Only the program scene routes audio-only sources to the mixer.
    /// Returns the scene, the cache keys it uses, and the first error from a
    /// source that could not be built (the rest of the scene still works).
    pub(crate) fn build_scene(&mut self, program: &ProgramSpec, is_program: bool) -> (Ptr, Vec<String>, CoreResult<()>) {
        let name = cstr(if is_program { "Program" } else { "Studio preview" }).unwrap_or_default();
        let scene = unsafe { (self.api.obs_scene_create_private)(name.as_ptr()) };
        let mut keys = Vec::new();
        let mut result = Ok(());
        if is_program {
            self.detach_program();
            self.audio_items.clear();
        }
        let (mut desktop_ch, mut mic_ch) = (1u32, 3u32);
        for (n, item) in program.items.iter().enumerate() {
            let key = source_key(&item.source, &item.filters);
            let src = match self.cache.get(&key).copied() {
                Some(s) => s,
                None => match self.build_keyed(item, &format!("source-{}", self.cache.len() + n)) {
                    Ok(s) => {
                        self.cache.insert(key.clone(), s);
                        s
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "source could not be created");
                        if result.is_ok() {
                            result = Err(e);
                        }
                        continue;
                    }
                },
            };
            keys.push(key.clone());
            if is_program && item.source.has_audio() {
                self.apply_audio(&key, src, &item.audio);
                self.audio_items.push((item.id.clone(), key.clone(), item.audio.muted));
            }
            if item.source.is_audio() {
                if is_program {
                    let mic = matches!(item.source, SourceSpec::Microphone { .. });
                    let (ch, limit) = if mic { (&mut mic_ch, 5) } else { (&mut desktop_ch, 2) };
                    if item.visible && *ch <= limit && !self.audio_channels.contains(ch) {
                        unsafe { (self.api.obs_set_output_source)(*ch, src) };
                        self.audio_channels.push(*ch);
                        *ch += 1;
                    }
                }
            } else if let Err(e) = self.add_video(scene, src, &item.transform, item.visible)
                && result.is_ok()
            {
                result = Err(e);
            }
        }
        (scene, keys, result)
    }

    /// Releases cached sources that neither the program nor the Studio-mode
    /// preview uses any more.
    pub(crate) fn release_unused(&mut self) {
        let studio_keys: &[String] = self.studio.as_ref().map(|s| s.keys.as_slice()).unwrap_or(&[]);
        let unused: Vec<String> =
            self.cache.keys().filter(|k| !self.program_keys.contains(k) && !studio_keys.contains(k)).cloned().collect();
        for k in unused {
            if let Some(m) = self.meters.remove(&k) {
                m.destroy(&self.api);
            }
            if let Some(src) = self.cache.remove(&k) {
                self.overlays.forget(src);
                unsafe { (self.api.obs_source_release)(src) };
            }
        }
        self.layers_changed();
    }

    /// Makes `program` the live output, cutting or using the transition.
    pub(crate) fn show_program(&mut self, program: &ProgramSpec, animate: bool) -> CoreResult<()> {
        for item in &program.items {
            item.source.validate()?;
            item.transform.validate()?;
            item.audio.validate()?;
            rogue_studio_core::media::validate_filters(&item.filters, item.source.has_audio(), !item.source.is_audio())?;
        }
        let (scene, keys, result) = self.build_scene(program, true);
        unsafe {
            let dest = (self.api.obs_scene_get_source)(scene);
            let animated = animate
                && self.transition_spec.kind != TransitionKind::Cut
                && (self.api.obs_transition_start)(self.transition, ffi::OBS_TRANSITION_MODE_AUTO, self.transition_spec.duration_ms, dest);
            if !animated {
                (self.api.obs_transition_set)(self.transition, dest);
            }
            // The transition holds its own reference while it animates.
            (self.api.obs_scene_release)(self.scene);
        }
        self.scene = scene;
        self.program_keys = keys;
        self.program = Some(program.clone());
        self.pace.sounding = crate::pace::sounding(program);
        self.pace.heard = crate::pace::heard(program);
        if self.pace.heard {
            self.wake();
        }
        self.release_unused();
        result
    }

    /// After a change of canvas: sources that fit it, and plain colours, which
    /// are as big as the canvas, are made for the new size.
    pub(crate) fn lay_out_again(&mut self) {
        let colours: Vec<String> = self.cache.keys().filter(|k| k.starts_with(r#"[{"kind":"colorFill""#)).cloned().collect();
        for key in colours {
            if let Some(src) = self.cache.remove(&key) {
                // Under a name nobody asks for: released once the new scene is there.
                self.cache.insert(format!("{key} (old canvas)"), src);
            }
        }
        if let Some(program) = self.program.clone()
            && let Err(e) = self.show_program(&program, false)
        {
            tracing::warn!(error = %e, "part of the scene isn't there after the change of canvas");
        }
    }

    // -------------------------------------------------------- studio mode

    pub(crate) fn drop_studio_view(&mut self) {
        if let Some(mut s) = self.studio.take() {
            if let Some(p) = s.preview.take() {
                p.stop();
            }
            unsafe { (self.api.obs_scene_release)(s.scene) };
        }
    }

    pub(crate) fn set_studio(&mut self, program: Option<&ProgramSpec>) -> CoreResult<()> {
        if self.studio.as_ref().is_some_and(|s| s.whole) && self.studio_program.as_ref() == program {
            return Ok(());
        }
        self.drop_studio_view();
        self.studio_program = program.cloned();
        let Some(program) = program else {
            self.release_unused();
            return Ok(());
        };
        let (scene, keys, result) = self.build_scene(program, false);
        self.studio = Some(StudioView { scene, preview: None, keys, whole: result.is_ok() });
        if self.preview.is_some() {
            self.start_preview();
        }
        self.release_unused();
        result
    }

    // -------------------------------------------------------- encoders

    /// A video encoder for the recording or the replay buffer. Two outputs
    /// with the same settings share one: encoding twice would only cost.
    /// Returns the encoder, its id and the key to release it with.
    fn video_encoder(&mut self, bitrate: u32, requested: Option<&str>) -> CoreResult<(Ptr, String, String)> {
        let id = match requested {
            Some(id) if self.encoder_types.iter().any(|t| t == id) => id.to_string(),
            Some(id) => return Err(CoreError::validation(format!("The encoder \"{id}\" is not available on this computer."))),
            None => self
                .video_encoders()
                .into_iter()
                .find(|e| platform::VIDEO_ENCODER_PREFERENCE.contains(&e.as_str()))
                .ok_or_else(|| CoreError::Engine("No supported H.264 video encoder is available.".into()))?,
        };
        // Streams use x264's "main" profile, recordings its default, so those
        // two can't share. Hardware encoders get the same settings for both.
        let software = id == "obs_x264";
        let key = if software { format!("r|{id}|{bitrate}") } else { crate::outputs::video_key(&id, bitrate, 2) };
        let api = self.api.clone();
        let enc = self.acquire_encoder(&key, || {
            let d = crate::Data { api: &api, ptr: unsafe { (api.obs_data_create)() } };
            d.str("rate_control", "CBR")?.int("bitrate", bitrate as i64)?.int("keyint_sec", 2)?;
            if software {
                d.str("preset", "veryfast")?;
            }
            let (cid, cname) = (cstr(&id)?, cstr(&format!("record-video {bitrate}k"))?);
            let enc = unsafe { (api.obs_video_encoder_create)(cid.as_ptr(), cname.as_ptr(), d.ptr, std::ptr::null_mut()) };
            if enc.is_null() {
                return Err(CoreError::Engine(format!("The {id} encoder could not be created.")));
            }
            unsafe { (api.obs_encoder_set_video)(enc, (api.obs_get_video)()) };
            Ok(enc)
        })?;
        Ok((enc, id, key))
    }

    fn audio_encoder(&self, name: &str, mixer: usize) -> CoreResult<Ptr> {
        let id = self
            .first_available(platform::AUDIO_ENCODER_PREFERENCE, &self.encoder_types)
            .ok_or_else(|| CoreError::Engine("No AAC audio encoder is available.".into()))?;
        let d = self.data();
        d.int("bitrate", 160)?;
        let (cid, cname) = (cstr(id)?, cstr(name)?);
        let enc = unsafe { (self.api.obs_audio_encoder_create)(cid.as_ptr(), cname.as_ptr(), d.ptr, mixer, std::ptr::null_mut()) };
        if enc.is_null() {
            return Err(CoreError::Engine("The AAC encoder could not be created.".into()));
        }
        unsafe { (self.api.obs_encoder_set_audio)(enc, (self.api.obs_get_audio)()) };
        Ok(enc)
    }

    fn watch_stop(&self, output: Ptr) -> Arc<AtomicI64> {
        let code = Arc::new(AtomicI64::new(NO_STOP));
        unsafe {
            let sh = (self.api.obs_output_get_signal_handler)(output);
            if !sh.is_null() {
                (self.api.signal_handler_connect)(sh, c"stop".as_ptr(), on_output_stop, Arc::as_ptr(&code) as Ptr);
            }
        }
        code
    }

    fn unwatch_stop(&self, output: Ptr, code: &Arc<AtomicI64>) {
        unsafe {
            let sh = (self.api.obs_output_get_signal_handler)(output);
            if !sh.is_null() {
                (self.api.signal_handler_disconnect)(sh, c"stop".as_ptr(), on_output_stop, Arc::as_ptr(code) as Ptr);
            }
        }
    }

    // -------------------------------------------------------- recording

    pub(crate) fn start_recording(&mut self, req: &RecordingRequest) -> CoreResult<()> {
        if self.recording.is_some() {
            return Err(CoreError::Conflict("Already recording.".into()));
        }
        if !self.output_types.iter().any(|t| t == "ffmpeg_muxer") {
            return Err(CoreError::Engine("The recording output (obs-ffmpeg) is not installed.".into()));
        }
        if req.audio_tracks == 0 || req.audio_tracks > 0b11_1111 {
            return Err(CoreError::validation("Record at least one audio track (tracks 1-6)."));
        }
        self.full_speed()?;
        let (venc, encoder_id, video_key) = self.video_encoder(req.video_bitrate_kbps, req.video_encoder.as_deref())?;
        let mut aencs = Vec::new();
        for track in 0..6 {
            if req.audio_tracks & (1 << track) != 0 {
                match self.audio_encoder(&format!("record-audio-{}", track + 1), track) {
                    Ok(e) => aencs.push(e),
                    Err(e) => {
                        self.release_encoder(&video_key);
                        unsafe {
                            aencs.iter().for_each(|&a| (self.api.obs_encoder_release)(a));
                        }
                        return Err(e);
                    }
                }
            }
        }
        let d = self.data();
        d.str("path", &req.path.to_string_lossy())?;
        if req.container == RecordingContainer::FragmentedMp4 {
            d.str("muxer_settings", "movflags=frag_keyframe+empty_moov+delay_moov")?;
        }
        let (id, name) = (cstr("ffmpeg_muxer")?, cstr("recording")?);
        let out = unsafe { (self.api.obs_output_create)(id.as_ptr(), name.as_ptr(), d.ptr, std::ptr::null_mut()) };
        drop(d);
        let release_all = |me: &mut Self| {
            unsafe {
                if !out.is_null() {
                    (me.api.obs_output_release)(out);
                }
                aencs.iter().for_each(|&a| (me.api.obs_encoder_release)(a));
            }
            me.release_encoder(&video_key);
        };
        if out.is_null() {
            release_all(self);
            return Err(CoreError::Engine("libobs could not create the recording output.".into()));
        }
        unsafe {
            (self.api.obs_output_set_video_encoder)(out, venc);
            for (n, &a) in aencs.iter().enumerate() {
                (self.api.obs_output_set_audio_encoder)(out, a, n);
            }
        }
        let stop_code = self.watch_stop(out);
        if !unsafe { (self.api.obs_output_start)(out) } {
            let err = unsafe { from_c((self.api.obs_output_get_last_error)(out)) };
            self.unwatch_stop(out, &stop_code);
            release_all(self);
            return Err(CoreError::Engine(format!(
                "Recording could not start: {}.",
                err.map(|e| rogue_studio_core::redact::sanitize(&e)).unwrap_or_else(|| "the recording output refused to start".into())
            )));
        }
        tracing::info!(path = %req.path.display(), encoder = %encoder_id, tracks = aencs.len(), "recording started");
        self.recording = Some(Recording { output: out, video_key, audio_encoders: aencs, path: req.path.clone(), started: Instant::now(), stop_code });
        Ok(())
    }

    pub(crate) fn release_recording(&mut self) {
        if let Some(r) = self.recording.take() {
            unsafe {
                if (self.api.obs_output_active)(r.output) {
                    (self.api.obs_output_stop)(r.output);
                    // libobs signals "stop" only after the muxer has finished
                    // writing the file (trailer, duration); wait for that, not
                    // just for the output to go inactive.
                    let deadline = Instant::now() + std::time::Duration::from_secs(15);
                    while r.stop_code.load(Ordering::SeqCst) == NO_STOP && Instant::now() < deadline {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                }
            }
            self.unwatch_stop(r.output, &r.stop_code);
            unsafe {
                (self.api.obs_output_release)(r.output);
                r.audio_encoders.iter().for_each(|&a| (self.api.obs_encoder_release)(a));
            }
            self.release_encoder(&r.video_key);
            tracing::info!(path = %r.path.display(), "recording stopped");
        }
    }

    pub(crate) fn recording_stats(&mut self) -> RecordingStats {
        let Some(r) = &self.recording else { return RecordingStats::idle() };
        let (active, bytes, dropped, err) = unsafe {
            (
                (self.api.obs_output_active)(r.output),
                (self.api.obs_output_get_total_bytes)(r.output),
                (self.api.obs_output_get_frames_dropped)(r.output).max(0) as u64,
                from_c((self.api.obs_output_get_last_error)(r.output)),
            )
        };
        let path = Some(r.path.to_string_lossy().into_owned());
        let code = r.stop_code.load(Ordering::SeqCst);
        if !active && code != NO_STOP {
            let stats = RecordingStats {
                state: RecordingState::Stopped { error: stop_reason(code, err.as_deref()) },
                path,
                bytes,
                duration_ms: r.started.elapsed().as_millis() as u64,
                dropped_frames: dropped,
            };
            self.release_recording();
            return stats;
        }
        RecordingStats { state: RecordingState::Recording, path, bytes, duration_ms: r.started.elapsed().as_millis() as u64, dropped_frames: dropped }
    }

    // -------------------------------------------------------- replay buffer

    pub(crate) fn start_replay(&mut self, req: &ReplayRequest) -> CoreResult<()> {
        if self.replay.is_some() {
            return Err(CoreError::Conflict("The replay buffer is already running.".into()));
        }
        if !self.output_types.iter().any(|t| t == "replay_buffer") {
            return Err(CoreError::Engine("The replay buffer output (obs-ffmpeg) is not installed.".into()));
        }
        std::fs::create_dir_all(&req.directory)?;
        self.full_speed()?;
        let (venc, _, video_key) = self.video_encoder(req.video_bitrate_kbps, None)?;
        let aenc = match self.audio_encoder("replay-audio", 0) {
            Ok(a) => a,
            Err(e) => {
                self.release_encoder(&video_key);
                return Err(e);
            }
        };
        let d = self.data();
        d.str("directory", &req.directory.to_string_lossy())?
            .str("format", "Replay %CCYY-%MM-%DD %hh-%mm-%ss")?
            .str("extension", "mkv")?
            .bool("allow_spaces", true)?
            .int("max_time_sec", req.max_seconds as i64)?
            .int("max_size_mb", req.max_mb as i64)?;
        let (id, name) = (cstr("replay_buffer")?, cstr("replay")?);
        let out = unsafe { (self.api.obs_output_create)(id.as_ptr(), name.as_ptr(), d.ptr, std::ptr::null_mut()) };
        drop(d);
        if out.is_null() {
            unsafe { (self.api.obs_encoder_release)(aenc) };
            self.release_encoder(&video_key);
            return Err(CoreError::Engine("libobs could not create the replay buffer.".into()));
        }
        unsafe {
            (self.api.obs_output_set_video_encoder)(out, venc);
            (self.api.obs_output_set_audio_encoder)(out, aenc, 0);
        }
        let stop_code = self.watch_stop(out);
        if !unsafe { (self.api.obs_output_start)(out) } {
            self.unwatch_stop(out, &stop_code);
            unsafe {
                (self.api.obs_output_release)(out);
                (self.api.obs_encoder_release)(aenc);
            }
            self.release_encoder(&video_key);
            return Err(CoreError::Engine("The replay buffer could not start.".into()));
        }
        tracing::info!(seconds = req.max_seconds, "replay buffer started");
        self.replay = Some(Replay {
            output: out,
            video_key,
            audio_encoder: aenc,
            directory: req.directory.clone(),
            max_seconds: req.max_seconds,
            started: std::time::SystemTime::now(),
            saved: Vec::new(),
            stop_code,
        });
        Ok(())
    }

    pub(crate) fn release_replay(&mut self) {
        if let Some(r) = self.replay.take() {
            self.unwatch_stop(r.output, &r.stop_code);
            unsafe {
                if (self.api.obs_output_active)(r.output) {
                    (self.api.obs_output_stop)(r.output);
                }
                (self.api.obs_output_release)(r.output);
                (self.api.obs_encoder_release)(r.audio_encoder);
            }
            self.release_encoder(&r.video_key);
        }
    }

    pub(crate) fn save_replay(&mut self) -> CoreResult<()> {
        let r = self.replay.as_ref().ok_or_else(|| CoreError::Conflict("Start the replay buffer first.".into()))?;
        let mut cd = ffi::calldata { stack: std::ptr::null_mut(), size: 0, capacity: 0, fixed: false };
        let ok = unsafe {
            let ph = (self.api.obs_output_get_proc_handler)(r.output);
            !ph.is_null() && (self.api.proc_handler_call)(ph, c"save".as_ptr(), &mut cd)
        };
        if ok { Ok(()) } else { Err(CoreError::Engine("The replay buffer could not save.".into())) }
    }

    pub(crate) fn replay_status(&mut self) -> ReplayStatus {
        let Some(r) = self.replay.as_mut() else { return ReplayStatus::default() };
        // Saved files are found on disk: libobs writes them asynchronously.
        if let Ok(dir) = std::fs::read_dir(&r.directory) {
            let mut found: Vec<(std::time::SystemTime, String)> = dir
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("Replay "))
                .filter_map(|e| {
                    let modified = e.metadata().ok()?.modified().ok()?;
                    (modified >= r.started).then(|| (modified, e.path().to_string_lossy().into_owned()))
                })
                .collect();
            found.sort();
            for (_, p) in found {
                if !r.saved.contains(&p) {
                    r.saved.push(p);
                }
            }
        }
        let active = unsafe { (self.api.obs_output_active)(r.output) };
        let code = r.stop_code.load(Ordering::SeqCst);
        let error = (!active && code != NO_STOP).then(|| stop_reason(code, None)).flatten();
        ReplayStatus { active, max_seconds: r.max_seconds, saved: r.saved.clone(), error }
    }
}

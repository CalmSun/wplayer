//! Pure-Rust audio playback engine for WPlayer.
//!
//! A dedicated worker thread owns the cpal output stream and rodio `Player`.
//! The public [`AudioEngine`] handle only exchanges commands and snapshots, so it
//! is cheap to clone and safe to poll from the Tauri host at frame rate.

use std::fs::File;
use std::io::BufReader;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use realfft::RealFftPlanner;
use rodio::source::Source;
use rodio::{Decoder, MixerDeviceSink, Player};
use wplayer_core::{AudioState, AudioStatus};

/// Number of analyser bins exposed to the visualiser.
pub const SPECTRUM_BINS: usize = 48;

/// Parameters for a single load request.
#[derive(Debug, Clone)]
pub struct AudioLoadRequest {
    pub path: String,
    pub track_id: String,
    pub autoplay: bool,
    /// Start position in milliseconds.
    pub start_ms: u64,
    /// Optional known duration (ms) used when metadata probing fails (e.g. streams).
    pub duration_ms: u64,
}

impl AudioLoadRequest {
    pub fn new(path: impl Into<String>, track_id: impl Into<String>) -> Self {
        Self { path: path.into(), track_id: track_id.into(), autoplay: true, start_ms: 0, duration_ms: 0 }
    }
    pub fn autoplay(mut self, yes: bool) -> Self { self.autoplay = yes; self }
    pub fn start_ms(mut self, ms: u64) -> Self { self.start_ms = ms; self }
    pub fn duration_ms(mut self, ms: u64) -> Self { self.duration_ms = ms; self }
}

#[derive(Debug, Clone)]
enum Command {
    Load(AudioLoadRequest),
    Play,
    Pause,
    Toggle,
    Stop,
    Seek(u64),
    SetVolume(f32),
}

/// Shared snapshot between the audio thread and pollers.
struct Shared {
    status: Mutex<AudioStatus>,
    spectrum: Mutex<Vec<f32>>,
    /// Monotonic counter bumped whenever a new spectrum frame is produced.
    spectrum_version: AtomicU64,
}

/// Thread-safe handle to the playback worker.
#[derive(Clone)]
pub struct AudioEngine {
    shared: Arc<Shared>,
    tx: Arc<Mutex<Sender<Command>>>,
}

impl Default for AudioEngine {
    fn default() -> Self { Self::new() }
}

impl AudioEngine {
    /// Create the engine and spawn its worker thread.
    pub fn new() -> Self {
        let shared = Arc::new(Shared {
            status: Mutex::new(AudioStatus {
                state: AudioState::Idle,
                position_ms: 0,
                duration_ms: 0,
                volume: 0.8,
                track_id: None,
            }),
            spectrum: Mutex::new(vec![0.0; SPECTRUM_BINS]),
            spectrum_version: AtomicU64::new(0),
        });
        let (tx, rx) = mpsc::channel();
        let worker_shared = shared.clone();
        thread::Builder::new()
            .name("wplayer-audio".into())
            .spawn(move || worker_loop(rx, worker_shared))
            .expect("spawn audio worker");
        Self { shared, tx: Arc::new(Mutex::new(tx)) }
    }

    /// Latest playback status snapshot.
    pub fn status(&self) -> AudioStatus { self.shared.status.lock().unwrap().clone() }

    /// Latest 48-bin normalised spectrum snapshot.
    pub fn spectrum(&self) -> Vec<f32> { self.shared.spectrum.lock().unwrap().clone() }

    /// Monotonic frame counter so pollers can skip redundant spectrum transfers.
    pub fn spectrum_version(&self) -> u64 { self.shared.spectrum_version.load(Ordering::Relaxed) }

    fn send(&self, cmd: Command) {
        let _ = self.tx.lock().unwrap().send(cmd);
    }

    pub fn load(&self, req: AudioLoadRequest) { self.send(Command::Load(req)); }
    pub fn play(&self) { self.send(Command::Play); }
    pub fn pause(&self) { self.send(Command::Pause); }
    pub fn toggle(&self) { self.send(Command::Toggle); }
    pub fn stop(&self) { self.send(Command::Stop); }
    pub fn seek(&self, ms: u64) { self.send(Command::Seek(ms)); }
    pub fn set_volume(&self, v: f32) { self.send(Command::SetVolume(v.clamp(0.0, 1.0))); }
}

/// State owned exclusively by the worker thread.
struct Worker {
    shared: Arc<Shared>,
    sink: Option<MixerDeviceSink>,
    player: Option<Player>,
    volume: f32,
    duration_ms: u64,
    pending_seek_ms: Option<u64>,
    spectrum: Spectrum,
    last_analyze: Instant,
}

fn worker_loop(rx: Receiver<Command>, shared: Arc<Shared>) {
    let mut w = Worker {
        shared,
        sink: None,
        player: None,
        volume: 0.8,
        duration_ms: 0,
        pending_seek_ms: None,
        spectrum: Spectrum::new(),
        last_analyze: Instant::now(),
    };
    // Poll with a short timeout so position / spectrum keep updating between commands.
    loop {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(cmd) => {
                if let Err(err) = w.handle(cmd) {
                    eprintln!("[wplayer-audio] {err}");
                    let mut st = w.shared.status.lock().unwrap();
                    st.state = AudioState::Error;
                }
                // Drain any further queued commands before the next tick.
                while let Ok(cmd) = rx.try_recv() {
                    if let Err(err) = w.handle(cmd) {
                        eprintln!("[wplayer-audio] {err}");
                        let mut st = w.shared.status.lock().unwrap();
                        st.state = AudioState::Error;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        w.tick();
    }
}

impl Worker {
    fn ensure_player(&mut self) -> Result<&Player, String> {
        if self.player.is_none() {
            let sink = rodio::DeviceSinkBuilder::open_default_sink()
                .map_err(|e| format!("无法打开音频输出设备: {e}"))?;
            let player = Player::connect_new(sink.mixer());
            player.set_volume(self.volume);
            self.sink = Some(sink);
            self.player = Some(player);
        }
        Ok(self.player.as_ref().unwrap())
    }

    fn handle(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::SetVolume(v) => {
                self.volume = v.clamp(0.0, 1.0);
                if let Some(p) = &self.player { p.set_volume(self.volume); }
                self.shared.status.lock().unwrap().volume = self.volume;
            }
            Command::Play => {
                if let Some(p) = &self.player {
                    if self.shared.status.lock().unwrap().state == AudioState::Paused {
                        p.play();
                        self.shared.status.lock().unwrap().state = AudioState::Playing;
                    }
                }
            }
            Command::Pause => {
                if let Some(p) = &self.player {
                    if self.shared.status.lock().unwrap().state == AudioState::Playing {
                        p.pause();
                        self.shared.status.lock().unwrap().state = AudioState::Paused;
                    }
                }
            }
            Command::Toggle => {
                let state = self.shared.status.lock().unwrap().state;
                match state {
                    AudioState::Playing => self.handle(Command::Pause)?,
                    AudioState::Paused => self.handle(Command::Play)?,
                    _ => {}
                }
            }
            Command::Stop => {
                if let Some(p) = self.player.take() { p.stop(); }
                if let Some(s) = self.sink.take() { drop(s); }
                self.spectrum.clear();
                self.duration_ms = 0;
                let mut st = self.shared.status.lock().unwrap();
                st.state = AudioState::Stopped;
                st.position_ms = 0;
                st.duration_ms = 0;
                st.track_id = None;
                drop(st);
                self.shared.spectrum.lock().unwrap().fill(0.0);
                self.shared.spectrum_version.fetch_add(1, Ordering::Relaxed);
            }
            Command::Seek(ms) => {
                if let Some(p) = &self.player {
                    let target = Duration::from_millis(ms);
                    if p.try_seek(target).is_ok() {
                        self.shared.status.lock().unwrap().position_ms = ms;
                    }
                } else {
                    self.pending_seek_ms = Some(ms);
                }
            }
            Command::Load(req) => self.load(req)?,
        }
        Ok(())
    }

    fn load(&mut self, req: AudioLoadRequest) -> Result<(), String> {
        let _ = self.ensure_player()?;
        if let Some(p) = &self.player { p.stop(); }
        *self.shared.status.lock().unwrap() = AudioStatus {
            state: AudioState::Loading,
            position_ms: 0,
            duration_ms: req.duration_ms,
            volume: self.volume,
            track_id: Some(req.track_id.clone()),
        };
        self.spectrum.clear();
        let file = File::open(&req.path).map_err(|e| format!("无法打开文件 {}: {e}", req.path))?;
        let hint = std::path::Path::new(&req.path).extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase());
        let hint = match hint.as_deref() { Some("m4a") => "mp4", Some("aif") => "aiff", Some(h) => h, None => "mp3" };
        let decoded = Decoder::builder().with_data(BufReader::new(file)).with_hint(hint).build().map_err(|e| format!("无法解码 {}: {e}", req.path))?;
        let duration_ms = match decoded.total_duration() {
            Some(d) => d.as_millis() as u64,
            None => req.duration_ms,
        };
        self.duration_ms = duration_ms;
        let analysis_rate = decoded.sample_rate().get();
        let analysis_channels = decoded.channels().get();
        let tracked = decoded.track_position();
        let analyzed = self.spectrum.clone();
        // Tee the decoded signal into the real-time analyser before playback.
        let source = analyzed.wrap(tracked);
        if let Some(p) = &self.player {
            p.set_volume(self.volume);
            if !req.autoplay { p.pause(); }
            p.append(source);
        }
        let mut st = self.shared.status.lock().unwrap();
        st.duration_ms = duration_ms;
        st.state = if req.autoplay { AudioState::Playing } else { AudioState::Paused };
        st.position_ms = req.start_ms;
        drop(st);
        self.pending_seek_ms = if req.start_ms > 0 { Some(req.start_ms) } else { None };
        self.spectrum.configure(analysis_rate, analysis_channels as usize);
        Ok(())
    }

    fn tick(&mut self) {
        let state = self.shared.status.lock().unwrap().state;
        match state {
            AudioState::Playing => {
                let Some(player) = &self.player else { return; };
                let pos_ms = player.get_pos().as_millis() as u64;
                if let Some(target) = self.pending_seek_ms.take() {
                    if player.try_seek(Duration::from_millis(target)).is_err() {
                        // Keep trying on the next tick a few times; decoded stream may not be seekable yet.
                        self.pending_seek_ms = Some(target);
                    }
                }
                let ended = player.empty();
                let mut st = self.shared.status.lock().unwrap();
                st.position_ms = pos_ms;
                st.duration_ms = self.duration_ms.max(pos_ms);
                if ended && self.pending_seek_ms.is_none() {
                    st.state = AudioState::Ended;
                }
                drop(st);
                if self.last_analyze.elapsed() >= Duration::from_millis(33) {
                    self.last_analyze = Instant::now();
                    self.spectrum.analyze();
                    let bins = self.spectrum.bins();
                    *self.shared.spectrum.lock().unwrap() = bins;
                    self.shared.spectrum_version.fetch_add(1, Ordering::Relaxed);
                }
            }
            AudioState::Paused => {
                if let Some(player) = &self.player {
                    let pos_ms = player.get_pos().as_millis() as u64;
                    self.shared.status.lock().unwrap().position_ms = pos_ms;
                }
                // while paused there is no new signal; decay the visualiser quickly
                if self.spectrum.has_ring_energy() {
                    self.spectrum.analyze();
                }
                if self.spectrum.decay_if_silent() {
                    *self.shared.spectrum.lock().unwrap() = self.spectrum.bins();
                    self.shared.spectrum_version.fetch_add(1, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }
}

/// Shared ring buffer filled by the audio callback thread and consumed by the worker.
#[derive(Clone)]
struct Spectrum {
    inner: Arc<Mutex<SpectrumState>>,
    sample_rate: u32,
    channels: usize,
}

struct SpectrumState {
    ring: Vec<f32>,
    bins: Vec<f32>,
    peaks: Vec<f32>,
}

impl Spectrum {
    fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(SpectrumState {
                ring: vec![0.0; 4096],
                bins: vec![0.0; SPECTRUM_BINS],
                peaks: vec![0.0; SPECTRUM_BINS],
            })),
            sample_rate: 44_100,
            channels: 2,
        }
    }
    fn configure(&mut self, sample_rate: u32, channels: usize) {
        self.sample_rate = sample_rate.max(8000);
        self.channels = channels.max(1);
    }
    fn clear(&self) {
        if let Ok(mut s) = self.inner.lock() {
            s.ring.fill(0.0);
            s.bins.fill(0.0);
            s.peaks.fill(0.0);
        }
    }
    fn has_ring_energy(&self) -> bool {
        self.inner.lock().unwrap().ring.iter().any(|v| v.abs() > 1e-4)
    }
    fn decay_if_silent(&self) -> bool {
        let mut s = self.inner.lock().unwrap();
        let mut changed = false;
        for b in s.bins.iter_mut() {
            if *b > 0.001 { *b *= 0.72; changed = true; }
        }
        changed
    }
    fn push(&self, sample: f32) {
        let mut s = self.inner.lock().unwrap();
        s.ring.rotate_left(1);
        let last = s.ring.len() - 1;
        s.ring[last] = sample;
    }
    fn bins(&self) -> Vec<f32> { self.inner.lock().unwrap().bins.clone() }
    /// Wrap a source so every decoded sample feeds the analyser.
    fn wrap<S: Source<Item = f32>>(&self, source: S) -> SpectrumTap<S> {
        let eq = if eq_enabled() { Some(EqChain::new(self.sample_rate as f32)) } else { None };
        SpectrumTap { inner: source, spectrum: self.clone(), eq, counter: 0 }
    }
}

struct SpectrumTap<S> { inner: S, spectrum: Spectrum, eq: Option<EqChain>, counter: u32 }
impl<S: Iterator<Item = f32>> Iterator for SpectrumTap<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let mut v = self.inner.next()?;
        if let Some(eq) = self.eq.as_mut() {
            if eq_enabled() {
                self.counter = self.counter.wrapping_add(1);
                if self.counter & 0x1ff == 0 { eq.refresh(self.spectrum.sample_rate as f32); }
                v = eq.process(v);
            }
        }
        if self.spectrum.channels > 0 { self.spectrum.push(v); }
        Some(v)
    }
}
impl<S: Source<Item = f32>> Source for SpectrumTap<S> {
    fn current_span_len(&self) -> Option<usize> { self.inner.current_span_len() }
    fn channels(&self) -> rodio::ChannelCount { self.inner.channels() }
    fn sample_rate(&self) -> rodio::SampleRate { self.inner.sample_rate() }
    fn total_duration(&self) -> Option<Duration> { self.inner.total_duration() }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> { self.inner.try_seek(pos) }
}

/// Run an FFT over the ring buffer and fill the smoothed band bins.
impl Spectrum {
    fn analyze(&self) {
        const N: usize = 1024;
        let mut s = self.inner.lock().unwrap();
        let len = s.ring.len();
        let mut window = vec![0.0f32; N];
        for i in 0..N {
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (N as f32 - 1.0)).cos();
            window[i] = s.ring[len - N + i] * w;
        }
        let mut planner = RealFftPlanner::<f32>::new();
        let r2c = planner.plan_fft_forward(N);
        let mut out = vec![num_complex::Complex::<f32>::default(); N / 2 + 1];
        r2c.process(&mut window, &mut out).unwrap();
        let mags: Vec<f32> = out.iter().map(|c| (c.re * c.re + c.im * c.im).sqrt()).collect();
        let sr = self.sample_rate as f32;
        let bin_hz = sr / N as f32;
        let mut next = vec![0.0f32; SPECTRUM_BINS];
        for band in 0..SPECTRUM_BINS {
            let f0 = 30.0 * (16_000.0f32 / 30.0).powf(band as f32 / SPECTRUM_BINS as f32);
            let f1 = 30.0 * (16_000.0f32 / 30.0).powf((band + 1) as f32 / SPECTRUM_BINS as f32);
            let i0 = ((f0 / bin_hz).floor() as usize).clamp(1, mags.len() - 1);
            let i1 = ((f1 / bin_hz).ceil() as usize).clamp(i0 + 1, mags.len());
            let peak = mags[i0..i1].iter().copied().fold(0.0f32, f32::max);
            // perceptual scaling into 0..1
            let norm = 2.0 / (N as f32 * 0.5);
            let db = 20.0 * (peak * norm).max(1e-5).log10();
            let val = ((db + 42.0) / 42.0).clamp(0.0, 1.0);
            next[band] = val;
        }
        for i in 0..SPECTRUM_BINS {
            let target = next[i];
            let cur = s.bins[i];
            s.peaks[i] = (s.peaks[i] * 0.96).max(target);
            s.bins[i] = if target > cur { cur * 0.4 + target * 0.6 } else { cur * 0.86 + target * 0.14 };
        }
    }
}


// ── 10-band graphic equalizer (RBJ peaking biquads) ───────────────────────
use std::sync::atomic::{AtomicU32, Ordering as AOrd};
pub const EQ_BANDS: usize = 10;
pub const EQ_FREQS: [f32; EQ_BANDS] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
static EQ_GAINS: [AtomicU32; EQ_BANDS] = [const { AtomicU32::new(0) }; EQ_BANDS];
static EQ_PREAMP: AtomicU32 = AtomicU32::new(0);
static EQ_ENABLED: AtomicU32 = AtomicU32::new(0);
fn f32_bits(v: f32) -> u32 { v.to_bits() }
fn bits_f32(b: u32) -> f32 { f32::from_bits(b) }
/// Set per-band gains in dB (-12..+12) and preamp gain in dB (-12..+6). Enabling the EQ is a separate call.
pub fn set_eq_gains(gains_db: &[f32]) {
    for (i, slot) in EQ_GAINS.iter().enumerate() { let g = gains_db.get(i).copied().unwrap_or(0.0).clamp(-12.0, 12.0); slot.store(f32_bits(g), AOrd::Relaxed); }
}
pub fn set_eq_preamp(db: f32) { EQ_PREAMP.store(f32_bits(db.clamp(-12.0, 6.0)), AOrd::Relaxed); }
pub fn set_eq_enabled(on: bool) { EQ_ENABLED.store(if on { 1 } else { 0 }, AOrd::Relaxed); }
pub fn eq_enabled() -> bool { EQ_ENABLED.load(AOrd::Relaxed) == 1 }
/// Returns (frequencies, gains_db, preamp_db, enabled)
pub fn eq_state() -> (Vec<f32>, Vec<f32>, f32, bool) { (EQ_FREQS.to_vec(), EQ_GAINS.iter().map(|s| bits_f32(s.load(AOrd::Relaxed))).collect(), bits_f32(EQ_PREAMP.load(AOrd::Relaxed)), eq_enabled()) }

struct Biquad { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, z1: f32, z2: f32 }
impl Biquad {
    fn identity() -> Self { Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 } }
    fn peaking(fs: f32, f0: f32, gain_db: f32, q: f32) -> Self {
        if gain_db.abs() < 0.05 { return Self::identity(); }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * f0 / fs.max(8000.0);
        let (sw, cw) = w0.sin_cos();
        let alpha = sw / (2.0 * q);
        let b0 = 1.0 + alpha * a; let b1 = -2.0 * cw; let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a; let a1 = -2.0 * cw; let a2 = 1.0 - alpha / a;
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, z1: 0.0, z2: 0.0 }
    }
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}
struct EqChain { filters: [Biquad; EQ_BANDS], preamp: f32, last_check: u32 }
impl EqChain {
    fn new(fs: f32) -> Self {
        let mut filters = [Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity()];
        for i in 0..EQ_BANDS { filters[i] = Biquad::peaking(fs, EQ_FREQS[i], bits_f32(EQ_GAINS[i].load(AOrd::Relaxed)), 1.2); }
        Self { filters, preamp: 10.0f32.powf(bits_f32(EQ_PREAMP.load(AOrd::Relaxed)) / 20.0), last_check: 0 }
    }
    fn refresh(&mut self, fs: f32) {
        // Called once per audio block (~512 samples): rebuild coefficients from atomics cheaply.
        for i in 0..EQ_BANDS { self.filters[i] = Biquad::peaking(fs, EQ_FREQS[i], bits_f32(EQ_GAINS[i].load(AOrd::Relaxed)), 1.2); }
        self.preamp = 10.0f32.powf(bits_f32(EQ_PREAMP.load(AOrd::Relaxed)) / 20.0);
    }
    #[inline]
    fn process(&mut self, mut x: f32) -> f32 {
        x *= self.preamp;
        for f in self.filters.iter_mut() { x = f.process(x); }
        x.clamp(-1.5, 1.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_analyzes_ring_signal() {
        let mut sp = Spectrum::new();
        sp.configure(44_100, 2);
        // Feed a 1000 Hz sine into the ring then analyze.
        for i in 0..4096usize {
            let t = i as f32 / 44_100.0;
            sp.push((2.0 * std::f32::consts::PI * 1000.0 * t).sin() * 0.8);
        }
        sp.analyze();
        let bins = sp.bins();
        assert_eq!(bins.len(), SPECTRUM_BINS);
        let (argmax, maxv) = bins.iter().enumerate().fold((0usize, 0.0f32), |a, (i, &v)| if v > a.1 { (i, v) } else { a });
        assert!(maxv > 0.3, "expected strong peak, got {bins:?}");
        let expected_hz = 30.0 * (16_000.0f32 / 30.0).powf(argmax as f32 / SPECTRUM_BINS as f32);
        assert!(expected_hz > 700.0 && expected_hz < 1400.0, "peak bin {argmax} -> ~{expected_hz} Hz");
    }

    #[test]
    fn engine_reports_idle_initially() {
        let engine = AudioEngine::new();
        assert_eq!(engine.status().state, AudioState::Idle);
        assert_eq!(engine.spectrum().len(), SPECTRUM_BINS);
    }
}
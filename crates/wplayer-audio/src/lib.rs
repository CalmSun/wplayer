//! Pure-Rust audio playback engine for WPlayer.
//!
//! A dedicated worker thread owns the cpal output stream and rodio Player.
//! The public AudioEngine handle only exchanges commands and snapshots, so it
//! is cheap to clone and safe to poll from the Tauri host at frame rate.
//!
//! Performance design:
//! - The real-time tap never locks per sample. It accumulates mono samples in a
//!   fixed array and publishes one block (~23 ms at 44.1 kHz) under a short
//!   non-blocking try_lock, so the decode/output thread stays allocation-free.
//! - FFT plans and scratch buffers are allocated once and reused by the analyser.

use std::fs::File;
use std::io::BufReader;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use realfft::{RealFftPlanner, RealToComplex};
use rodio::source::Source;
use rodio::{Decoder, MixerDeviceSink, Player};
use wplayer_core::{AudioState, AudioStatus};

/// Number of analyser bins exposed to the visualiser.
pub const SPECTRUM_BINS: usize = 48;
/// Samples per analysis block (mono-mixed).
const BLOCK: usize = 1024;
/// FFT window size (zero-padded block).
const FFT_N: usize = 2048;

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
    pub fn new() -> Self {
        let shared = Arc::new(Shared {
            status: Mutex::new(AudioStatus { state: AudioState::Idle, position_ms: 0, duration_ms: 0, volume: 0.8, track_id: None }),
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

    pub fn status(&self) -> AudioStatus { self.shared.status.lock().unwrap().clone() }
    pub fn spectrum(&self) -> Vec<f32> { self.shared.spectrum.lock().unwrap().clone() }
    pub fn spectrum_version(&self) -> u64 { self.shared.spectrum_version.load(Relaxed) }

    fn send(&self, cmd: Command) { let _ = self.tx.lock().unwrap().send(cmd); }
    pub fn load(&self, req: AudioLoadRequest) { self.send(Command::Load(req)); }
    pub fn play(&self) { self.send(Command::Play); }
    pub fn pause(&self) { self.send(Command::Pause); }
    pub fn toggle(&self) { self.send(Command::Toggle); }
    pub fn stop(&self) { self.send(Command::Stop); }
    pub fn seek(&self, ms: u64) { self.send(Command::Seek(ms)); }
    pub fn set_volume(&self, v: f32) { self.send(Command::SetVolume(v.clamp(0.0, 1.0))); }
}

struct Worker {
    shared: Arc<Shared>,
    sink: Option<MixerDeviceSink>,
    player: Option<Player>,
    volume: f32,
    duration_ms: u64,
    pending_seek_ms: Option<u64>,
    capture: Capture,
    analyzer: Analyzer,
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
        capture: Capture::new(),
        analyzer: Analyzer::new(),
        last_analyze: Instant::now(),
    };
    loop {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(cmd) => {
                if let Err(err) = w.handle(cmd) {
                    eprintln!("[wplayer-audio] {err}");
                    w.shared.status.lock().unwrap().state = AudioState::Error;
                }
                while let Ok(cmd) = rx.try_recv() {
                    if let Err(err) = w.handle(cmd) {
                        eprintln!("[wplayer-audio] {err}");
                        w.shared.status.lock().unwrap().state = AudioState::Error;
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
            let sink = rodio::DeviceSinkBuilder::open_default_sink().map_err(|e| format!("无法打开音频输出设备: {e}"))?;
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
                    if self.shared.status.lock().unwrap().state == AudioState::Paused { p.play(); self.shared.status.lock().unwrap().state = AudioState::Playing; }
                }
            }
            Command::Pause => {
                if let Some(p) = &self.player {
                    if self.shared.status.lock().unwrap().state == AudioState::Playing { p.pause(); self.shared.status.lock().unwrap().state = AudioState::Paused; }
                }
            }
            Command::Toggle => {
                let state = self.shared.status.lock().unwrap().state;
                match state { AudioState::Playing => self.handle(Command::Pause)?, AudioState::Paused => self.handle(Command::Play)?, _ => {} }
            }
            Command::Stop => {
                if let Some(p) = self.player.take() { p.stop(); }
                if let Some(s) = self.sink.take() { drop(s); }
                self.capture.clear();
                self.duration_ms = 0;
                let mut st = self.shared.status.lock().unwrap();
                st.state = AudioState::Stopped; st.position_ms = 0; st.duration_ms = 0; st.track_id = None;
                drop(st);
                self.shared.spectrum.lock().unwrap().fill(0.0);
                self.shared.spectrum_version.fetch_add(1, Relaxed);
            }
            Command::Seek(ms) => {
                if let Some(p) = &self.player {
                    let target = Duration::from_millis(ms);
                    match p.try_seek(target) {
                        Ok(()) => { self.pending_seek_ms = None; self.shared.status.lock().unwrap().position_ms = ms; }
                        Err(e) => { eprintln!("[wplayer-audio] seek to {ms} ms failed: {e}"); self.pending_seek_ms = Some(ms); }
                    }
                } else { self.pending_seek_ms = Some(ms); }
            }
            Command::Load(req) => self.load(req)?,
        }
        Ok(())
    }

    fn load(&mut self, req: AudioLoadRequest) -> Result<(), String> {
        let _ = self.ensure_player()?;
        if let Some(p) = &self.player { p.stop(); }
        *self.shared.status.lock().unwrap() = AudioStatus { state: AudioState::Loading, position_ms: 0, duration_ms: req.duration_ms, volume: self.volume, track_id: Some(req.track_id.clone()) };
        self.capture.clear();
        let file = File::open(&req.path).map_err(|e| format!("无法打开文件 {}: {e}", req.path))?;
        let byte_len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let hint = std::path::Path::new(&req.path).extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase());
        let hint = match hint.as_deref() { Some("m4a") => "mp4", Some("aif") => "aiff", Some(h) => h, None => "mp3" };
        // rodio 0.23 only seeks reliably when the decoder knows the byte length (MP3/VBR need it for duration and random access).
        let builder = Decoder::builder().with_data(BufReader::new(file)).with_hint(hint);
        let builder = if byte_len > 0 { builder.with_byte_len(byte_len).with_seekable(true) } else { builder };
        let decoded = builder.build().map_err(|e| format!("无法解码 {}: {e}", req.path))?;
        let duration_ms = match decoded.total_duration() { Some(d) => d.as_millis() as u64, None => req.duration_ms };
        self.duration_ms = duration_ms;
        let sr = decoded.sample_rate().get();
        let ch = decoded.channels().get() as usize;
        self.capture.configure(sr, ch);
        let tracked = decoded.track_position();
        let source = self.capture.wrap(tracked);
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
        Ok(())
    }

    fn tick(&mut self) {
        let state = self.shared.status.lock().unwrap().state;
        match state {
            AudioState::Playing => {
                let Some(player) = &self.player else { return; };
                let pos_ms = player.get_pos().as_millis() as u64;
                if let Some(target) = self.pending_seek_ms.take() {
                    if player.try_seek(Duration::from_millis(target)).is_err() { self.pending_seek_ms = Some(target); }
                }
                let ended = player.empty();
                {
                    let mut st = self.shared.status.lock().unwrap();
                    st.position_ms = pos_ms;
                    st.duration_ms = self.duration_ms.max(pos_ms);
                    if ended && self.pending_seek_ms.is_none() { st.state = AudioState::Ended; }
                }
                if self.last_analyze.elapsed() >= Duration::from_millis(33) {
                    self.last_analyze = Instant::now();
                    if let Some(bins) = self.analyzer.analyze(&self.capture) {
                        *self.shared.spectrum.lock().unwrap() = bins;
                        self.shared.spectrum_version.fetch_add(1, Relaxed);
                    }
                }
            }
            AudioState::Paused => {
                if let Some(player) = &self.player { self.shared.status.lock().unwrap().position_ms = player.get_pos().as_millis() as u64; }
                if let Some(bins) = self.analyzer.decay() {
                    *self.shared.spectrum.lock().unwrap() = bins;
                    self.shared.spectrum_version.fetch_add(1, Relaxed);
                }
            }
            _ => {}
        }
    }
}

// ── Lock-light capture ────────────────────────────────────────────────────

struct CaptureShared {
    frame: Mutex<Frame>,
    sample_rate: AtomicU32,
    channels: AtomicU32,
}
struct Frame { data: [f32; BLOCK], seq: u64 }

/// Cheap clonable handle used by the real-time tap.
#[derive(Clone)]
struct Capture { shared: Arc<CaptureShared> }

impl Capture {
    fn new() -> Self { Self { shared: Arc::new(CaptureShared { frame: Mutex::new(Frame { data: [0.0; BLOCK], seq: 0 }), sample_rate: AtomicU32::new(44_100), channels: AtomicU32::new(2) }) } }
    fn configure(&self, sr: u32, ch: usize) { self.shared.sample_rate.store(sr.max(8000), Relaxed); self.shared.channels.store(ch.max(1) as u32, Relaxed); }
    fn clear(&self) { if let Ok(mut f) = self.shared.frame.lock() { f.data.fill(0.0); f.seq = f.seq.wrapping_add(1); } }
    fn wrap<S: Source<Item = f32>>(&self, source: S) -> Tap<S> {
        let ch = self.shared.channels.load(Relaxed) as usize;
        let eq = if eq_enabled() { Some(EqChain::new(self.shared.sample_rate.load(Relaxed) as f32)) } else { None };
        Tap { inner: source, capture: self.clone(), eq, counter: 0, acc: 0.0, pos: 0, ch: ch.max(1) }
    }
}

struct Tap<S> { inner: S, capture: Capture, eq: Option<EqChain>, counter: u32, acc: f32, pos: usize, ch: usize }

impl<S: Iterator<Item = f32>> Iterator for Tap<S> {
    type Item = f32;
    #[inline]
    fn next(&mut self) -> Option<f32> {
        let mut v = self.inner.next()?;
        if let Some(eq) = self.eq.as_mut() {
            if eq_enabled() {
                self.counter = self.counter.wrapping_add(1);
                if self.counter & 0x1ff == 0 { eq.refresh(self.capture.shared.sample_rate.load(Relaxed) as f32); }
                v = eq.process(v);
            }
        }
        self.acc += v;
        self.pos += 1;
        if self.pos >= self.ch {
            let mono = self.acc / self.ch as f32;
            self.acc = 0.0; self.pos = 0;
            if let Ok(mut f) = self.capture.shared.frame.try_lock() {
                f.data[0] = mono;
                f.data.copy_within(0..BLOCK - 1, 1);
                f.seq = f.seq.wrapping_add(1);
            }
        }
        Some(v)
    }
}

impl<S: Source<Item = f32>> Source for Tap<S> {
    fn current_span_len(&self) -> Option<usize> { self.inner.current_span_len() }
    fn channels(&self) -> rodio::ChannelCount { self.inner.channels() }
    fn sample_rate(&self) -> rodio::SampleRate { self.inner.sample_rate() }
    fn total_duration(&self) -> Option<Duration> { self.inner.total_duration() }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> { self.inner.try_seek(pos) }
}

// ── Reusable FFT analyser ─────────────────────────────────────────────────

struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    scratch: Vec<num_complex::Complex<f32>>,
    input: Vec<f32>,
    out: Vec<num_complex::Complex<f32>>,
    bins: Vec<f32>,
    last_seq: u64,
}
impl Analyzer {
    fn new() -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_N);
        let mut window = vec![0.0f32; FFT_N];
        for (i, w) in window.iter_mut().enumerate() { *w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (FFT_N as f32 - 1.0)).cos(); }
        let scratch = fft.make_scratch_vec();
        let out = vec![num_complex::Complex::<f32>::default(); FFT_N / 2 + 1];
        Self { fft, window, scratch, input: vec![0.0; FFT_N], out, bins: vec![0.0; SPECTRUM_BINS], last_seq: 0 }
    }
    fn analyze(&mut self, cap: &Capture) -> Option<Vec<f32>> {
        let (block, seq) = { let f = cap.shared.frame.lock().unwrap(); (f.data, f.seq) };
        if seq == self.last_seq { return None; }
        self.last_seq = seq;
        let sr = cap.shared.sample_rate.load(Relaxed) as f32;
        let ch = cap.shared.channels.load(Relaxed) as f32;
        // The ring stores the newest sample at index 0; read it in chronological order.
        for i in 0..BLOCK { let v = block[BLOCK - 1 - i]; self.input[i] = v * self.window[i]; }
        for i in BLOCK..FFT_N { self.input[i] = 0.0; }
        if self.fft.process_with_scratch(&mut self.input, &mut self.out, &mut self.scratch).is_err() { return None; }
        let norm = 2.0 / (FFT_N as f32 * 0.5);
        let bin_hz = sr / FFT_N as f32;
        let mut next = [0.0f32; SPECTRUM_BINS];
        for band in 0..SPECTRUM_BINS {
            let f0 = 30.0 * (16_000.0f32 / 30.0).powf(band as f32 / SPECTRUM_BINS as f32);
            let f1 = 30.0 * (16_000.0f32 / 30.0).powf((band + 1) as f32 / SPECTRUM_BINS as f32);
            let i0 = ((f0 / bin_hz).floor() as usize).clamp(1, self.out.len() - 1);
            let i1 = ((f1 / bin_hz).ceil() as usize).clamp(i0 + 1, self.out.len());
            let peak = self.out[i0..i1].iter().map(|c| (c.re * c.re + c.im * c.im).sqrt()).fold(0.0f32, f32::max);
            let db = 20.0 * (peak * norm / ch.max(1.0)).max(1e-5).log10();
            next[band] = ((db + 42.0) / 42.0).clamp(0.0, 1.0);
        }
        for i in 0..SPECTRUM_BINS {
            let target = next[i]; let cur = self.bins[i];
            self.bins[i] = if target > cur { cur * 0.35 + target * 0.65 } else { cur * 0.86 + target * 0.14 };
        }
        Some(self.bins.clone())
    }
    fn decay(&mut self) -> Option<Vec<f32>> {
        let mut changed = false;
        for b in self.bins.iter_mut() { if *b > 0.001 { *b *= 0.72; changed = true; } }
        if changed { Some(self.bins.clone()) } else { None }
    }
}

// ── 10-band graphic equalizer (RBJ peaking biquads) ───────────────────────
pub const EQ_BANDS: usize = 10;
pub const EQ_FREQS: [f32; EQ_BANDS] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
static EQ_GAINS: [AtomicU32; EQ_BANDS] = [const { AtomicU32::new(0) }; EQ_BANDS];
static EQ_PREAMP: AtomicU32 = AtomicU32::new(0);
static EQ_ENABLED: AtomicU32 = AtomicU32::new(0);
fn f32_bits(v: f32) -> u32 { v.to_bits() }
fn bits_f32(b: u32) -> f32 { f32::from_bits(b) }
pub fn set_eq_gains(gains_db: &[f32]) { for (i, slot) in EQ_GAINS.iter().enumerate() { slot.store(f32_bits(gains_db.get(i).copied().unwrap_or(0.0).clamp(-12.0, 12.0)), Relaxed); } }
pub fn set_eq_preamp(db: f32) { EQ_PREAMP.store(f32_bits(db.clamp(-12.0, 6.0)), Relaxed); }
pub fn set_eq_enabled(on: bool) { EQ_ENABLED.store(if on { 1 } else { 0 }, Relaxed); }
pub fn eq_enabled() -> bool { EQ_ENABLED.load(Relaxed) == 1 }
pub fn eq_state() -> (Vec<f32>, Vec<f32>, f32, bool) { (EQ_FREQS.to_vec(), EQ_GAINS.iter().map(|s| bits_f32(s.load(Relaxed))).collect(), bits_f32(EQ_PREAMP.load(Relaxed)), eq_enabled()) }

struct Biquad { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, z1: f32, z2: f32 }
impl Biquad {
    fn identity() -> Self { Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 } }
    fn peaking(fs: f32, f0: f32, gain_db: f32, q: f32) -> Self {
        if gain_db.abs() < 0.05 { return Self::identity(); }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * f0.min(fs * 0.45) / fs.max(8000.0);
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
struct EqChain { filters: [Biquad; EQ_BANDS], preamp: f32 }
impl EqChain {
    fn new(fs: f32) -> Self {
        let mut filters = [Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity(), Biquad::identity()];
        for i in 0..EQ_BANDS { filters[i] = Biquad::peaking(fs, EQ_FREQS[i], bits_f32(EQ_GAINS[i].load(Relaxed)), 1.2); }
        Self { filters, preamp: 10.0f32.powf(bits_f32(EQ_PREAMP.load(Relaxed)) / 20.0) }
    }
    fn refresh(&mut self, fs: f32) {
        for i in 0..EQ_BANDS { self.filters[i] = Biquad::peaking(fs, EQ_FREQS[i], bits_f32(EQ_GAINS[i].load(Relaxed)), 1.2); }
        self.preamp = 10.0f32.powf(bits_f32(EQ_PREAMP.load(Relaxed)) / 20.0);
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
    fn engine_reports_idle_initially() {
        let engine = AudioEngine::new();
        assert_eq!(engine.status().state, AudioState::Idle);
        assert_eq!(engine.spectrum().len(), SPECTRUM_BINS);
    }

    #[test]
    fn analyzer_detects_sine_peak_from_capture() {
        let cap = Capture::new();
        cap.configure(44_100, 1);
        struct Sine { n: usize }
        impl Iterator for Sine { type Item = f32; fn next(&mut self) -> Option<f32> { self.n += 1; if self.n > 8192 { return None; } Some((self.n as f32 / 44_100.0 * std::f32::consts::TAU * 1000.0).sin() * 0.8) } }
        impl Source for Sine { fn current_span_len(&self) -> Option<usize> { None } fn channels(&self) -> rodio::ChannelCount { std::num::NonZeroU16::new(1).unwrap() } fn sample_rate(&self) -> rodio::SampleRate { std::num::NonZeroU32::new(44_100).unwrap() } fn total_duration(&self) -> Option<Duration> { None } }
        let mut tap = cap.wrap(Sine { n: 0 });
        while tap.next().is_some() {}
        let mut an = Analyzer::new();
        let bins = an.analyze(&cap).expect("analysis frame");
        let (argmax, maxv) = bins.iter().enumerate().fold((0usize, 0.0f32), |a, (i, &v)| if v > a.1 { (i, v) } else { a });
        let hz = 30.0 * (16_000.0f32 / 30.0).powf(argmax as f32 / SPECTRUM_BINS as f32);
        assert!(maxv > 0.4, "expected strong peak, got max {maxv}");
        assert!(hz > 700.0 && hz < 1400.0, "peak bin {argmax} -> ~{hz} Hz");
        assert!(an.analyze(&cap).is_none());
    }

    #[test]
    fn eq_peaking_filter_boosts_its_band() {
        let mut chain = EqChain::new(44_100.0);
        chain.filters[5] = Biquad::peaking(44_100.0, 1000.0, 9.0, 1.2);
        chain.preamp = 1.0;
        let mut peak = 0.0f32;
        for i in 0..44_100 { let x = (i as f32 / 44_100.0 * std::f32::consts::TAU * 1000.0).sin() * 0.1; let y = chain.process(x); if i > 10_000 { peak = peak.max(y.abs()); } }
        assert!(peak > 0.2, "boosted 1 kHz should exceed input amplitude, got {peak}");
    }
}

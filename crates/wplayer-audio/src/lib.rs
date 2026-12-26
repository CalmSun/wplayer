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
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::atomic::Ordering::Relaxed;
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
    /// Bumped before async work so a slow resolve/download cannot overwrite a newer track or stop.
    generation: Arc<AtomicU64>,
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
        Self { shared, tx: Arc::new(Mutex::new(tx)), generation: Arc::new(AtomicU64::new(0)) }
    }
    /// Reserve a playback generation before beginning asynchronous work for a track.
    pub fn next_generation(&self) -> u64 { self.generation.fetch_add(1, Ordering::AcqRel) + 1 }
    /// Load only if this request is still the newest one; stopping bumps the generation too.
    pub fn load_if_current(&self, req: AudioLoadRequest, generation: u64) {
        let send = self.tx.lock().unwrap();
        if self.generation.load(Ordering::Acquire) == generation { let _ = send.send(Command::Load(req)); }
    }

    /// Latest reserved playback generation. Async loaders use this to avoid resetting state for a newer session.
    pub fn generation(&self) -> u64 { self.generation.load(Ordering::Acquire) }
    pub fn status(&self) -> AudioStatus { self.shared.status.lock().unwrap().clone() }
    pub fn spectrum(&self) -> Vec<f32> { self.shared.spectrum.lock().unwrap().clone() }
    pub fn spectrum_version(&self) -> u64 { self.shared.spectrum_version.load(Relaxed) }

    fn send(&self, cmd: Command) { let _ = self.tx.lock().unwrap().send(cmd); }
    pub fn load(&self, req: AudioLoadRequest) { self.send(Command::Load(req)); }
    pub fn play(&self) { self.send(Command::Play); }
    pub fn pause(&self) { self.send(Command::Pause); }
    pub fn toggle(&self) { self.send(Command::Toggle); }
    pub fn stop(&self) { self.send(Command::Stop); }
    /// Stops output and invalidates any earlier buffered/network load before it reaches the worker.
    pub fn stop_and_invalidate(&self) { self.generation.fetch_add(1, Ordering::AcqRel); self.stop(); }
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

/// Map leading file bytes to the decoder container hint rodio expects. Returns None for unknown magic
/// so the caller can fall back to the file suffix.
fn decoder_hint_from_magic(head: &[u8]) -> Option<String> {
    if head.len() >= 4 && &head[0..4] == b"fLaC" { return Some("flac".into()); }
    if head.len() >= 4 && &head[0..4] == b"OggS" { return Some("ogg".into()); }
    if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WAVE" { return Some("wav".into()); }
    if head.len() >= 8 && &head[4..8] == b"ftyp" { return Some("mp4".into()); }
    if head.len() >= 4 && &head[0..4] == b"FORM" { return Some("aiff".into()); }
    if head.len() >= 3 && &head[0..3] == b"ID3" { return Some("mp3".into()); }
    // MPEG audio frame sync (11 set bits) for raw MP3 streams without an ID3 tag.
    if head.len() >= 2 && head[0] == 0xFF && (head[1] & 0xE0) == 0xE0 { return Some("mp3".into()); }
    None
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
                    if self.shared.status.lock().unwrap().state == AudioState::Paused && !p.empty() { p.play(); self.shared.status.lock().unwrap().state = AudioState::Playing; }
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
                self.pending_seek_ms = None;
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
        // A paused/stale Player can keep `stopped` set and make the next append silent. Replace its output graph outright, opening the device once.
        if let Some(p) = self.player.take() { p.stop(); }
        if let Some(s) = self.sink.take() { drop(s); }
        self.ensure_player()?;
        self.pending_seek_ms = None; *self.shared.spectrum.lock().unwrap() = vec![0.0; SPECTRUM_BINS]; self.shared.spectrum_version.fetch_add(1, Relaxed);
        *self.shared.status.lock().unwrap() = AudioStatus { state: AudioState::Loading, position_ms: 0, duration_ms: req.duration_ms, volume: self.volume, track_id: Some(req.track_id.clone()) };
        self.capture.clear();
        let mut file = File::open(&req.path).map_err(|e| format!("无法打开文件 {}: {e}", req.path))?;
        let byte_len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let mut magic = [0u8; 12];
        let read = file.read(&mut magic).unwrap_or(0);
        let _ = file.seek(SeekFrom::Start(0));
        // Sniff the real container first: a cache file may carry a stale suffix (older builds always used .mp3,
        // and services sometimes deliver FLAC/OGG/M4A bytes under an MP3 URL). The decoder hint must follow the bytes.
        let hint = decoder_hint_from_magic(&magic[..read]).or_else(|| {
            let ext = std::path::Path::new(&req.path).extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase());
            ext.map(|h| match h.as_str() { "m4a" => "mp4".to_string(), "aif" => "aiff".to_string(), other => other.to_string() }).or_else(|| Some("mp3".to_string()))
        });
        let hint_ref = hint.as_deref();
        // rodio 0.23 only seeks reliably when the decoder knows the byte length (MP3/VBR need it for duration and random access).
        let builder = Decoder::builder().with_data(BufReader::new(file)).with_hint(hint_ref.unwrap_or("mp3"));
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
            p.append(source);
            // Set the pause flag after appending; a paused callback may not have observed a pre-append pause.
            if req.autoplay { p.play(); } else { p.pause(); }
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
        // Always attach the filter chain. Enabling EQ in the panel must affect the current track, not only the next one.
        let eq = Some(EqChain::new(self.shared.sample_rate.load(Relaxed) as f32));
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
            self.counter = self.counter.wrapping_add(1);
            // Refresh even while bypassed, so switching power on starts with current gains from the very first sample.
            if self.counter & 0x1ff == 0 { eq.refresh(self.capture.shared.sample_rate.load(Relaxed) as f32); }
            if eq_enabled() { v = eq.process(v); }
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

/// A play counts once when the position has genuinely reached the threshold while playing.
/// Pauses, seeks, loads and stops can never qualify by themselves. This is an explicit product
/// policy (short files use a lower bar); it is not a codec-completion or scrobbling guarantee.
#[derive(Debug, Clone)]
pub struct ListeningMeter {
    track_id: Option<String>,
    duration_ms: u64,
    listened_ms: u128,
    last_tick: Option<Instant>,
    qualified: bool,
    threshold_ms: u64,
}

impl ListeningMeter {
    pub fn new() -> Self { Self { track_id: None, duration_ms: 0, listened_ms: 0, last_tick: None, qualified: false, threshold_ms: 0 } }

    /// Minimum foreground playback time for this duration. No credit for unknown/zero-length files.
    pub fn threshold_for(duration_ms: u64) -> u64 {
        if duration_ms == 0 { return u64::MAX; }
        if duration_ms < 15_000 { return (duration_ms / 2).max(1); }
        if duration_ms < 30_000 { return 10_000; }
        if duration_ms < 60_000 { return 15_000; }
        // Normally 30 seconds; longer files need up to 10% but never more than one minute.
        (duration_ms / 10).max(30_000).min(60_000)
    }

    /// Start a fresh session for a newly loaded track; never carries a qualification across files.
    pub fn begin(&mut self, track_id: Option<String>, duration_ms: u64) {
        self.track_id = track_id; self.duration_ms = duration_ms; self.listened_ms = 0; self.last_tick = None; self.qualified = false;
        self.threshold_ms = Self::threshold_for(duration_ms);
    }

    /// Feed real worker ticks with the monotonic clock and observed position/state.
    /// Returns true exactly once for this session when the accumulated playing time qualifies.
    pub fn observe(&mut self, now: Instant, position_ms: u64, duration_ms: u64, playing: bool) -> bool {
        if duration_ms > 0 {
            // Duration may only be discovered after the decoder opens. Reset only the threshold for the same track.
            if self.duration_ms == 0 { self.duration_ms = duration_ms; self.threshold_ms = Self::threshold_for(duration_ms); }
        }
        if !playing { self.last_tick = None; return false; }
        if let Some(last) = self.last_tick {
            let elapsed = now.saturating_duration_since(last).as_millis();
            // Ignore a stalled worker/clock or a tick arriving after a very long system suspension.
            if elapsed > 0 && elapsed <= 500 && position_ms > 0 {
                self.listened_ms = self.listened_ms.saturating_add(elapsed);
                // Guard against impossible credits from a backend with a clock running far ahead.
                let span = self.duration_ms.max(duration_ms) as u128;
                if span > 0 { self.listened_ms = self.listened_ms.min(span); }
            }
        }
        self.last_tick = Some(now);
        if !self.qualified && self.track_id.is_some() && self.listened_ms >= self.threshold_ms as u128 {
            self.qualified = true; return true;
        }
        false
    }

    /// Position observed after this session reached its qualification threshold, for a history snapshot.
    pub fn qualified_position(&self, position_ms: u64) -> Option<u64> { if self.qualified { Some(position_ms.min(self.duration_ms.max(position_ms))) } else { None } }
    pub fn is_qualified(&self) -> bool { self.qualified }
}

impl Default for ListeningMeter { fn default() -> Self { Self::new() } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listening_meter_requires_actual_play_time_once_and_resets_per_track() {
        let t0 = Instant::now();
        let mut meter = ListeningMeter::new();
        // Loaded paused: the tick alone never earns listening credit.
        meter.begin(Some("local:1".into()), 180_000);
        assert!(!meter.observe(t0 + Duration::from_secs(40), 0, 180_000, false));
        assert_eq!(meter.listened_ms, 0);
        // Small ticks while playing accumulate; clock jumps / stalled callbacks do not.
        assert!(!meter.observe(t0 + Duration::from_millis(100), 100, 180_000, true));
        assert!(!meter.observe(t0 + Duration::from_millis(200), 200, 180_000, true));
        assert_eq!(meter.listened_ms, 100);
        assert!(!meter.observe(t0 + Duration::from_secs(4), 4_000, 180_000, true));
        assert_eq!(meter.listened_ms, 100);
        // Paused ticks, even after a long wall-clock gap, add nothing.
        assert!(!meter.observe(t0 + Duration::from_secs(25), 4_000, 180_000, false));
        assert_eq!(meter.listened_ms, 100);
        // Reaching threshold returns true once; subsequent playing does not re-fire. Resume ticks
        // advance at a realistic 100 ms cadence (no synthetic leap over a long pause).
        let t1 = t0 + Duration::from_secs(26);
        let mut fired = false;
        for i in 1..=310u64 {
            let pos = 4_000 + i * 100;
            let hit = meter.observe(t1 + Duration::from_millis(i * 100), pos, 180_000, true);
            if i < 300 { assert!(!hit, "qualified too early at tick {i}"); } else { fired |= hit; }
        }
        assert!(fired, "qualification should fire when 30s of real ticks accumulate");
        // Initial 100ms + 30.0s of resumed playing intervals + 0.9s in the last measured tick.
        // The 25.8s paused gap is excluded; no qualification is awarded for merely loading/pausing.
        assert_eq!(meter.listened_ms, 31_000);
        assert!(meter.is_qualified()); assert_eq!(meter.qualified_position(35_000), Some(35_000));
        assert!(!meter.observe(t1 + Duration::from_millis(31_100), 35_100, 180_000, true));
        // Starting another track clears the qualification, even when it has the same duration.
        meter.begin(Some("local:2".into()), 180_000);
        assert!(!meter.is_qualified()); assert_eq!(meter.listened_ms, 0);
        assert!(!meter.observe(t1 + Duration::from_millis(31_200), 100, 180_000, true));
        assert!(!meter.is_qualified());
    }

    #[test]
    fn listening_meter_short_tracks_and_invalid_durations_follow_policy() {
        let t0 = Instant::now();
        // A 2-second clip needs at least 1 second of real playing; a 20-second clip needs 10 seconds.
        assert_eq!(ListeningMeter::threshold_for(2_000), 1_000);
        assert_eq!(ListeningMeter::threshold_for(20_000), 10_000);
        assert_eq!(ListeningMeter::threshold_for(45_000), 15_000);
        assert_eq!(ListeningMeter::threshold_for(180_000), 30_000);
        assert_eq!(ListeningMeter::threshold_for(0), u64::MAX);
        let mut short = ListeningMeter::new(); short.begin(Some("local:short".into()), 2_000);
        let mut fired = false;
        for i in 1..=24u64 { fired |= short.observe(t0 + Duration::from_millis(i * 50), i * 50, 2_000, true); }
        assert!(fired && short.is_qualified());
        let mut unknown = ListeningMeter::new(); unknown.begin(Some("local:unknown".into()), 0);
        assert!(!unknown.observe(t0, 1_000, 0, true));
        assert!(!unknown.is_qualified());
        // Unknown duration resolved later to a real value can still qualify on real ticks.
        assert!(!unknown.observe(t0 + Duration::from_millis(100), 1_100, 20_000, true));
        for i in 1..=100u64 { unknown.observe(t0 + Duration::from_millis(100 + i * 100), 1_100 + i * 100, 20_000, true); }
        assert!(unknown.is_qualified());
        // No track id: nothing is credited to an empty identity.
        let mut empty = ListeningMeter::new(); empty.begin(None, 20_000);
        for i in 1..=100u64 { assert!(!empty.observe(t0 + Duration::from_millis(i * 100), i * 100, 20_000, true)); }
        assert!(!empty.is_qualified());
    }

    #[test]
    fn decoder_hint_follows_file_magic_over_suffix() {
        assert_eq!(decoder_hint_from_magic(b"fLaC\0\0\0").as_deref(), Some("flac"));
        assert_eq!(decoder_hint_from_magic(b"OggS\0\x02").as_deref(), Some("ogg"));
        assert_eq!(decoder_hint_from_magic(b"RIFF\0\0\0\0WAVEfmt ").as_deref(), Some("wav"));
        assert_eq!(decoder_hint_from_magic(b"\0\0\0\x18ftypM4A ").as_deref(), Some("mp4"));
        assert_eq!(decoder_hint_from_magic(b"FORM\0\0\0\0AIFF").as_deref(), Some("aiff"));
        assert_eq!(decoder_hint_from_magic(b"ID3\x04\0").as_deref(), Some("mp3"));
        assert_eq!(decoder_hint_from_magic(&[0xFF, 0xFB, 0x90, 0x64]).as_deref(), Some("mp3"));
        // Unrecognised bytes fall back to the caller's suffix logic instead of being mislabelled.
        assert_eq!(decoder_hint_from_magic(b"plain text"), None);
        assert_eq!(decoder_hint_from_magic(&[]), None);
    }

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

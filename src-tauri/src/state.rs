//! Shared application state, credential persistence and preferences.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{json, Value};
use wplayer_audio::AudioEngine;
use wplayer_bilibili::{BilibiliClient, MediaProxy};
use wplayer_library::Library;
use wplayer_netease::NeteaseClient;
use crate::downloads::DownloadCoordinator;
use crate::updater::UpdaterState;

pub struct AppState {
    pub data_dir: PathBuf,
    /// Cloned into blocking journal writers so they can emit a completion event to the UI.
    pub app_handle: tauri::AppHandle,
    pub audio: AudioEngine,
    pub library: Arc<Library>,
    pub netease: NeteaseClient,
    pub bilibili: BilibiliClient,
    pub proxy: MediaProxy,
    pub http: reqwest::Client,
    pub config: Mutex<Value>,
    /// Serializes host-owned download commits and protects the batch cancel token. A single-slot
    /// queue prevents independent commands from colliding on final paths or clearing each other's cancel.
    pub downloads: Arc<DownloadCoordinator>,
    /// Host-side playback journal shared with blocking writers. Only real engine status ticks
    /// (audio worker) or decoded native frames (local video) feed it.
    pub listening_shared: Arc<Mutex<ListeningRecorder>>,
    /// In-app updater cache and installer download state.
    pub updater: UpdaterState,
}

/// Last rendered playable item per playback engine. Metadata is written by the UI only for display;
/// whether a play counts is decided by measured audio progress, never by that metadata.
pub struct ListeningRecorder {
    /// Incremented on every accepted native audio load. Completion events carry this token so a
    /// delayed old write can never append a second entry after a newer track/replay started.
    pub audio_epoch: u64,
    pub meter: wplayer_audio::ListeningMeter,
    /// Independent watch-time meter for the native video engine; reset on each actual load.
    pub video_meter: wplayer_audio::ListeningMeter,
    pub items: HashMap<String, wplayer_core::MediaItem>,
    pub current: Option<String>,
    pub last_persist: Option<Instant>,
    /// True once the current local-video playback session has been journaled.
    pub video_recorded: bool,
    /// Monotonic native mpv load counter; video history is tied to the exact rendered load.
    pub video_load_seq: u64,
}

impl ListeningRecorder {
    fn new() -> Self { Self { audio_epoch: 0, meter: wplayer_audio::ListeningMeter::new(), video_meter: wplayer_audio::ListeningMeter::new(), items: HashMap::new(), current: None, last_persist: None, video_recorded: false, video_load_seq: 0 } }
}

const SERVICE: &str = "app.wplayer.desktop";
static SECRET_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn dirs_fallback() -> PathBuf {
    SECRET_DIR.get().cloned().unwrap_or_else(std::env::temp_dir)
}

/// A test/portable profile must never read or overwrite credentials in the real account's OS vault.
fn isolated_profile() -> bool {
    std::env::var_os("WPLAYER_DATA_DIR").map(PathBuf::from).is_some_and(|p| p.is_absolute())
}

fn cookie_file(key: &str) -> PathBuf { dirs_fallback().join(format!("{key}.cookie")) }

fn read_secret(key: &str) -> Option<String> {
    // 1) legacy plaintext file in the app data dir (written as fallback when the vault is unavailable)
    if let Ok(s) = std::fs::read_to_string(cookie_file(key)) { let s = s.trim().to_string(); if !s.is_empty() { return Some(s); } }
    // 2) OS credential vault (only for the normal profile; isolated profiles stay self-contained).
    if !isolated_profile() {
        if let Ok(entry) = keyring::Entry::new(SERVICE, key) { if let Ok(secret) = entry.get_password() { if !secret.is_empty() { return Some(secret); } } }
    }
    None
}

fn write_secret(key: &str, value: &str) {
    let dir = dirs_fallback(); let _ = std::fs::create_dir_all(&dir);
    let path = cookie_file(key);
    if value.is_empty() { let _ = std::fs::remove_file(&path); if !isolated_profile() { if let Ok(e) = keyring::Entry::new(SERVICE, key) { let _ = e.delete_credential(); } } return; }
    // Try the OS vault first; fall back to a private file. Always write the file too so
    // a session survives even if the vault write silently fails on some systems.
    if !isolated_profile() { if let Ok(entry) = keyring::Entry::new(SERVICE, key) { let _ = entry.set_password(value); } }
    let _ = std::fs::write(&path, value);
}

impl AppState {
    pub fn init(data_dir: &Path, app_handle: tauri::AppHandle) -> (Self, ()) {
        let _ = SECRET_DIR.set(data_dir.to_path_buf());
        let _ = std::fs::create_dir_all(data_dir);
        let config_path = data_dir.join("config.json");
        let config: Value = std::fs::read_to_string(&config_path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}));
        let library = Arc::new(Library::open(data_dir.join("library.sqlite")).expect("open library db"));
        let ne_cookie = read_secret("netease");
        let staging = data_dir.join("download-staging");
        let netease = NeteaseClient::new(ne_cookie).with_download_staging(staging);
        let bilibili = BilibiliClient::new();
        if let Some(c) = read_secret("bilibili") { bilibili.set_cookie(&c); }
        let proxy = tauri::async_runtime::block_on(wplayer_bilibili::start_media_proxy()).expect("start media proxy");
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().expect("http client");
        let recorder = Arc::new(Mutex::new(ListeningRecorder::new()));
        let state = Self { data_dir: data_dir.to_path_buf(), app_handle, audio: AudioEngine::new(), library, netease, bilibili, proxy, http, config: Mutex::new(config), downloads: Arc::new(DownloadCoordinator::default()), listening_shared: recorder, updater: UpdaterState::new() };
        (state, ())
    }

    pub fn save_config(&self, prefs: Value) -> std::io::Result<()> {
        *self.config.lock().unwrap() = prefs.clone();
        std::fs::write(self.data_dir.join("config.json"), serde_json::to_string_pretty(&prefs).unwrap_or_default())
    }

    pub fn persist_netease_cookie(&self) { if let Some(c) = self.netease.cookie() { write_secret("netease", &c); } }
    pub fn persist_bilibili_cookie(&self) { write_secret("bilibili", &self.bilibili.cookie_string()); }
    pub fn clear_secret(&self, key: &str) { write_secret(key, ""); }
}

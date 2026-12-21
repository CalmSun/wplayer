//! Shared application state, credential persistence and preferences.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use wplayer_audio::AudioEngine;
use wplayer_bilibili::{BilibiliClient, MediaProxy};
use wplayer_library::Library;
use wplayer_netease::NeteaseClient;

pub struct AppState {
    pub data_dir: PathBuf,
    pub audio: AudioEngine,
    pub library: Arc<Library>,
    pub netease: NeteaseClient,
    pub bilibili: BilibiliClient,
    pub proxy: MediaProxy,
    pub http: reqwest::Client,
    pub config: Mutex<Value>,
}

const SERVICE: &str = "app.wplayer.desktop";
static SECRET_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn dirs_fallback() -> PathBuf {
    SECRET_DIR.get().cloned().unwrap_or_else(std::env::temp_dir)
}

fn cookie_file(key: &str) -> PathBuf { dirs_fallback().join(format!("{key}.cookie")) }

fn read_secret(key: &str) -> Option<String> {
    // 1) legacy plaintext file in the app data dir (written as fallback when the vault is unavailable)
    if let Ok(s) = std::fs::read_to_string(cookie_file(key)) { let s = s.trim().to_string(); if !s.is_empty() { return Some(s); } }
    // 2) OS credential vault
    if let Ok(entry) = keyring::Entry::new(SERVICE, key) { if let Ok(secret) = entry.get_password() { if !secret.is_empty() { return Some(secret); } } }
    None
}

fn write_secret(key: &str, value: &str) {
    let dir = dirs_fallback(); let _ = std::fs::create_dir_all(&dir);
    let path = cookie_file(key);
    if value.is_empty() { let _ = std::fs::remove_file(&path); if let Ok(e) = keyring::Entry::new(SERVICE, key) { let _ = e.delete_credential(); } return; }
    // Try the OS vault first; fall back to a private file. Always write the file too so
    // a session survives even if the vault write silently fails on some systems.
    if let Ok(entry) = keyring::Entry::new(SERVICE, key) { let _ = entry.set_password(value); }
    let _ = std::fs::write(&path, value);
}

impl AppState {
    pub fn init(data_dir: &Path) -> (Self, ()) {
        let _ = SECRET_DIR.set(data_dir.to_path_buf());
        let _ = std::fs::create_dir_all(data_dir);
        let config_path = data_dir.join("config.json");
        let config: Value = std::fs::read_to_string(&config_path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}));
        let library = Arc::new(Library::open(data_dir.join("library.sqlite")).expect("open library db"));
        let ne_cookie = read_secret("netease");
        let netease = NeteaseClient::new(ne_cookie);
        let bilibili = BilibiliClient::new();
        if let Some(c) = read_secret("bilibili") { bilibili.set_cookie(&c); }
        let proxy = tauri::async_runtime::block_on(wplayer_bilibili::start_media_proxy()).expect("start media proxy");
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().expect("http client");
        let state = Self { data_dir: data_dir.to_path_buf(), audio: AudioEngine::new(), library, netease, bilibili, proxy, http, config: Mutex::new(config) };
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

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
    pub credential_store: String,
}

const SERVICE: &str = "app.wplayer.desktop";

fn read_secret(key: &str) -> Option<String> {
    // 1) OS credential vault (preferred)
    if let Ok(entry) = keyring::Entry::new(SERVICE, key) { if let Ok(secret) = entry.get_password() { if !secret.is_empty() { return Some(secret); } } }
    // 2) legacy plaintext file inside app data dir (kept for environments without a vault)
    let dir = dirs_fallback(); let path = dir.join(format!("{key}.cookie"));
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn write_secret(key: &str, value: &str) -> &'static str {
    let dir = dirs_fallback(); let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{key}.cookie"));
    if value.is_empty() { let _ = std::fs::remove_file(&path); if let Ok(e) = keyring::Entry::new(SERVICE, key) { let _ = e.delete_credential(); } return "removed"; }
    if let Ok(entry) = keyring::Entry::new(SERVICE, key) { if entry.set_password(value).is_ok() { let _ = std::fs::remove_file(&path); return "keyring"; } }
    let _ = std::fs::write(path, value); "file"
}

static SECRET_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn dirs_fallback() -> PathBuf {
    SECRET_DIR.get().cloned().unwrap_or_else(std::env::temp_dir)
}

fn init_secret_dir(dir: &Path) { let _ = SECRET_DIR.set(dir.to_path_buf()); }

impl AppState {
    pub fn init(data_dir: &Path) -> (Self, ()) {
        init_secret_dir(data_dir);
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
        let state = Self { data_dir: data_dir.to_path_buf(), audio: AudioEngine::new(), library, netease, bilibili, proxy, http, config: Mutex::new(config), credential_store: "unknown".into() };
        (state, ())
    }

    pub fn save_config(&self, prefs: Value) -> std::io::Result<()> {
        *self.config.lock().unwrap() = prefs.clone();
        std::fs::write(self.data_dir.join("config.json"), serde_json::to_string_pretty(&prefs).unwrap_or_default())
    }

    pub fn persist_netease_cookie(&self) { if let Some(c) = self.netease.cookie() { let _ = write_secret("netease", &c); } }
    pub fn persist_bilibili_cookie(&self) { let _ = write_secret("bilibili", &self.bilibili.cookie_string()); }
}

impl Drop for AppState {
    fn drop(&mut self) {
        if let Some(c) = self.netease.cookie() { let _ = write_secret("netease", &c); }
        let _ = write_secret("bilibili", &self.bilibili.cookie_string());
    }
}
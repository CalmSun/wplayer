//! NetEase Cloud Music provider for WPlayer.
//!
//! Transport is the crates.io ncm-api-rs SDK (weapi/eapi + reqwest client).
//! Responses are normalised into provider-neutral wplayer_core types, and LRC /
//! YRC lyrics are parsed here. A session cookie can be persisted to a caller
//! supplied path (the desktop host stores it in the OS credential vault).

pub mod official;
pub mod plain;
pub mod transport;

use std::sync::{Arc, Mutex};

use ncm_api_rs::{create_client, ApiClient, ApiResponse, Query};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wplayer_core::lyrics::{parse_lrc, LyricLine, LyricWord, Lyrics};
use wplayer_core::{format_duration, Artist, MediaItem, MediaKind, ResolvedAudio, Result, Source, WPlayerError};

fn net_err(e: impl std::fmt::Display) -> WPlayerError { WPlayerError::Network(e.to_string()) }
fn prov_err(msg: impl Into<String>) -> WPlayerError { WPlayerError::Provider(msg.into()) }

/// Standard quality levels accepted by the NetEase v1 url endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality { Standard, Higher, Exhigh, Lossless, Hires }
impl Quality {
    pub fn as_str(self) -> &'static str {
        match self { Quality::Standard => "standard", Quality::Higher => "higher", Quality::Exhigh => "exhigh", Quality::Lossless => "lossless", Quality::Hires => "hires" }
    }
    pub fn from_str_loose(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() { "standard" => Self::Standard, "higher" => Self::Higher, "lossless" => Self::Lossless, "hires" => Self::Hires, _ => Self::Exhigh }
    }
    pub fn bitrate(self) -> u32 { match self { Self::Standard => 128000, Self::Higher => 192000, Self::Exhigh => 320000, Self::Lossless | Self::Hires => 999000 } }
}

/// Logged-in account summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account { pub uid: i64, pub nickname: String, pub avatar_url: String, pub vip_type: i32 }

/// A chart's leading track preview supplied by the official toplist endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartPreview { pub name: String, pub artist: String }

/// A NetEase playlist / chart card.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistInfo {
    pub id: i64, pub name: String, pub cover_url: String, pub description: String, #[serde(default)] pub special_type: i64,
    pub track_count: u32, pub play_count: u64, pub creator: String, pub update_frequency: String,
    /// `specialType=0` describes ordinary lists, including ones owned by the account. Ownership must be derived from creator/subscriber, not that type alone.
    #[serde(default)] pub owner_id: i64, #[serde(default)] pub subscribed: Option<bool>,
    /// Up to three leading tracks when the official chart payload includes them; empty for charts without preview data.
    #[serde(default)] pub top_tracks: Vec<ChartPreview>,
}
impl PlaylistInfo {
    pub fn to_media_item(&self) -> MediaItem {
        MediaItem { id: format!("ne:pl:{}", self.id), source: Source::Netease, kind: MediaKind::Audio, title: self.name.clone(), subtitle: self.creator.clone(),
            artists: vec![], album: None, cover_url: Some(self.cover_url.clone()), duration_ms: 0, badges: vec![format!("{} 首", self.track_count)], native_id: Some(self.id.to_string()), cid: None, web_url: Some(format!("https://music.163.com/#/playlist?id={}", self.id)), local_path: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Comment { pub id: String, pub user: String, pub avatar: String, pub content: String, pub liked_count: u32, pub time_ms: i64, pub replied_user: Option<String>, #[serde(default)] pub liked: bool, #[serde(default)] pub replied_count: u32, #[serde(default)] pub location: String, #[serde(default)] pub be_replied: Option<String> }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentPage { pub hot: Vec<Comment>, pub comments: Vec<Comment>, pub total: u32, pub more: bool, pub more_hot: bool, pub cursor: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSong { pub item: MediaItem, pub song_id: i64, pub file_name: String, pub file_size: u64, #[serde(default)] pub level: String, #[serde(default)] pub added_at: i64 }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrSession { pub key: String, pub url: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrStatus { pub code: i32, pub message: String, pub logged_in: bool, pub account: Option<Account> }

/// NetEase client holding an optional session cookie.
#[derive(Clone)]
pub struct NeteaseClient {
    inner: Arc<Mutex<NeteaseInner>>,
}
struct NeteaseInner { client: ApiClient, cookie: Option<String>, cookie_path: Option<String>, http: reqwest::Client, staging_dir: Option<std::path::PathBuf> }

impl NeteaseClient {
    pub fn new(cookie: Option<String>) -> Self {
        Self { inner: Arc::new(Mutex::new(NeteaseInner { client: create_client(cookie.clone()), cookie, cookie_path: None, http: reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().expect("http client"), staging_dir: None })) }
    }
    /// Route newly downloaded bytes to an isolated staging directory owned by the caller. This does
    /// not affect playback URLs, lyrics, login, or any existing downloaded file.
    pub fn with_download_staging(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.inner.lock().unwrap().staging_dir = Some(dir.into());
        self
    }
    pub fn download_staging(&self) -> Option<std::path::PathBuf> { self.inner.lock().unwrap().staging_dir.clone() }
    /// Create a client that persists refreshed cookies to a file (one "k=v; ..." string).
    pub fn with_cookie_store(cookie: Option<String>, path: impl Into<String>) -> Self {
        let c = Self::new(cookie);
        c.inner.lock().unwrap().cookie_path = Some(path.into());
        c
    }
    pub fn cookie(&self) -> Option<String> { self.inner.lock().unwrap().cookie.clone() }
    pub fn set_cookie(&self, cookie: Option<String>) { let mut g = self.inner.lock().unwrap(); g.client = create_client(cookie.clone()); g.cookie = cookie; }
    fn client(&self) -> ApiClient { self.inner.lock().unwrap().client.clone() }
    pub(crate) fn plain_http(&self) -> reqwest::Client { self.inner.lock().unwrap().http.clone() }
    pub(crate) fn plain_cookie(&self) -> String { self.inner.lock().unwrap().cookie.clone().unwrap_or_default() }
    fn absorb(&self, resp: &ApiResponse) {
        if resp.cookie.is_empty() { return; }
        let mut g = self.inner.lock().unwrap();
        let mut parts: Vec<(String, String)> = g.cookie.as_deref().unwrap_or("").split(';').filter_map(|kv| { let (k, v) = kv.trim().split_once('=')?; Some((k.to_string(), v.to_string())) }).collect();
        for kv in &resp.cookie {
            let c = kv.split(';').next().unwrap_or(kv).trim();
            if let Some((k, v)) = c.split_once('=') { if let Some(p) = parts.iter_mut().find(|(pk, _)| pk == k) { p.1 = v.to_string(); } else { parts.push((k.to_string(), v.to_string())); } }
        }
        let merged = parts.into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        g.client = create_client(Some(merged.clone()));
        g.cookie = Some(merged.clone());
        if let Some(path) = g.cookie_path.clone() { let _ = std::fs::write(path, merged); }
    }
    async fn call(&self, path: &str, data: Value) -> Result<Value> {
        self.call_with(path, data, "weapi").await
    }
    async fn call_with(&self, path: &str, data: Value, crypto: &str) -> Result<Value> {
        let q = Query::new().param("uri", path).param("data", &data.to_string()).param("crypto", crypto);
        let resp = self.client().api(&q).await.map_err(net_err)?;
        self.absorb(&resp);
        Ok(resp.body)
    }

    // ── Login ─────────────────────────────────────────────────────────
    fn cookie_parts(cookie: &str) -> Vec<(String, String)> {
        cookie.split(';').filter_map(|kv| { let (k, v) = kv.trim().split_once('=')?; let k = k.trim(); if k.is_empty() || k.starts_with(' ') { None } else { Some((k.to_string(), v.trim().to_string())) } }).collect()
    }
    pub fn merge_cookie(old: Option<&str>, new: &str) -> String {
        let mut parts = Self::cookie_parts(old.unwrap_or(""));
        for (k, v) in Self::cookie_parts(new) {
            let lk = k.to_ascii_lowercase();
            if ["path", "domain", "expires", "max-age", "httponly", "secure", "samesite", "version", "priority"].contains(&lk.as_str()) { continue; }
            if v.is_empty() || v == "\"\"" { parts.retain(|(pk, _)| pk != &k); continue; }
            if let Some(p) = parts.iter_mut().find(|(pk, _)| pk == &k) { p.1 = v; } else { parts.push((k, v)); }
        }
        parts.into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ")
    }
    /// Install a session cookie, rebuild the SDK client and persist when a store path is set.
    fn install_cookie(&self, cookie: &str) {
        let mut g = self.inner.lock().unwrap();
        let merged = Self::merge_cookie(g.cookie.as_deref(), cookie);
        g.client = create_client(Some(merged.clone())); g.cookie = Some(merged.clone());
        if let Some(path) = g.cookie_path.clone() { let _ = std::fs::write(path, merged); }
    }
    fn http(&self) -> reqwest::Client { self.inner.lock().unwrap().http.clone() }
    fn cookie_header(&self) -> String { self.inner.lock().unwrap().cookie.clone().unwrap_or_default() }
    /// Desktop-client User-Agent recommended by the NetEase desktop QR flow. Web-browser UAs are
    /// frequently answered with 8821 (请切换其他登录方式或升级新版本再试) or -462 risk-control.
    pub const DESKTOP_UA: &'static str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) NeteaseMusicDesktop/2.3.17.1034";
    /// Anonymous device cookies that the official desktop/web clients always carry. Missing them
    /// makes the QR endpoints treat the poll as an unknown device.
    fn device_cookies() -> String {
        let now = now_ms();
        let nuid = format!("{:016x}{:016x}", (now as u128).wrapping_mul(6364136223846793005) as u64, (now as u128).wrapping_mul(1442695040888963407) as u64 ^ 0x9e3779b97f4a7c15);
        let dev = format!("wp{:04x}.{}.01.0", (now as u64 & 0xffff), now);
        format!("_ntes_nuid={nuid}; _ntes_nnid={nuid},{now}; WNMCID={dev}; WEVNSM=1.0.0; __remember_me=true; ntes_kaola_ad=1; os=pc; appver=3.1.17.204416; osver=Microsoft-Windows-10-Professional-build-19045-64bit; channel=netease; deviceId={dev}")
    }
    /// Request a QR login key through the desktop API (interface.music.163.com, type=3) with a
    /// desktop-client User-Agent and device cookies. Falls back to the plain music.163.com endpoint.
    pub async fn qr_key(&self) -> Result<QrSession> {
        let ts = now_ms().to_string();
        let base_cookie = Self::merge_cookie(Some(&Self::device_cookies()), &self.cookie_header());
        let desktop = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build().map_err(net_err)?;
        for base in ["https://interface.music.163.com", "https://music.163.com"] {
            let resp = desktop.post(format!("{base}/api/login/qrcode/unikey"))
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("User-Agent", Self::DESKTOP_UA).header("Referer", transport::BASE).header("Origin", transport::BASE)
                .header("Accept", "*/*").header("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8")
                .header("Cookie", &base_cookie)
                .body(format!("type=3&timestamp={ts}"))
                .send().await;
            let Ok(resp) = resp else { continue; };
            let Ok(text) = resp.text().await else { continue; };
            let Some(v) = transport::parse_first_json(&text) else { continue; };
            if let Some(key) = v.get("unikey").and_then(Value::as_str).filter(|k| !k.is_empty()) {
                return Ok(QrSession { url: format!("https://music.163.com/login?codekey={key}"), key: key.to_string() });
            }
            let code = v.get("code").and_then(Value::as_i64).unwrap_or(0);
            if code == -462 || code == 8821 { return Err(prov_err(format!("网易云风控限制了当前网络出口（code={code}），请稍后重试或改用手机号登录 / 导入 Cookie"))); }
        }
        let q = Query::new().param("timestamp", &ts);
        if let Ok(resp) = self.client().login_qr_key(&q).await {
            if let Some(key) = resp.body.get("unikey").and_then(Value::as_str).filter(|k| !k.is_empty()) {
                return Ok(QrSession { url: format!("https://music.163.com/login?codekey={key}"), key: key.to_string() });
            }
        }
        Err(prov_err("获取二维码 key 失败：网易云接口暂不可用"))
    }
    /// Poll QR login state: 800 expired, 801 waiting, 802 scanned, 803 success.
    /// Cookies arrive through Set-Cookie headers. Polls use the same desktop client identity
    /// (UA + device cookies) that created the key, otherwise the server answers 8821/-462.
    pub async fn qr_check(&self, key: &str) -> Result<QrStatus> {
        let ts = now_ms().to_string();
        let cookie = Self::merge_cookie(Some(&Self::device_cookies()), &self.cookie_header());
        let desktop = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build().map_err(net_err)?;
        let mut body = Value::Null;
        let mut set_cookies: Vec<String> = Vec::new();
        for base in ["https://interface.music.163.com", "https://music.163.com"] {
            let resp = desktop.post(format!("{base}/api/login/qrcode/client/login"))
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("User-Agent", Self::DESKTOP_UA).header("Referer", transport::BASE).header("Origin", transport::BASE)
                .header("Accept", "*/*").header("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8")
                .header("Cookie", &cookie)
                .body(format!("key={}&type=3&timestamp={ts}", urlencoding::encode(key)))
                .send().await;
            let Ok(resp) = resp else { continue; };
            set_cookies = resp.headers().get_all(reqwest::header::SET_COOKIE).iter().filter_map(|v| v.to_str().ok().map(str::to_string)).collect();
            let Ok(text) = resp.text().await else { continue; };
            if let Some(v) = transport::parse_first_json(&text) { if v.get("code").and_then(Value::as_i64).is_some() { body = v; break; } }
        }
        if body.is_null() { return Err(prov_err("二维码状态查询失败：网易云接口无响应")); }
        let code = body.get("code").and_then(Value::as_i64).unwrap_or(0) as i32;
        let mut message = body.get("message").and_then(Value::as_str).unwrap_or("").to_string();
        if code != 803 {
            if code == 8821 || code == -462 { message = format!("网易云风控拦截了本次登录（code={code}）：{message}。可稍后重试，或改用手机号登录 / 导入 Cookie"); }
            return Ok(QrStatus { code, message, logged_in: false, account: None });
        }
        let mut cookie_text = set_cookies.drain(..).map(|c| c.split(';').next().unwrap_or(&c).trim().to_string()).collect::<Vec<_>>().join("; ");
        if let Some(c) = body.get("cookie").and_then(Value::as_str).filter(|c| !c.is_empty()) { if !cookie_text.is_empty() { cookie_text.push_str("; "); } cookie_text.push_str(c); }
        if let Some(obj) = body.get("cookie").and_then(Value::as_object) { for (k, v) in obj { if let Some(s) = v.as_str() { if !cookie_text.is_empty() { cookie_text.push_str("; "); } cookie_text.push_str(&format!("{k}={s}")); } } }
        if cookie_text.contains("MUSIC_U=") { self.install_cookie(&cookie_text); }
        let mut account = None;
        for attempt in 0..6 {
            match self.account().await { Ok(a) => { account = Some(a); break; } Err(_) if attempt < 5 => { tokio::time::sleep(std::time::Duration::from_millis(400)).await; } Err(_) => {} }
        }
        let logged_in = account.is_some() && self.inner.lock().unwrap().cookie.as_deref().map(|c| c.contains("MUSIC_U=")).unwrap_or(false);
        if logged_in { return Ok(QrStatus { code: 803, message: "登录成功".to_string(), logged_in: true, account }); }
        Ok(QrStatus { code: 802, message: "已确认登录但会话尚未生效，请稍候…".to_string(), logged_in: false, account: None })
    }
    /// Import a browser/desktop Cookie header string (must contain MUSIC_U) and verify it.
    pub async fn import_cookie(&self, raw: &str) -> Result<Account> {
        let text = raw.trim();
        if !text.contains("MUSIC_U=") { return Err(prov_err("Cookie 中缺少 MUSIC_U，请从已登录 music.163.com 的浏览器请求头复制完整 Cookie")); }
        let previous = self.cookie();
        self.install_cookie(text);
        match self.account().await {
            Ok(acc) => Ok(acc),
            Err(_) => {
                // Roll back so a bad paste never destroys a working session.
                self.set_cookie(previous);
                Err(prov_err("Cookie 无效或已过期：网易云未返回账号资料，请确认复制的是已登录 music.163.com 的完整 Cookie（含 MUSIC_U）"))
            }
        }
    }

    /// Log in with phone + password through weapi; cookies come from Set-Cookie headers.
    pub async fn login_cellphone(&self, phone: &str, password: &str, countrycode: &str) -> Result<Account> {
        let mut hasher = md5::Md5::new();
        use md5::Digest;
        hasher.update(password.as_bytes());
        let md5_password = format!("{:x}", hasher.finalize());
        let data = serde_json::json!({"type": "1", "https": "true", "phone": phone, "countrycode": countrycode, "remember": "true", "password": md5_password, "timestamp": now_ms()});
        let (params, enc) = transport::weapi(&data);
        let form = format!("params={}&encSecKey={}", urlencoding::encode(&params), enc);
        let resp = self.http().post("https://music.163.com/weapi/login/cellphone?csrf_token=")
            .header("Content-Type", "application/x-www-form-urlencoded").header("Referer", transport::BASE).header("Origin", transport::BASE).header("User-Agent", transport::UA)
            .body(form).send().await.map_err(net_err)?;
        let cookies: Vec<String> = resp.headers().get_all(reqwest::header::SET_COOKIE).iter().filter_map(|v| v.to_str().ok().map(str::to_string)).collect();
        let text = resp.text().await.map_err(net_err)?;
        let body = transport::parse_first_json(&text).unwrap_or(Value::Null);
        let code = body.get("code").and_then(Value::as_i64).unwrap_or(0);
        if code != 200 { return Err(WPlayerError::AuthRequired(body.get("message").and_then(Value::as_str).unwrap_or("login failed").to_string())); }
        let mut cookie_text = cookies.iter().map(|c| c.split(';').next().unwrap_or(c).trim().to_string()).collect::<Vec<_>>().join("; ");
        if let Some(c) = body.get("cookie").and_then(Value::as_str) { if !cookie_text.is_empty() { cookie_text.push_str("; "); } cookie_text.push_str(c); }
        if cookie_text.contains("MUSIC_U=") { self.install_cookie(&cookie_text); }
        self.account().await
    }
    /// Current logged-in account (profile + VIP type). Tries the SDK eapi path, then weapi.
    pub async fn account(&self) -> Result<Account> {
        if self.has_session() { if let Ok(a) = self.account_official().await { return Ok(a); } }
        let q = Query::new().param("timestamp", &now_ms().to_string());
        let mut body = match self.client().user_account(&q).await { Ok(resp) => resp.body, Err(_) => Value::Null };
        let profile_ok = |b: &Value| b.get("profile").map(|p| !p.is_null()).unwrap_or(false) || b.pointer("/data/profile").map(|p| !p.is_null()).unwrap_or(false);
        if !profile_ok(&body) {
            if let Ok(b) = self.fallback("/w/nuser/account/get", serde_json::json!({}), false).await { body = b; }
        }
        let profile = body.get("profile").filter(|p| !p.is_null()).or_else(|| body.pointer("/data/profile").filter(|p| !p.is_null())).ok_or_else(|| WPlayerError::AuthRequired("not logged in".into()))?;
        Ok(Account { uid: profile.get("userId").and_then(Value::as_i64).unwrap_or(0), nickname: profile.get("nickname").and_then(Value::as_str).unwrap_or("").to_string(),
            avatar_url: profile.get("avatarUrl").and_then(Value::as_str).unwrap_or("").to_string(), vip_type: body.get("account").and_then(|a| a.get("vipType")).and_then(Value::as_i64).unwrap_or(0) as i32 })
    }

    /// Clear the session locally. The remote logout call is best-effort and time-boxed.
    pub async fn logout(&self) -> Result<()> {
        self.set_cookie(None);
        let path = self.inner.lock().unwrap().cookie_path.clone();
        if let Some(p) = path { let _ = std::fs::remove_file(p); }
        let _ = tokio::time::timeout(std::time::Duration::from_secs(4), self.call("/logout", serde_json::json!({}))).await;
        Ok(())
    }

    // ── Discovery ─────────────────────────────────────────────────────
    /// Song search via cloudsearch, with fallback to older endpoints.
    pub async fn search_songs(&self, keywords: &str, limit: u32, offset: u32) -> Result<Vec<MediaItem>> {
        let q = Query::new().param("keywords", keywords).param("type", "1").param("limit", &limit.to_string()).param("offset", &offset.to_string());
        let resp = self.client().cloudsearch(&q).await.map_err(net_err)?;
        let mut songs = extract_songs(&resp.body);
        if songs.is_empty() {
            let data = serde_json::json!({"s": keywords, "type": 1, "limit": limit, "offset": offset, "total": true});
            let body = self.call("/cloudsearch/get/web", data.clone()).await.unwrap_or(Value::Null);
            songs = extract_songs(&body);
            if songs.is_empty() { let body2 = self.call("/search/get/web", data).await.unwrap_or(Value::Null); songs = extract_songs(&body2); }
        }
        Ok(songs)
    }
    pub async fn hot_search(&self) -> Result<Vec<String>> {
        let q = Query::new().param("timestamp", &now_ms().to_string());
        let resp = self.client().search_hot(&q).await.map_err(net_err)?;
        let arr = resp.body.pointer("/result/hots").or_else(|| resp.body.get("data")).and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(arr.iter().filter_map(|v| v.get("first").and_then(Value::as_str).or_else(|| v.get("searchWord").and_then(Value::as_str)).map(str::to_string)).collect())
    }
    pub async fn song_detail(&self, ids: &[i64]) -> Result<Vec<MediaItem>> {
        let joined = ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        let q = Query::new().param("ids", &joined).param("timestamp", &now_ms().to_string());
        let resp = self.client().song_detail(&q).await.map_err(net_err)?;
        Ok(resp.body.get("songs").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(song_to_item).collect())
    }
    pub async fn user_playlists(&self, uid: i64, limit: u32, offset: u32) -> Result<Vec<PlaylistInfo>> {
        if self.has_session() { if let Ok(list) = self.user_playlists_official(uid, limit, offset).await { if !list.is_empty() { return Ok(list); } } }
        let q = Query::new().param("uid", &uid.to_string()).param("limit", &limit.to_string()).param("offset", &offset.to_string()).param("timestamp", &now_ms().to_string());
        let list = match self.client().user_playlist(&q).await { Ok(resp) => resp.body.get("playlist").and_then(Value::as_array).cloned().unwrap_or_default(), Err(_) => vec![] };
        if list.is_empty() { return self.user_playlists_plain(uid, limit, offset).await; }
        Ok(list.iter().map(playlist_to_info).collect())
    }
    pub async fn playlist_detail(&self, id: i64) -> Result<(PlaylistInfo, Vec<MediaItem>)> {
        let q = Query::new().param("id", &id.to_string()).param("s", "8");
        let resp = self.client().playlist_detail(&q).await.map_err(net_err)?;
        let pl = resp.body.get("playlist").ok_or_else(|| prov_err("missing playlist"))?;
        let info = playlist_to_info(pl);
        let tracks = pl.get("tracks").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(song_to_item).collect();
        Ok((info, tracks))
    }
    pub async fn toplist(&self) -> Result<Vec<PlaylistInfo>> {
        let q = Query::new().param("timestamp", &now_ms().to_string());
        let list = match self.client().toplist(&q).await { Ok(resp) => resp.body.get("list").and_then(Value::as_array).cloned().unwrap_or_default(), Err(_) => vec![] };
        if list.is_empty() { return self.toplist_plain().await; }
        let mut charts: Vec<PlaylistInfo> = list.iter().map(playlist_to_info).collect();
        // The SDK toplist omits top-track previews. Enrich from the plain official detail as a best-effort step;
        // a failure here must never remove the charts the SDK already returned.
        if charts.iter().any(|c| c.top_tracks.is_empty()) {
            if let Ok(rich) = self.toplist_plain().await { merge_chart_metadata(&mut charts, rich); }
        }
        Ok(charts)
    }
    /// Recommended playlists for the current (or anonymous) session.
    pub async fn recommended_playlists(&self) -> Result<Vec<PlaylistInfo>> {
        let q = Query::new().param("timestamp", &now_ms().to_string());
        let resp = self.client().recommend_resource(&q).await.map_err(net_err)?;
        let arr = resp.body.get("recommend").and_then(Value::as_array).cloned().unwrap_or_default();
        if !arr.is_empty() { return Ok(arr.iter().map(playlist_to_info).collect()); }
        if let Ok(list) = self.recommended_plain().await { if !list.is_empty() { return Ok(list); } }
        let q2 = Query::new().param("limit", "12").param("timestamp", &now_ms().to_string());
        let resp2 = self.client().personalized(&q2).await.map_err(net_err)?;
        Ok(resp2.body.get("result").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(playlist_to_info).collect())
    }
    /// Daily recommended songs (requires login).
    pub async fn recommend_songs(&self) -> Result<Vec<MediaItem>> {
        let q = Query::new().param("timestamp", &now_ms().to_string());
        let resp = self.client().recommend_songs(&q).await.map_err(net_err)?;
        Ok(extract_songs(&resp.body))
    }

    // ── Playback ──────────────────────────────────────────────────────
    /// Resolve a playable URL for one song.
    /// Chain: SDK v1 (eapi) → kaoyan-derived weapi v1 → SDK legacy → weapi legacy.
    pub async fn song_url(&self, id: i64, quality: Quality) -> Result<ResolvedAudio> {
        // Plain official endpoints first: eapi/weapi are frequently risk-controlled for anonymous callers.
        let item = match self.song_detail_plain(&[id]).await { Ok(v) if !v.is_empty() => v.into_iter().next().unwrap(), _ => self.song_detail(&[id]).await?.into_iter().next().ok_or_else(|| WPlayerError::Unavailable(format!("song {id} not found")))? };
        let data_v1 = serde_json::json!({"ids": format!("[{id}]"), "level": quality.as_str(), "encodeType": "flac"});
        let q = Query::new().param("id", &id.to_string()).param("level", quality.as_str());
        // The outer redirect only ever serves a 128 kbps MP3, whatever level was requested. For a signed-in
        // listener who asked for a higher tier, try the encrypted v1 endpoints first so their preference is
        // honoured; only accept a full, unrestricted stream and otherwise fall back to the outer URL below.
        if prefers_entitled_url(self.cookie().as_deref(), quality) {
            if let Ok(resp) = self.client().song_url_v1(&q).await { if let Some(a) = parse_url_response(&resp.body, item.clone(), quality) { if is_full_stream(&a) { return Ok(a); } } }
            if let Ok(body) = self.fallback("/song/enhance/player/url/v1", data_v1.clone(), false).await { if let Some(a) = parse_url_response(&body, item.clone(), quality) { if is_full_stream(&a) { return Ok(a); } } }
        }
        if let Ok(a) = self.song_url_plain(id, &item, quality).await { return Ok(a); }
        // 1) SDK eapi v1
        if let Ok(resp) = self.client().song_url_v1(&q).await { if let Some(a) = parse_url_response(&resp.body, item.clone(), quality) { return Ok(a); } }
        // 2) kaoyan-derived weapi v1 (eapi may be risk-controlled)
        if let Ok(body) = self.fallback("/song/enhance/player/url/v1", data_v1, false).await { if let Some(a) = parse_url_response(&body, item.clone(), quality) { return Ok(a); } }
        // 3) SDK legacy enhance
        let q2 = Query::new().param("id", &id.to_string()).param("br", &quality.bitrate().to_string());
        if let Ok(resp2) = self.client().song_url(&q2).await { if let Some(mut a) = parse_url_response(&resp2.body, item.clone(), quality) { a.quality = format!("{} · legacy", a.quality); return Ok(a); } }
        // 4) weapi legacy
        let data_legacy = serde_json::json!({"ids": format!("[{id}]"), "br": quality.bitrate()});
        if let Ok(body) = self.fallback("/song/enhance/player/url", data_legacy, false).await { if let Some(mut a) = parse_url_response(&body, item.clone(), quality) { a.quality = format!("{} · legacy", a.quality); return Ok(a); } }
        Err(WPlayerError::Unavailable(format!("歌曲《{}》当前账号/地区暂无可播放地址（可能为 VIP 或版权受限）", item.title)))
    }

    // ── Lyrics ────────────────────────────────────────────────────────
    /// Fetch and parse LRC + translation + romanisation + YRC word timings.
    pub async fn lyric(&self, id: i64) -> Result<Lyrics> {
        let q = Query::new().param("id", &id.to_string()).param("timestamp", &now_ms().to_string());
        // The new SDK endpoint returns the word-timed YRC track. The older /api/song/lyric
        // endpoint mostly returns line-level LRC only; ask for the richer response first and
        // keep whichever response actually contains word timings or the best line-level data.
        let mut best: Option<Lyrics> = None;
        if let Ok(resp) = self.client().lyric_new(&q).await {
            let parsed = parse_lyric_body(&resp.body);
            if parsed.lines.iter().any(|l| !l.words.is_empty()) { return Ok(parsed); }
            if parsed.synced || !parsed.lines.is_empty() { best = Some(parsed); }
        }
        if let Ok(resp) = self.client().lyric(&q).await {
            let parsed = parse_lyric_body(&resp.body);
            if parsed.lines.iter().any(|l| !l.words.is_empty()) { return Ok(parsed); }
            if best.is_none() && (parsed.synced || !parsed.lines.is_empty()) { best = Some(parsed); }
        }
        if let Some(b) = best { return Ok(b); }
        // Plain official fallback (no eapi/weapi needed).
        self.lyric_plain(id).await
    }

    // ── Account actions ───────────────────────────────────────────────
    pub async fn like(&self, id: i64, like: bool) -> Result<()> {
        if self.has_session() { return self.like_official(id, like).await; }
        let q = Query::new().param("id", &id.to_string()).param("like", if like { "true" } else { "false" }).param("timestamp", &now_ms().to_string());
        let resp = self.client().like(&q).await.map_err(net_err)?;
        if resp.body.get("code").and_then(Value::as_i64).unwrap_or(200) != 200 { return Err(WPlayerError::AuthRequired("like failed (login required)".into())); }
        Ok(())
    }
    pub async fn likelist(&self, uid: i64) -> Result<Vec<i64>> {
        if let Ok(ids) = self.likelist_official(uid).await { return Ok(ids); }
        let q = Query::new().param("uid", &uid.to_string()).param("timestamp", &now_ms().to_string());
        let resp = self.client().likelist(&q).await.map_err(net_err)?;
        Ok(resp.body.get("ids").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_i64).collect())
    }
    pub async fn comments(&self, song_id: i64, limit: u32, offset: u32) -> Result<Vec<Comment>> {
        let q = Query::new().param("id", &song_id.to_string()).param("limit", &limit.to_string()).param("offset", &offset.to_string());
        let resp = self.client().comment_music(&q).await.map_err(net_err)?;
        Ok(parse_comments(&resp.body))
    }
    /// Curated hot comments for a song id. Falls back gracefully when the endpoint is unavailable.
    pub async fn hot_comments(&self, song_id: i64) -> Vec<Comment> { self.comments_page(song_id, 20, 0).await.map(|p| p.hot).unwrap_or_default() }
    /// Latest comments: ordinary rows from the time-sorted stream, newest first. Server-pinned
    /// hot comments are returned separately in `hot` (first page only) and are never merged into
    /// the offset-paginated list, otherwise page 1 appears larger than the server page and the
    /// next offset skips ordinary comments. Both public and authenticated requests use the plain
    /// official endpoint, which works with or without a session cookie.
    pub async fn comments_sorted(&self, song_id: i64, limit: u32, offset: u32) -> Result<CommentPage> {
        self.comments_sorted_official(song_id, limit, offset).await
    }
    /// Paginated comments with the pinned hot list plus ordinary rows. Tries the normalized plain
    /// endpoint first, then falls back to the SDK transport when that endpoint is unavailable.
    pub async fn comments_page(&self, song_id: i64, limit: u32, offset: u32) -> Result<CommentPage> {
        if let Ok(page) = self.comments_new_official(song_id, limit, offset).await { return Ok(page); }
        let mut last_err = String::new();
        for path in ["/v1/resource/comments/R_SO_4_{id}", "/v1/resource/comments/R_SO_4_{id}?offset={offset}&limit={limit}"] {
            let data = serde_json::json!({"rid": song_id.to_string(), "limit": limit, "offset": offset, "beforeTime": 0, "beforeTimeStr": ""});
            match self.call(&path.replace("{id}", &song_id.to_string()).replace("{offset}", &offset.to_string()).replace("{limit}", &limit.to_string()), data).await {
                Ok(body) if body.get("comments").is_some() => return Ok(parse_comment_page(&body)),
                Ok(_) => {}
                Err(e) => last_err = e.to_string(),
            }
        }
        let body = self.fallback(&format!("/v1/resource/comments/R_SO_4_{song_id}"), serde_json::json!({"rid": song_id.to_string(), "limit": limit, "offset": offset}), false).await.map_err(|e| WPlayerError::Network(if last_err.is_empty() { e.to_string() } else { format!("{last_err}; {e}") }))?;
        Ok(parse_comment_page(&body))
    }
    /// Like or unlike a comment. Requires login. Tries eapi (mobile client), weapi, then the plain official endpoint.
    pub async fn like_comment(&self, song_id: i64, comment_id: &str, like: bool) -> Result<()> {
        if self.has_session() { return self.like_comment_official(song_id, comment_id, like).await; }
        let path = if like { "/v1/comment/like" } else { "/v1/comment/unlike" };
        let thread = format!("R_SO_4_{song_id}");
        let data = serde_json::json!({"threadId": thread, "commentId": comment_id.to_string()});
        let mut errors: Vec<String> = Vec::new();
        // 1) eapi (same as kaoyan-helper smartRequest: eapi first, weapi fallback)
        match self.call_with(path, data.clone(), "eapi").await {
            Ok(body) => { let code = body.get("code").and_then(Value::as_i64).unwrap_or(-1); if code == 200 { return Ok(()); } errors.push(format!("eapi code={code} {}", body.get("message").and_then(Value::as_str).unwrap_or(""))); }
            Err(e) => errors.push(format!("eapi: {e}")),
        }
        // 2) weapi
        if let Ok(body) = self.fallback(path, data.clone(), false).await { let code = body.get("code").and_then(Value::as_i64).unwrap_or(-1); if code == 200 { return Ok(()); } errors.push(format!("weapi code={code} {}", body.get("message").and_then(Value::as_str).unwrap_or(""))); }
        // 3) plain official endpoint (requires a logged-in cookie)
        let plain = if like { format!("https://music.163.com/api/v1/comment/like?threadId={thread}&commentId={comment_id}&timestamp={}", now_ms()) } else { format!("https://music.163.com/api/v1/comment/unlike?threadId={thread}&commentId={comment_id}&timestamp={}", now_ms()) };
        let resp = self.plain_http().post(&plain).header("User-Agent", transport::UA).header("Referer", transport::BASE).header("Origin", transport::BASE).header("Cookie", self.plain_cookie()).send().await;
        if let Ok(resp) = resp { if let Ok(text) = resp.text().await { if let Some(v) = transport::parse_first_json(&text) { let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1); if code == 200 { return Ok(()); } errors.push(format!("plain code={code} {}", v.get("message").and_then(Value::as_str).unwrap_or(""))); } } }
        let has_cookie = self.plain_cookie().contains("MUSIC_U=");
        if !has_cookie { return Err(WPlayerError::AuthRequired("登录网易云音乐后才能给评论点赞".into())); }
        Err(WPlayerError::Provider(format!("评论点赞失败（{}）；如持续失败请尝试重新登录网易云", errors.join(" | "))))
    }

    /// Heart-beat / intelligence mode playlist: songs similar to `song_id` seeded by `playlist_id`.
    pub async fn intelligence_list(&self, song_id: i64, playlist_id: i64) -> Result<Vec<MediaItem>> {
        if self.has_session() { return self.intelligence_list_official(song_id, playlist_id).await; }
        let data = serde_json::json!({"songId": song_id, "playlistId": playlist_id, "startMusicId": song_id, "count": 1, "type": "fromPlayOne"});
        if let Ok(body) = self.call("/playmode/intelligence/list", data.clone()).await { let songs = extract_songs(&body); if !songs.is_empty() { return Ok(songs); } }
        if let Ok(body) = self.fallback("/playmode/intelligence/list", data.clone(), false).await { let songs = extract_songs(&body); if !songs.is_empty() { return Ok(songs); } }
        // Fallback: plain official song detail of the seed plus recommendations.
        let _ = data;
        self.recommend_songs().await
    }
    /// Public profile summary of a NetEase user.
    pub async fn user_detail(&self, uid: i64) -> Result<Value> {
        let data = serde_json::json!({"uid": uid, "timestamp": now_ms()});
        if let Ok(b) = self.call("/w/v1/user/detail", data.clone()).await { if b.get("profile").is_some() { return Ok(b); } }
        if let Ok(b) = self.fallback("/w/v1/user/detail", data, false).await { if b.get("profile").is_some() { return Ok(b); } }
        let url = format!("https://music.163.com/api/v1/user/detail/{uid}");
        let body = self.plain_json(&url).await?;
        Ok(body)
    }
    /// Songs in the user's "liked" playlist (我喜欢的音乐).
    pub async fn liked_songs(&self, uid: i64) -> Result<Vec<MediaItem>> {
        if self.has_session() { return self.liked_songs_official(uid).await; }
        let body = self.plain_json(&format!("https://music.163.com/api/song/like/get?uid={uid}")).await?;
        let ids: Vec<i64> = body.get("ids").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_i64).collect();
        if ids.is_empty() { return Ok(vec![]); }
        let mut out = Vec::new();
        for chunk in ids.chunks(200) { if let Ok(mut v) = self.song_detail_plain(chunk).await { out.append(&mut v); } }
        Ok(out)
    }
    /// Download a song using `dest` as a stem; the real container extension is chosen from the bytes.
    /// Returns the final URL used. Kept on the old path only for the plain fallback below.
    pub async fn download_song(&self, id: i64, quality: Quality, dest: &std::path::Path) -> Result<String> {
        return self.download_song_official(id, quality, dest).await;
        #[allow(unreachable_code)] let item = self.song_detail_plain(&[id]).await?.into_iter().next().ok_or_else(|| WPlayerError::Unavailable(format!("song {id} not found")))?;
        let resolved = match self.song_url_plain(id, &item, quality).await { Ok(a) => a, Err(_) => self.song_url(id, quality).await? };
        if resolved.url.is_empty() { return Err(WPlayerError::Unavailable("无法获取下载地址".into())); }
        let resp = self.plain_http().get(&resolved.url).header("User-Agent", transport::UA).header("Referer", transport::BASE).send().await.map_err(net_err)?;
        if !resp.status().is_success() { return Err(WPlayerError::Network(format!("下载失败 HTTP {}", resp.status()))); }
        let bytes = resp.bytes().await.map_err(net_err)?;
        if bytes.len() < 4096 { return Err(WPlayerError::Unavailable("下载内容为空或不可用".into())); }
        let final_path = crate::official::with_audio_extension(dest, crate::official::audio_extension_from_bytes(&bytes));
        if let Some(parent) = final_path.parent() { let _ = std::fs::create_dir_all(parent); }
        std::fs::write(&final_path, &bytes).map_err(|e| WPlayerError::Io(e))?;
        Ok(resolved.url)
    }
    /// Songs stored in the user's NetEase cloud drive.
    pub async fn cloud_drive(&self, limit: u32, offset: u32) -> Result<Vec<CloudSong>> {
        if self.has_session() { return self.cloud_drive_official(limit, offset).await; }
        let q = Query::new().param("limit", &limit.to_string()).param("offset", &offset.to_string()).param("timestamp", &now_ms().to_string());
        let resp = self.client().user_cloud(&q).await.map_err(net_err)?;
        let arr = resp.body.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(arr.iter().filter_map(|s| { let mut item = song_to_item(s)?; item.badges.push("云盘".into()); let id = item.native_id.as_deref().and_then(|v| v.parse().ok()).unwrap_or(0); Some(CloudSong { item, song_id: id, file_name: s.get("fileName").and_then(Value::as_str).unwrap_or("").to_string(), file_size: s.get("fileSize").and_then(Value::as_u64).unwrap_or(0), level: s.get("level").and_then(Value::as_str).unwrap_or("").to_string(), added_at: s.get("addTime").and_then(Value::as_i64).unwrap_or(0) }) }).collect())
    }
    /// EAPI transport probe (client encryption, mobile-style headers).
    pub async fn call_eapi(&self, path: &str, data: Value) -> Result<Value> { self.call_with(path, data, "eapi").await }
    /// Generic passthrough for endpoints not wrapped yet (returns raw JSON).
    pub async fn raw(&self, path: &str, data: Value) -> Result<Value> { self.call(path, data).await }
    /// Fallback transport (kaoyan-helper-next derived eapi/weapi).
    pub async fn fallback(&self, path: &str, data: Value, eapi: bool) -> Result<Value> {
        let (http, cookie) = { let g = self.inner.lock().unwrap(); (g.http.clone(), g.cookie.clone().unwrap_or_default()) };
        let res = if eapi { transport::post_eapi(&http, path, data.clone(), &cookie).await } else { transport::post_weapi(&http, path, data.clone(), &cookie).await };
        res.map_err(|e| WPlayerError::Network(e))
    }
}

fn comment_from_value(c: &Value) -> Comment {
    Comment {
        id: c.get("commentId").map(|v| v.to_string().trim_matches('"').to_string()).unwrap_or_default(),
        user: c.pointer("/user/nickname").and_then(Value::as_str).unwrap_or("").to_string(),
        avatar: c.pointer("/user/avatarUrl").and_then(Value::as_str).unwrap_or("").to_string(),
        content: c.get("content").and_then(Value::as_str).unwrap_or("").to_string(),
        liked_count: c.get("likedCount").and_then(Value::as_u64).unwrap_or(0) as u32,
        time_ms: c.get("time").and_then(Value::as_i64).unwrap_or(0),
        replied_user: c.pointer("/beReplied/0/user/nickname").and_then(Value::as_str).map(str::to_string),
        liked: c.get("liked").and_then(Value::as_bool).unwrap_or(false),
        // Different NetEase endpoints name the total differently; absent values stay zero.
        replied_count: c.get("repliedCount").or_else(|| c.get("replyCount")).and_then(Value::as_u64).unwrap_or(0) as u32,
        location: c.pointer("/ipLocation/location").and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| c.pointer("/user/location").and_then(Value::as_str))
            .unwrap_or("").to_string(),
        be_replied: c.pointer("/beReplied/0/content").and_then(Value::as_str).map(str::to_string),
    }
}

fn parse_comment_page(body: &Value) -> CommentPage {
    let hot = body.get("hotComments").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(comment_from_value).collect();
    let comments = body.get("comments").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(comment_from_value).collect();
    CommentPage { hot, comments, total: body.get("total").and_then(Value::as_u64).unwrap_or(0) as u32, more: body.get("more").and_then(Value::as_bool).unwrap_or(false), more_hot: body.get("moreHot").and_then(Value::as_bool).unwrap_or(false), cursor: body.get("cursor").map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default() }
}

fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

fn upgrade_cover(url: &str) -> Option<String> {
    if url.is_empty() { return None; }
    let u = if let Some(rest) = url.strip_prefix("http://") { format!("https://{rest}") } else { url.to_string() };
    Some(format!("{u}?param=500y500"))
}

fn artists_of(v: &Value) -> Vec<Artist> {
    v.get("ar").or_else(|| v.get("artists")).and_then(Value::as_array).map(|arr| arr.iter().map(|a| Artist { name: a.get("name").and_then(Value::as_str).unwrap_or("").to_string(), id: a.get("id").and_then(Value::as_i64).map(|i| i.to_string()) }).filter(|a| !a.name.is_empty()).collect()).unwrap_or_default()
}

/// Convert a raw NetEase song object into a MediaItem.
pub fn song_to_item(s: &Value) -> Option<MediaItem> {
    let id = s.get("id").and_then(Value::as_i64)?;
    let title = s.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    let artists = artists_of(s);
    let subtitle = if artists.is_empty() { "未知歌手".to_string() } else { artists.iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(" / ") };
    let album_obj = s.get("al").or_else(|| s.get("album"));
    let album = album_obj.and_then(|a| a.get("name")).and_then(Value::as_str).map(str::to_string);
    let cover = album_obj.and_then(|a| a.get("picUrl")).and_then(Value::as_str).and_then(upgrade_cover);
    let duration_ms = s.get("dt").or_else(|| s.get("duration")).and_then(Value::as_u64).unwrap_or(0);
    let mut badges = Vec::new();
    let fee = s.get("fee").and_then(Value::as_i64).unwrap_or(0);
    if s.get("privilege").and_then(|p| p.get("maxbr")).and_then(Value::as_u64).map(|b| b >= 999000).unwrap_or(false) { badges.push("SQ".into()); }
    if fee == 1 { badges.push("VIP".into()); }
    if s.get("mv").and_then(Value::as_i64).unwrap_or(0) > 0 { badges.push("MV".into()); }
    let _ = format_duration(duration_ms);
    Some(MediaItem { id: format!("ne:{id}"), source: Source::Netease, kind: MediaKind::Audio, title, subtitle, artists, album, cover_url: cover, duration_ms, badges, native_id: Some(id.to_string()), cid: None, web_url: Some(format!("https://music.163.com/#/song?id={id}")), local_path: None })
}

fn extract_songs(body: &Value) -> Vec<MediaItem> {
    let arr = body.pointer("/result/songs").or_else(|| body.get("songs")).or_else(|| body.pointer("/data/songs")).and_then(Value::as_array).cloned().unwrap_or_default();
    arr.iter().filter_map(song_to_item).collect()
}

fn playlist_to_info(v: &Value) -> PlaylistInfo {
    // Recommendation endpoints return `picUrl` (personalized / recommend_resource) while playlist APIs use `coverImgUrl`; older payloads use `coverUrl`.
    let cover = ["coverImgUrl", "picUrl", "coverUrl", "cover"].iter().find_map(|k| v.get(*k).and_then(Value::as_str)).filter(|u| !u.is_empty());
    let creator = v.get("creator").and_then(|c| c.get("nickname")).and_then(Value::as_str).filter(|n| !n.is_empty()).or_else(|| v.get("nickname").and_then(Value::as_str)).unwrap_or("网易云音乐").to_string();
    let track_count = v.get("trackCount").or_else(|| v.get("track_count")).and_then(Value::as_u64).unwrap_or(0) as u32;
    let play_count = v.get("playCount").or_else(|| v.get("playcount")).or_else(|| v.get("play_count")).and_then(Value::as_u64).unwrap_or(0);
    PlaylistInfo { id: v.get("id").and_then(Value::as_i64).unwrap_or(0), name: v.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
        cover_url: cover.and_then(upgrade_cover).unwrap_or_default(), description: v.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
        track_count, play_count, creator, special_type: v.get("specialType").and_then(Value::as_i64).unwrap_or(0),
        update_frequency: v.get("updateFrequency").and_then(Value::as_str).unwrap_or("").to_string(),
        owner_id: v.get("userId").and_then(Value::as_i64).or_else(|| v.pointer("/creator/userId").and_then(Value::as_i64)).unwrap_or(0),
        subscribed: v.get("subscribed").and_then(Value::as_bool),
        top_tracks: v.get("tracks").and_then(Value::as_array).map(|rows| rows.iter().take(3).filter_map(|t| {
            let name = t.get("first").and_then(Value::as_str)?.trim();
            if name.is_empty() { return None; }
            let artist = t.get("second").and_then(Value::as_str).unwrap_or("").trim();
            Some(ChartPreview { name: name.to_string(), artist: artist.to_string() })
        }).collect()).unwrap_or_default() }
}

/// Fill missing chart previews/metadata from the plain toplist without overwriting SDK fields.
fn merge_chart_metadata(charts: &mut [PlaylistInfo], rich: Vec<PlaylistInfo>) {
    let mut by_id: std::collections::HashMap<i64, PlaylistInfo> = rich.into_iter().map(|c| (c.id, c)).collect();
    for chart in charts.iter_mut() {
        let Some(extra) = by_id.remove(&chart.id) else { continue };
        if chart.top_tracks.is_empty() { chart.top_tracks = extra.top_tracks; }
        if chart.update_frequency.is_empty() { chart.update_frequency = extra.update_frequency; }
        if chart.description.is_empty() { chart.description = extra.description; }
    }
}



/// Signed-in listeners asking for more than the outer 128 kbps MP3 should try the entitled v1 endpoints first.
fn prefers_entitled_url(cookie: Option<&str>, quality: Quality) -> bool {
    let signed_in = cookie.map(str::trim).map(|c| !c.is_empty()).unwrap_or(false);
    signed_in && quality != Quality::Standard
}

/// Only a complete, unrestricted stream may pre-empt the always-available outer fallback.
fn is_full_stream(a: &ResolvedAudio) -> bool {
    !a.restricted && !a.trial && !a.url.trim().is_empty()
}

fn parse_url_response(body: &Value, item: MediaItem, quality: Quality) -> Option<ResolvedAudio> {
    let d = body.get("data").and_then(Value::as_array)?.first()?;
    let url = d.get("url").and_then(Value::as_str).filter(|s| !s.is_empty())?.to_string();
    let br = d.get("br").and_then(Value::as_u64).unwrap_or(0);
    let code = d.get("code").and_then(Value::as_i64).unwrap_or(200);
    let trial = d.get("freeTrialInfo").map(|v| !v.is_null()).unwrap_or(false);
    let restricted = code != 200 || (trial && br == 0);
    let quality_label = match br { b if b >= 999000 => "Hi-Res / 无损", b if b >= 320000 => "320kbps", b if b >= 192000 => "192kbps", b if b > 0 => "128kbps", _ => quality.as_str() }.to_string();
    Some(ResolvedAudio { item, url, headers: vec![], quality: quality_label, trial, restricted, reason: if trial { Some("当前账号或地区仅可试听片段".into()) } else if restricted { Some(format!("接口返回 code={code}")) } else { None } })
}

// ── Lyric parsing ─────────────────────────────────────────────────────────

/// Parse a YRC line set: lines like "[start,duration](wstart,wdur,0)word..."
fn parse_yrc(text: &str) -> Vec<(u64, Option<u64>, String, Vec<LyricWord>)> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if !line.starts_with('[') { continue; }
        let Some(close) = line.find(']') else { continue; };
        let header = &line[1..close];
        let Some((s, d)) = header.split_once(',') else { continue; };
        let (Ok(start), Ok(dur)) = (s.parse::<u64>(), d.parse::<u64>()) else { continue; };
        let mut words: Vec<LyricWord> = Vec::new();
        let mut plain = String::new();
        let mut rest = &line[close + 1..];
        while let Some(open) = rest.find('(') {
            let prefix = &rest[..open];
            if !prefix.is_empty() { plain.push_str(prefix); if let Some(w) = words.last_mut() { w.text.push_str(prefix); } }
            let Some(end) = rest[open..].find(')') else { break; };
            let meta = &rest[open + 1..open + end];
            rest = &rest[open + end + 1..];
            let next_tag = rest.find('(').unwrap_or(rest.len());
            let word_text = &rest[..next_tag];
            let parts: Vec<&str> = meta.split(',').collect();
            if parts.len() >= 2 {
                if let (Ok(ws), Ok(wd)) = (parts[0].parse::<u64>(), parts[1].parse::<u64>()) {
                    if word_text.is_empty() && words.is_empty() { continue; }
                    words.push(LyricWord { start_ms: ws, end_ms: ws + wd, text: word_text.to_string() });
                    plain.push_str(word_text);
                }
            }
            rest = &rest[next_tag..];
        }
        if !plain.trim().is_empty() { out.push((start, Some(start + dur), plain, words)); }
    }
    out
}

/// Parse the JSON body returned by /song/lyric into Lyrics.
pub fn parse_lyric_body(body: &Value) -> Lyrics {
    let lrc_raw = body.pointer("/lrc/lyric").and_then(Value::as_str).unwrap_or("");
    let tl_raw = body.pointer("/tlyric/lyric").and_then(Value::as_str).unwrap_or("");
    let roma_raw = body.pointer("/romalrc/lyric").and_then(Value::as_str).unwrap_or("");
    let yrc_raw = body.pointer("/yrc/lyric").and_then(Value::as_str).unwrap_or("");
    let mut lines: Vec<LyricLine> = Vec::new();
    let instrumental = body.get("nolyric").and_then(Value::as_bool).unwrap_or(false) || body.get("pureMusic").and_then(Value::as_bool).unwrap_or(false);
    if !yrc_raw.trim().is_empty() {
        for (start, end, text, words) in parse_yrc(yrc_raw) { lines.push(LyricLine { start_ms: start, end_ms: end, text, translation: None, romanization: None, words }); }
    } else if !lrc_raw.trim().is_empty() {
        for (ts, text) in parse_lrc(lrc_raw) { lines.push(LyricLine { start_ms: ts, end_ms: None, text, translation: None, romanization: None, words: vec![] }); }
    }
    let attach = |lines: &mut Vec<LyricLine>, raw: &str, slot: fn(&mut LyricLine) -> &mut Option<String>| {
        if raw.trim().is_empty() { return; }
        let parsed = parse_lrc(raw);
        for (ts, text) in parsed {
            if let Some(l) = lines.iter_mut().find(|l| l.start_ms == ts) { let s = slot(l); if s.is_none() { *s = Some(text); } }
            else if let Some(l) = lines.iter_mut().min_by_key(|l| l.start_ms.abs_diff(ts)) { if l.start_ms.abs_diff(ts) <= 30 { let s = slot(l); if s.is_none() { *s = Some(text); } } }
        }
    };
    attach(&mut lines, tl_raw, |l| &mut l.translation);
    attach(&mut lines, roma_raw, |l| &mut l.romanization);
    if lines.is_empty() && !lrc_raw.trim().is_empty() {
        return Lyrics { synced: false, lines: vec![], raw: Some(lrc_raw.to_string()), provider: Some("netease".into()), instrumental };
    }
    lines.sort_by_key(|l| l.start_ms);
    for i in 0..lines.len() { if lines[i].end_ms.is_none() { lines[i].end_ms = lines.get(i + 1).map(|n| n.start_ms); } }
    Lyrics { synced: lines.iter().any(|l| l.start_ms > 0), lines, raw: if lrc_raw.is_empty() { None } else { Some(lrc_raw.to_string()) }, provider: Some("netease".into()), instrumental }
}

fn parse_comments(body: &Value) -> Vec<Comment> {
    let arr = body.get("comments").or_else(|| body.get("hotComments")).and_then(Value::as_array).cloned().unwrap_or_default();
    arr.iter().map(comment_from_value).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn entitled_quality_is_preferred_only_for_signed_in_higher_tiers() {
        assert!(!prefers_entitled_url(None, Quality::Exhigh));
        assert!(!prefers_entitled_url(Some("   "), Quality::Lossless));
        assert!(!prefers_entitled_url(Some("session=dummy"), Quality::Standard));
        assert!(prefers_entitled_url(Some("session=dummy"), Quality::Higher));
        assert!(prefers_entitled_url(Some("session=dummy"), Quality::Exhigh));
        assert!(prefers_entitled_url(Some("session=dummy"), Quality::Lossless));
        assert!(prefers_entitled_url(Some("session=dummy"), Quality::Hires));
        let base = ResolvedAudio { item: song_to_item(&json!({"id":1,"name":"t"})).unwrap(), url: "https://cdn/song.mp3".into(), headers: vec![], quality: "320kbps".into(), trial: false, restricted: false, reason: None };
        assert!(is_full_stream(&base));
        assert!(!is_full_stream(&ResolvedAudio { trial: true, ..base.clone() }));
        assert!(!is_full_stream(&ResolvedAudio { restricted: true, ..base.clone() }));
        assert!(!is_full_stream(&ResolvedAudio { url: " ".into(), ..base }));
    }

    #[test]
    fn parses_yrc_with_translation_and_romanization() {
        let body = json!({
            "lrc": {"lyric": "[00:01.00]Hello world\n[00:05.00]Second line"},
            "tlyric": {"lyric": "[00:01.00]你好世界\n[00:05.00]第二行"},
            "romalrc": {"lyric": "[00:01.00]Ha lou"},
            "yrc": {"lyric": "[1000,3000](1000,600,0)Hello (1600,900,0)world\n[5000,2500](5000,500,0)Second (5500,1000,0)line"}
        });
        let lyr = parse_lyric_body(&body);
        assert!(lyr.synced);
        assert_eq!(lyr.lines.len(), 2);
        assert_eq!(lyr.lines[0].text, "Hello world");
        assert_eq!(lyr.lines[0].translation.as_deref(), Some("你好世界"));
        assert_eq!(lyr.lines[0].romanization.as_deref(), Some("Ha lou"));
        assert_eq!(lyr.lines[0].words.len(), 2);
        assert_eq!(lyr.lines[0].words[0], LyricWord { start_ms: 1000, end_ms: 1600, text: "Hello ".into() });
        assert_eq!(lyr.lines[0].words[1].end_ms, 2500);
        assert_eq!(lyr.lines[1].end_ms, Some(7500));
    }

    #[test]
    fn normalises_song_and_lyric_fallback() {
        let s = json!({"id": 186016, "name": "晴天", "ar": [{"id": 6452, "name": "周杰伦"}], "al": {"name": "叶惠美", "picUrl": "http://p1.music.126.net/a.jpg"}, "dt": 269000, "fee": 1, "mv": 100});
        let item = song_to_item(&s).unwrap();
        assert_eq!(item.id, "ne:186016");
        assert_eq!(item.source, Source::Netease);
        assert_eq!(item.subtitle, "周杰伦");
        assert_eq!(item.cover_url.as_deref(), Some("https://p1.music.126.net/a.jpg?param=500y500"));
        assert!(item.badges.contains(&"VIP".to_string()));
        let lyr = parse_lyric_body(&json!({"lrc": {"lyric": "[00:02.00]line"}}));
        assert_eq!(lyr.lines[0].start_ms, 2000);
        assert!(lyr.lines[0].words.is_empty());
    }

    #[test]
    fn chart_previews_keep_only_supplied_tracks_and_merge_without_overwriting_sdk_fields() {
        let rich = playlist_to_info(&json!({"id":19723756,"name":"飙升榜","updateFrequency":"刚刚更新","description":"每日更新","tracks":[{"first":"落单恋人","second":"冰城之子Moyu"},{"first":"葡萄成熟时","second":"陈奕迅"},{"first":"现在 你才不幸福","second":"张方钊/KenRobb"},{"first":"第四首","second":"不应出现"}]}));
        assert_eq!(rich.top_tracks.len(), 3);
        assert_eq!(rich.top_tracks[0], ChartPreview { name: "落单恋人".into(), artist: "冰城之子Moyu".into() });
        assert_eq!(rich.top_tracks[2].name, "现在 你才不幸福");
        // Missing or malformed rows are skipped, never invented; charts with no previews stay valid.
        let empty = playlist_to_info(&json!({"id":3778678,"name":"热歌榜","tracks":[]}));
        assert!(empty.top_tracks.is_empty());
        let malformed = playlist_to_info(&json!({"id":100,"name":"其他榜","tracks":[{"first":"","second":"空"},{"second":"无标题"},{"first":"有效","second":"歌手"}]}));
        assert_eq!(malformed.top_tracks, vec![ChartPreview { name: "有效".into(), artist: "歌手".into() }]);
        let mut charts = vec![
            PlaylistInfo { id: 19723756, name: "飙升榜".into(), cover_url: "sdk-cover".into(), description: String::new(), special_type: 0, track_count: 100, play_count: 0, creator: "sdk".into(), update_frequency: String::new(), owner_id: 0, subscribed: None, top_tracks: vec![] },
            PlaylistInfo { id: 99, name: "无预览榜".into(), cover_url: String::new(), description: "原描述".into(), special_type: 0, track_count: 10, play_count: 0, creator: String::new(), update_frequency: "原有更新".into(), owner_id: 0, subscribed: None, top_tracks: vec![ChartPreview { name: "原有预览".into(), artist: "原歌手".into() }] },
        ];
        merge_chart_metadata(&mut charts, vec![rich, empty, malformed, playlist_to_info(&json!({"id":99,"name":"覆盖尝试","description":"新描述","updateFrequency":"新更新","tracks":[{"first":"不应替换已有预览"}]}))]);
        assert_eq!(charts[0].top_tracks.len(), 3); assert_eq!(charts[0].update_frequency, "刚刚更新"); assert_eq!(charts[0].description, "每日更新");
        assert_eq!(charts[0].cover_url, "sdk-cover"); assert_eq!(charts[0].creator, "sdk");
        assert_eq!(charts[1].top_tracks, vec![ChartPreview { name: "原有预览".into(), artist: "原歌手".into() }]); assert_eq!(charts[1].description, "原描述"); assert_eq!(charts[1].update_frequency, "原有更新");
    }

    #[test]
    fn playlist_info_preserves_real_ownership_not_just_special_type() {
        let owned = playlist_to_info(&json!({"id":41,"name":"自己整理","specialType":0,"trackCount":12,"creator":{"nickname":"me","userId":7},"userId":7,"coverImgUrl":"https://p1.music.126.net/a.jpg"}));
        assert_eq!(owned.owner_id, 7);
        assert_eq!(owned.special_type, 0);
        assert_eq!(owned.subscribed, None);
        let collected = playlist_to_info(&json!({"id":42,"name":"收藏","specialType":0,"subscribed":true,"creator":{"nickname":"other","userId":77},"userId":77}));
        assert_eq!(collected.owner_id, 77);
        assert_eq!(collected.subscribed, Some(true));
        let liked = playlist_to_info(&json!({"id":43,"name":"喜欢的音乐","specialType":5,"creator":{"userId":7}}));
        assert_eq!(liked.special_type, 5);
        assert_eq!(liked.owner_id, 7);
    }

    #[test]
    fn comment_pages_keep_pinned_hot_rows_separate_and_normalize_optional_fields() {
        let body = json!({
            "code": 200, "total": 312727u64, "more": true, "moreHot": false,
            "hotComments": [{"commentId": 5476096664u64, "content": "pinned", "time": 1638897393811u64, "likedCount": 444332, "ipLocation": {"location": ""}}],
            "comments": [{"commentId": 9727299946u64, "content": "reply", "time": 1797951494709u64, "likedCount": 0, "ipLocation": {"location": "新疆"}, "replyCount": 4, "beReplied": [{"content": "earlier", "user": {"nickname": "景城无烟"}}], "user": {"nickname": "始旷", "location": "旧字段"}}]
        });
        let page = parse_comment_page(&body);
        assert_eq!(page.hot.len(), 1);
        assert_eq!(page.comments.len(), 1);
        assert_eq!(page.hot[0].id, "5476096664");
        assert_eq!(page.comments[0].id, "9727299946");
        assert!(page.hot.iter().all(|h| h.id != page.comments[0].id));
        let c = &page.comments[0];
        assert_eq!((c.location.as_str(), c.replied_count), ("新疆", 4));
        assert_eq!(c.replied_user.as_deref(), Some("景城无烟"));
        assert_eq!(c.be_replied.as_deref(), Some("earlier"));
        assert_eq!(page.total, 312727);
        assert!(page.more && !page.more_hot);
        // Follow-up pages omit pinned hot comments and may be empty at the end.
        let tail = parse_comment_page(&json!({"code": 200, "comments": [], "total": 312727u64, "more": false}));
        assert!(tail.hot.is_empty() && tail.comments.is_empty() && !tail.more);
        // Sparse records must not panic or invent location/reply metadata.
        let sparse = comment_from_value(&json!({"commentId": "fallback-id", "user": {"location": "上海"}}));
        assert_eq!(sparse.id, "fallback-id");
        assert_eq!(sparse.location, "上海");
        assert_eq!((sparse.replied_count, sparse.time_ms), (0, 0));
    }
}

#[cfg(test)]
mod login_session_tests {
    use super::*;

    #[test]
    fn merge_cookie_replaces_and_clears_entries() {
        let merged = NeteaseClient::merge_cookie(Some("MUSIC_U=old; __csrf=abc; NMTID=1"), "__csrf=new; MUSIC_U=newu; MUSIC_A=deleted; Path=/");
        assert!(merged.contains("MUSIC_U=newu"));
        assert!(merged.contains("__csrf=new"));
        assert!(!merged.contains("old"));
        assert!(!merged.contains("Path=/"));
        // An empty value removes the stale entry (server-side logout).
        let cleared = NeteaseClient::merge_cookie(Some("MUSIC_U=abc; __csrf=x"), "MUSIC_U=; __csrf=y");
        assert!(!cleared.contains("MUSIC_U="));
        assert!(cleared.contains("__csrf=y"));
    }
}
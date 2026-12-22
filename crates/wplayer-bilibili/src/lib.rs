//! Bilibili provider for WPlayer.
//!
//! Pure-HTTP client (reqwest + rustls) with WBI signing, DASH playback info,
//! danmaku (protobuf decoded by hand), subtitles and a loopback media proxy
//! that attaches Referer/UA/Cookie and streams Range requests to the WebView.

pub mod wbi;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use futures_util::StreamExt;
use reqwest::cookie::Jar;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wplayer_core::lyrics::{LyricLine, Lyrics};
use wplayer_core::{Artist, MediaItem, MediaKind, Result, Source, WPlayerError};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const REFERER: &str = "https://www.bilibili.com/";

fn now_secs() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }
fn http_err(e: reqwest::Error) -> WPlayerError { WPlayerError::Network(e.to_string()) }
fn api_err(code: i64, msg: &str) -> WPlayerError {
    match code {
        -101 | -111 => WPlayerError::AuthRequired(format!("Bilibili 登录状态无效 ({code}): {msg}")),
        -412 | -352 => WPlayerError::Provider(format!("Bilibili 风控限制 ({code}): {msg}")),
        _ => WPlayerError::Provider(format!("Bilibili API 错误 ({code}): {msg}")),
    }
}

/// Public Bilibili client with cookie jar.
#[derive(Clone)]
pub struct BilibiliClient {
    http: Client,
    jar: Arc<Jar>,
    wbi: Arc<Mutex<Option<(String, u64)>>>,
    cookies: Arc<Mutex<HashMap<String, String>>>,
}

impl BilibiliClient {
    pub fn new() -> Self {
        let jar = Arc::new(Jar::default());
        let http = Client::builder()
            .cookie_provider(jar.clone())
            .user_agent(UA)
            .timeout(Duration::from_secs(20))
            .build().expect("http client");
        Self { http, jar, wbi: Arc::new(Mutex::new(None)), cookies: Arc::new(Mutex::new(HashMap::new())) }
    }
    /// Build a raw Cookie header from the stored cookie map (values kept as originally encoded).
    pub fn cookie_header_value(&self) -> String {
        let map = self.cookies.lock().unwrap();
        let mut pairs: Vec<(String, String)> = map.iter().filter(|(k, v)| !v.is_empty() && k.as_str() != "DedeUserID__ckMd5").map(|(k, v)| (k.clone(), v.clone())).collect();
        pairs.sort_by(|a, b| a.0.cmp(&b.0));
        pairs.into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ")
    }
    fn with_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let h = self.cookie_header_value();
        if h.is_empty() { req } else { req.header("Cookie", h) }
    }
    /// Import a Cookie header string ("SESSDATA=...; bili_jct=...") into the jar.
    pub fn set_cookie(&self, cookie: &str) {
        for part in cookie.split(';') {
            let kv = part.trim(); if kv.is_empty() { continue; }
            let url = if kv.starts_with("buvid3=") || kv.starts_with("b_nut=") { "https://www.bilibili.com/" } else { "https://api.bilibili.com/" };
            if let Ok(u) = url.parse() { self.jar.add_cookie_str(&format!("{kv}; Domain=.bilibili.com; Path=/"), &u); }
            if let Some((k, v)) = kv.split_once('=') { if v.is_empty() { self.cookies.lock().unwrap().remove(k.trim()); } else { self.cookies.lock().unwrap().insert(k.trim().to_string(), v.to_string()); } }
        }
        *self.wbi.lock().unwrap() = None;
    }
    /// Export the current cookie map as a single header string (for persistence by the host).
    pub fn cookie_string(&self) -> String { self.cookie_header_value() }

    async fn get_json(&self, url: &str) -> Result<Value> {
        let resp = self.with_auth(self.http.get(url).header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).send().await.map_err(http_err)?;
        let text = resp.text().await.map_err(http_err)?;
        serde_json::from_str(&text).map_err(|_| WPlayerError::Provider(format!("Bilibili 返回了非 JSON 响应: {}", text.chars().take(80).collect::<String>())))
    }

    async fn wbi_key(&self) -> Result<String> {
        if let Some((k, ts)) = self.wbi.lock().unwrap().clone() { if now_secs() - ts < 3600 { return Ok(k); } }
        let nav = self.get_json("https://api.bilibili.com/x/web-interface/nav").await?;
        let (img, sub) = wbi::keys_from_nav(&nav).ok_or_else(|| WPlayerError::Provider("nav 响应缺少 wbi_img".into()))?;
        let key = wbi::mixin_key(&img, &sub);
        *self.wbi.lock().unwrap() = Some((key.clone(), now_secs()));
        Ok(key)
    }

    async fn get_signed(&self, base: &str, params: &[(&str, String)]) -> Result<Value> {
        let mixin = self.wbi_key().await?;
        let q = wbi::sign_params(&mixin, params, now_secs());
        self.get_json(&format!("{base}?{q}")).await
    }

    /// Current login state (may be unauthenticated).
    pub async fn nav(&self) -> Result<NavInfo> {
        let v = self.get_json("https://api.bilibili.com/x/web-interface/nav").await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Ok(NavInfo { logged_in: false, uname: String::new(), mid: 0, face: String::new(), level: 0 }); }
        Ok(NavInfo { logged_in: v.pointer("/data/isLogin").and_then(Value::as_bool).unwrap_or(false), uname: v.pointer("/data/uname").and_then(Value::as_str).unwrap_or("").to_string(), mid: v.pointer("/data/mid").and_then(Value::as_i64).unwrap_or(0), face: v.pointer("/data/face").and_then(Value::as_str).unwrap_or("").to_string(), level: v.pointer("/data/level_info/current_level").and_then(Value::as_i64).unwrap_or(0) as i32 })
    }

    // ── QR login ──────────────────────────────────────────────────────
    /// Store cookies from a response's Set-Cookie headers (only the name=value pair).
    fn absorb_set_cookies(&self, headers: &reqwest::header::HeaderMap) {
        for sc in headers.get_all(reqwest::header::SET_COOKIE).iter() {
            if let Ok(text) = sc.to_str() {
                if let Some(kv) = text.split(';').next() { if let Some((k, v)) = kv.split_once('=') { if !k.trim().is_empty() && !v.is_empty() { self.cookies.lock().unwrap().insert(k.trim().to_string(), v.to_string()); } } }
            }
        }
    }
    /// Fetch bilibili's browser fingerprint (buvid3/buvid4) and remember it for the QR session.
    async fn prime_buvid(&self) {
        if let Ok(resp) = self.http.get("https://api.bilibili.com/x/frontend/finger/spi").header("Referer", REFERER).header("Origin", "https://www.bilibili.com").send().await {
            let headers = resp.headers().clone();
            self.absorb_set_cookies(&headers);
            if let Ok(v) = resp.json::<Value>().await {
                let mut map = self.cookies.lock().unwrap();
                if let Some(b3) = v.pointer("/data/b_3").and_then(Value::as_str).filter(|s| !s.is_empty()) { map.entry("buvid3".into()).or_insert_with(|| b3.to_string()); }
                if let Some(b4) = v.pointer("/data/b_4").and_then(Value::as_str).filter(|s| !s.is_empty()) { map.entry("buvid4".into()).or_insert_with(|| b4.to_string()); }
            }
        }
    }
    /// Generate a login QR code; render the url as a QR in the UI.
    pub async fn qr_generate(&self) -> Result<QrLogin> {
        self.prime_buvid().await;
        let resp = self.with_auth(self.http.get("https://passport.bilibili.com/x/passport-login/web/qrcode/generate").header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).send().await.map_err(http_err)?;
        self.absorb_set_cookies(resp.headers());
        let text = resp.text().await.map_err(http_err)?;
        let v: Value = serde_json::from_str(&text).map_err(|_| WPlayerError::Provider(format!("生成登录二维码返回非 JSON: {}", text.chars().take(120).collect::<String>())))?;
        if v.get("code").and_then(Value::as_i64) != Some(0) { return Err(WPlayerError::Provider(format!("生成登录二维码失败: {v}"))); }
        let key = v.pointer("/data/qrcode_key").and_then(Value::as_str).unwrap_or("").to_string();
        let url = v.pointer("/data/url").and_then(Value::as_str).unwrap_or("").to_string();
        if key.is_empty() || url.is_empty() { return Err(WPlayerError::Provider("登录二维码数据为空".into())); }
        Ok(QrLogin { url, key })
    }
    /// Poll QR login; on success every cookie from the poll response headers and refresh URL is stored.
    pub async fn qr_poll(&self, key: &str) -> Result<QrPoll> {
        let resp = self.with_auth(self.http.get(format!("https://passport.bilibili.com/x/passport-login/web/qrcode/poll?qrcode_key={}", urlencoding::encode(key)))
            .header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).send().await.map_err(http_err)?;
        let headers = resp.headers().clone();
        let text = resp.text().await.map_err(http_err)?;
        let v: Value = serde_json::from_str(&text).map_err(|_| WPlayerError::Provider(format!("登录状态返回非 JSON: {}", text.chars().take(120).collect::<String>())))?;
        let code = v.pointer("/data/code").and_then(Value::as_i64).unwrap_or(-1);
        let message = v.pointer("/data/message").and_then(Value::as_str).unwrap_or("").to_string();
        if code != 0 { return Ok(QrPoll { code, message, logged_in: false }); }
        self.absorb_set_cookies(&headers);
        if let Some(u) = v.pointer("/data/url").and_then(Value::as_str) {
            if let Some(q) = u.split('?').nth(1) {
                let mut map = self.cookies.lock().unwrap();
                for kv in q.split('&') {
                    if let Some((k, val)) = kv.split_once('=') {
                        if matches!(k, "DedeUserID" | "SESSDATA" | "bili_jct" | "DedeUserID__ckMd5" | "sid") && !val.is_empty() { map.insert(k.to_string(), val.to_string()); }
                    }
                }
            }
        }
        self.prime_buvid().await;
        *self.wbi.lock().unwrap() = None;
        let mut logged_in = false;
        for attempt in 0..4 {
            if let Ok(info) = self.nav().await { if info.logged_in { logged_in = true; break; } }
            if attempt < 3 { tokio::time::sleep(Duration::from_millis(350)).await; }
        }
        Ok(QrPoll { code, message: if logged_in { message } else { "已确认登录，但会话未生效，请重试".into() }, logged_in })
    }
    /// Logout locally (drop cookies and WBI cache).
    pub fn logout(&self) { *self.wbi.lock().unwrap() = None; self.cookies.lock().unwrap().clear(); for kv in ["SESSDATA", "bili_jct", "DedeUserID", "DedeUserID__ckMd5"] { let _ = self.jar.add_cookie_str(&format!("{kv}=; Max-Age=0; Path=/; Domain=.bilibili.com"), &"https://api.bilibili.com/".parse().unwrap()); } }

    // ── Discovery ─────────────────────────────────────────────────────
    /// Popular videos (hot feed).
    pub async fn popular(&self, limit: u32) -> Result<Vec<MediaItem>> {
        let v = self.get_json(&format!("https://api.bilibili.com/x/web-interface/popular?ps={limit}&pn=1")).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(v.pointer("/data/list").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(video_to_item).collect())
    }
    /// Ranking list. Falls back to the popular feed if the ranking endpoint is risk-controlled (-352).
    pub async fn ranking(&self, limit: u32) -> Result<Vec<MediaItem>> {
        if let Ok(v) = self.get_json("https://api.bilibili.com/x/web-interface/ranking/v2?rid=0&type=all").await {
            if v.get("code").and_then(Value::as_i64) == Some(0) {
                let mut items: Vec<MediaItem> = v.pointer("/data/list").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(video_to_item).collect();
                items.truncate(limit as usize);
                if !items.is_empty() { return Ok(items); }
            }
        }
        let mut items = self.popular(limit.max(20)).await?;
        for (i, it) in items.iter_mut().enumerate() { it.badges.push(format!("热门 #{}", i + 1)); }
        items.truncate(limit as usize);
        Ok(items)
    }
    /// WBI-signed video search, with unsigned fallback.
    pub async fn search(&self, keyword: &str, limit: u32, page: u32) -> Result<Vec<MediaItem>> { self.search_filtered(keyword, limit, page, None, None).await }
    /// Video search with optional ordering (totalrank/click/pubdate/dm/stow) and duration bucket (1:<10min 2:10-30 3:30-60 4:>60).
    pub async fn search_filtered(&self, keyword: &str, limit: u32, page: u32, order: Option<&str>, duration: Option<u32>) -> Result<Vec<MediaItem>> {
        let mut params: Vec<(&str, String)> = vec![("search_type", "video".into()), ("keyword", keyword.into()), ("page", page.to_string()), ("page_size", limit.to_string())];
        if let Some(o) = order { if !o.is_empty() { params.push(("order", o.into())); } }
        if let Some(d) = duration { if d > 0 { params.push(("duration", d.to_string())); } }
        let v = self.get_signed("https://api.bilibili.com/x/web-interface/wbi/search/type", &params).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        let mut extra = String::new();
        if let Some(o) = order { if !o.is_empty() { extra.push_str(&format!("&order={o}")); } }
        if let Some(d) = duration { if d > 0 { extra.push_str(&format!("&duration={d}")); } }
        if code != 0 {
            let v2 = self.get_json(&format!("https://api.bilibili.com/x/web-interface/search/type?search_type=video&keyword={}&page={page}{extra}", urlencoding::encode(keyword))).await?;
            let c2 = v2.get("code").and_then(Value::as_i64).unwrap_or(-1);
            if c2 != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
            return Ok(v2.pointer("/data/result").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(search_result_to_item).collect());
        }
        Ok(v.pointer("/data/result").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(search_result_to_item).collect())
    }
    /// Follow (act=1) or unfollow (act=2) a user.
    pub async fn follow_user(&self, mid: i64, follow: bool) -> Result<()> {
        let csrf = self.cookies.lock().unwrap().get("bili_jct").cloned().unwrap_or_default();
        if csrf.is_empty() { return Err(WPlayerError::AuthRequired("需要登录哔哩哔哩账号".into())); }
        let form = [("fid", mid.to_string()), ("act", if follow { "1".into() } else { "2".into() }), ("re_src", "11".into()), ("csrf", csrf)];
        let resp = self.with_auth(self.http.post("https://api.bilibili.com/x/relation/modify").header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).form(&form).send().await.map_err(http_err)?;
        let v: Value = resp.json().await.map_err(http_err)?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(())
    }
    /// Give coins to a video. `multiply` is 1 or 2; `also_like` also likes the video.
    pub async fn coin_video(&self, aid: i64, multiply: u32, also_like: bool) -> Result<()> {
        let csrf = self.cookies.lock().unwrap().get("bili_jct").cloned().unwrap_or_default();
        if csrf.is_empty() { return Err(WPlayerError::AuthRequired("需要登录哔哩哔哩账号后才能投币".into())); }
        let form = [("aid", aid.to_string()), ("multiply", multiply.clamp(1, 2).to_string()), ("select_like", if also_like { "1".into() } else { "0".into() }), ("csrf", csrf)];
        let resp = self.with_auth(self.http.post("https://api.bilibili.com/x/web-interface/coin/add").header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).form(&form).send().await.map_err(http_err)?;
        let v: Value = resp.json().await.map_err(http_err)?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(())
    }
    /// A user's submitted videos (space archive list).
    pub async fn user_videos(&self, mid: i64, page: u32) -> Result<Vec<MediaItem>> {
        // Since 2023 the unsigned /x/space/arc/search endpoint is risk-controlled (-799); the web UI calls the WBI-signed /x/space/wbi/arc/search.
        let params: Vec<(&str, String)> = vec![("mid", mid.to_string()), ("pn", page.to_string()), ("ps", "24".into()), ("order", "pubdate".into()), ("tid", "0".into()), ("platform", "web".into()), ("web_location", "1550101".into()), ("order_avoided", "true".into()), ("dm_img_list", "[]".into()), ("dm_img_str", "V2ViR0wgMS4wIChPcGVuR0wgRVMgMi4wIENocm9taXVtKQ".into()), ("dm_img_inter", "{\"ds\":[],\"wh\":[0,0,0],\"of\":[0,0,0]}".into())];
        let v = match self.get_signed("https://api.bilibili.com/x/space/wbi/arc/search", &params).await { Ok(v) => v, Err(_) => self.get_json(&format!("https://api.bilibili.com/x/space/arc/search?mid={mid}&pn={page}&ps=24&order=pubdate")).await? };
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let list = v.pointer("/data/list/vlist").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut out = Vec::new();
        for x in list {
            let bvid = x.get("bvid").and_then(Value::as_str).unwrap_or("").to_string();
            if bvid.is_empty() { continue; }
            let title = clean_title(x.get("title").and_then(Value::as_str).unwrap_or(""));
            let author = x.get("author").and_then(Value::as_str).unwrap_or("").to_string();
            let pic = x.get("pic").and_then(Value::as_str).unwrap_or("");
            let cover = if let Some(rest) = pic.strip_prefix("//") { format!("https://{rest}") } else { pic.replace("http://", "https://") };
            let duration = x.get("length").and_then(Value::as_str).map(parse_hms).unwrap_or(0);
            let mut badges = vec!["B站".to_string()];
            if let Some(pc) = x.get("play").and_then(Value::as_u64) { badges.push(format_views(pc)); }
            out.push(MediaItem { id: format!("bili:{bvid}"), source: Source::Bilibili, kind: MediaKind::Video, title, subtitle: author.clone(), artists: vec![Artist { name: author, id: Some(mid.to_string()) }], album: None, cover_url: if cover.is_empty() { None } else { Some(cover) }, duration_ms: duration, badges, native_id: Some(bvid.clone()), cid: None, web_url: Some(format!("https://www.bilibili.com/video/{bvid}")), local_path: None });
        }
        Ok(out)
    }

    /// Video details including pages (parts).
    pub async fn view(&self, bvid: &str) -> Result<VideoDetail> {
        let v = self.get_json(&format!("https://api.bilibili.com/x/web-interface/view?bvid={}", urlencoding::encode(bvid))).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let d = v.get("data").cloned().unwrap_or(Value::Null);
        let pages: Vec<PageInfo> = d.get("pages").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(|p| PageInfo { cid: p.get("cid").and_then(Value::as_i64).unwrap_or(0), page: p.get("page").and_then(Value::as_u64).unwrap_or(1) as u32, title: p.get("part").and_then(Value::as_str).unwrap_or("").to_string(), duration_ms: p.get("duration").and_then(Value::as_u64).unwrap_or(0) * 1000 }).collect();
        let mut item = video_to_item(&d).ok_or_else(|| WPlayerError::Provider("view 响应缺少必要字段".into()))?;
        if let Some(first) = pages.first() { item.cid = Some(first.cid); item.duration_ms = first.duration_ms; }
        Ok(VideoDetail { item, aid: d.get("aid").and_then(Value::as_i64).unwrap_or(0), desc: d.get("desc").and_then(Value::as_str).unwrap_or("").to_string(), pages })
    }
    /// Playback info. Tries DASH (fnval=4048) first, then progressive durl.
    pub async fn playurl(&self, bvid: &str, cid: i64, qn: u32) -> Result<PlayInfo> {
        let url = format!("https://api.bilibili.com/x/player/playurl?bvid={}&cid={cid}&qn={qn}&fnval=4048&fnver=0&fourk=1&try_look=1", urlencoding::encode(bvid));
        let v = self.get_json(&url).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let d = v.get("data").cloned().unwrap_or(Value::Null);
        let quality = d.get("quality").and_then(Value::as_u64).unwrap_or(0) as u32;
        let accept_quality: Vec<u32> = d.get("accept_quality").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_u64).map(|q| q as u32).collect();
        let accept_desc: Vec<String> = d.get("accept_description").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_string).collect();
        let mut videos = Vec::new(); let mut audios = Vec::new(); let mut progressive = Vec::new();
        if let Some(dash) = d.get("dash") {
            for s in dash.get("video").and_then(Value::as_array).cloned().unwrap_or_default() {
                let base = s.get("baseUrl").or_else(|| s.get("base_url")).and_then(Value::as_str).unwrap_or("").to_string();
                if base.is_empty() { continue; }
                let backups: Vec<String> = s.get("backupUrl").or_else(|| s.get("backup_url")).and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_string).collect();
                videos.push(StreamInfo { url: base, backup_urls: backups, codecs: s.get("codecs").and_then(Value::as_str).unwrap_or("").to_string(), codecid: s.get("codecid").and_then(Value::as_u64).unwrap_or(7) as u32, mime_type: s.get("mimeType").or_else(|| s.get("mime_type")).and_then(Value::as_str).unwrap_or("video/mp4").to_string(), width: s.get("width").and_then(Value::as_u64).unwrap_or(0) as u32, height: s.get("height").and_then(Value::as_u64).unwrap_or(0) as u32, bandwidth: s.get("bandwidth").and_then(Value::as_u64).unwrap_or(0), id: s.get("id").and_then(Value::as_u64).unwrap_or(0) as u32, frame_rate: s.get("frameRate").or_else(|| s.get("frame_rate")).and_then(Value::as_str).unwrap_or("").to_string() });
            }
            for s in dash.get("audio").and_then(Value::as_array).cloned().unwrap_or_default() {
                let base = s.get("baseUrl").or_else(|| s.get("base_url")).and_then(Value::as_str).unwrap_or("").to_string();
                if base.is_empty() { continue; }
                let backups: Vec<String> = s.get("backupUrl").or_else(|| s.get("backup_url")).and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_string).collect();
                audios.push(StreamInfo { url: base, backup_urls: backups, codecs: s.get("codecs").and_then(Value::as_str).unwrap_or("").to_string(), codecid: s.get("codecid").and_then(Value::as_u64).unwrap_or(0) as u32, mime_type: s.get("mimeType").or_else(|| s.get("mime_type")).and_then(Value::as_str).unwrap_or("audio/mp4").to_string(), width: 0, height: 0, bandwidth: s.get("bandwidth").and_then(Value::as_u64).unwrap_or(0), id: s.get("id").and_then(Value::as_u64).unwrap_or(0) as u32, frame_rate: String::new() });
            }
        }
        for s in d.get("durl").and_then(Value::as_array).cloned().unwrap_or_default() {
            let base = s.get("url").and_then(Value::as_str).unwrap_or("").to_string();
            if base.is_empty() { continue; }
            let backups: Vec<String> = s.get("backup_url").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_string).collect();
            progressive.push(StreamInfo { url: base, backup_urls: backups, codecs: "progressive".into(), codecid: 0, mime_type: "video/mp4".into(), width: 0, height: 0, bandwidth: 0, id: qn, frame_rate: String::new() });
        }
        Ok(PlayInfo { quality, accept_quality, accept_desc, videos, audios, progressive })
    }

    /// Full list of qualities the current session may request through DASH, with a playback-availability probe.
    pub async fn qualities_full(&self, bvid: &str, cid: i64, preferred_qn: u32) -> Result<Vec<QualityOption>> {
        let probe_qn = preferred_qn.max(80);
        let base = self.playurl(bvid, cid, probe_qn).await?;
        let mut out: Vec<QualityOption> = Vec::new();
        let mut advertised: Vec<(u32, String)> = base.accept_quality.iter().zip(base.accept_desc.iter().cloned()).map(|(q, d)| (*q, d)).collect();
        if advertised.is_empty() { advertised = vec![(80, "高清 1080P".into()), (64, "高清 720P".into()), (32, "清晰 480P".into()), (16, "流畅 360P".into())]; }
        advertised.sort_by(|a, b| b.0.cmp(&a.0));
        for (qn, label) in advertised {
            // Trust the advertised list: if playurl returned a DASH video for the highest probe, lower qualities are generally fetchable too; verify lazily on selection.
            let has = base.videos.iter().any(|v| v.id == qn) || base.quality == qn;
            if has || qn <= base.quality || base.videos.iter().any(|v| v.id >= qn) { out.push(QualityOption { qn, label, size_mb: String::new(), mime: "video/mp4".into() }); }
        }
        if out.is_empty() { out = self.progressive_qualities(bvid, cid, preferred_qn).await?; }
        Ok(out)
    }
    /// Resolve the highest playable quality not above `cap_qn` (0 = no cap).
    pub async fn playurl_capped(&self, bvid: &str, cid: i64, preferred_qn: u32, cap_qn: u32) -> Result<PlayInfo> {
        let mut qn = preferred_qn.max(16);
        if cap_qn > 0 && qn > cap_qn { qn = cap_qn; }
        let mut info = self.playurl(bvid, cid, qn).await?;
        if cap_qn > 0 && info.quality > cap_qn {
            // Server ignored the cap (e.g. returned 1080P+): re-request at the cap.
            info = self.playurl(bvid, cid, cap_qn).await?;
            if info.quality > cap_qn {
                // Filter DASH streams above the cap; if none remain fall back to progressive.
                info.videos.retain(|v| v.id <= cap_qn);
                if info.videos.is_empty() { let p = self.playurl_progressive(bvid, cid, cap_qn.min(64)).await?; info.progressive = p.progressive; info.quality = p.quality; }
            }
        }
        Ok(info)
    }
    /// Progressive (muxed MP4) playback info via fnval=1 — suitable for a plain HTML5 video element.
    pub async fn playurl_progressive(&self, bvid: &str, cid: i64, qn: u32) -> Result<PlayInfo> {
        let url = format!("https://api.bilibili.com/x/player/playurl?bvid={}&cid={cid}&qn={qn}&fnval=1&fnver=0&platform=html5&high_quality=1", urlencoding::encode(bvid));
        let v = self.get_json(&url).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let d = v.get("data").cloned().unwrap_or(Value::Null);
        let quality = d.get("quality").and_then(Value::as_u64).unwrap_or(0) as u32;
        let accept_quality: Vec<u32> = d.get("accept_quality").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_u64).map(|q| q as u32).collect();
        let accept_desc: Vec<String> = d.get("accept_description").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_string).collect();
        let mut progressive = Vec::new();
        for s in d.get("durl").and_then(Value::as_array).cloned().unwrap_or_default() {
            let base = s.get("url").and_then(Value::as_str).unwrap_or("").to_string();
            if base.is_empty() { continue; }
            let backups: Vec<String> = s.get("backup_url").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_string).collect();
            let size_mb = s.get("size").and_then(Value::as_u64).map(|n| n as f64 / 1048576.0).unwrap_or(0.0);
            let fmt = if base.contains("mcdn") || base.contains(".mp4") { "mp4" } else { "mp4" };
            progressive.push(StreamInfo { url: base, backup_urls: backups, codecs: format!("{fmt} · {size_mb:.1} MB"), codecid: 0, mime_type: "video/mp4".into(), width: 0, height: 0, bandwidth: 0, id: s.get("id").and_then(Value::as_u64).unwrap_or(qn as u64) as u32, frame_rate: String::new() });
        }
        Ok(PlayInfo { quality, accept_quality, accept_desc, videos: vec![], audios: vec![], progressive })
    }

    /// Probe which progressive (muxed MP4) qualities are actually available for the current session.
    /// Uses the quality list returned by the API (accept_quality / accept_description) and verifies each.
    pub async fn progressive_qualities(&self, bvid: &str, cid: i64, preferred_qn: u32) -> Result<Vec<QualityOption>> {
        // First request to learn the advertised qualities.
        let base = self.playurl_progressive(bvid, cid, preferred_qn).await?;
        let mut advertised: Vec<(u32, String)> = base.accept_quality.iter().zip(base.accept_desc.iter().cloned()).map(|(q, d)| (*q, d)).collect();
        if advertised.is_empty() { advertised = vec![(64, "高清 720P".into()), (16, "流畅 360P".into())]; }
        // Only request the top and bottom advertised qualities to keep latency low.
        advertised.sort_by(|a, b| b.0.cmp(&a.0));
        let mut picks: Vec<(u32, String)> = Vec::new();
        if let Some(top) = advertised.first() { picks.push(top.clone()); }
        if let Some(low) = advertised.last() { if advertised.len() > 1 && low.0 != picks[0].0 { picks.push(low.clone()); } }
        // Also include the preferred quality if it is advertised but not top/bottom.
        if !picks.iter().any(|(q, _)| *q == preferred_qn) { if let Some(p) = advertised.iter().find(|(q, _)| *q == preferred_qn) { picks.push(p.clone()); } }
        fn option_from(info: &PlayInfo, requested: u32, label: &str) -> Option<QualityOption> {
            let first = info.progressive.first()?;
            if first.url.is_empty() { return None; }
            let id = if info.quality != 0 { info.quality } else { requested };
            let real_label = info.accept_quality.iter().zip(info.accept_desc.iter()).find(|(q, _)| **q == id).map(|(_, d)| d.clone()).unwrap_or_else(|| label.to_string());
            Some(QualityOption { qn: id, label: real_label, size_mb: first.codecs.clone(), mime: first.mime_type.clone() })
        }
        let mut out: Vec<QualityOption> = Vec::new();
        if let Some(o) = option_from(&base, preferred_qn, "") { out.push(o); }
        for (qn, label) in picks {
            if out.iter().any(|o| o.qn == qn) { continue; }
            if let Ok(info) = self.playurl_progressive(bvid, cid, qn).await { if let Some(o) = option_from(&info, qn, &label) { if !out.iter().any(|x| x.qn == o.qn) { out.push(o); } } }
        }
        out.sort_by(|a, b| b.qn.cmp(&a.qn));
        Ok(out)
    }

    /// Related videos for a bvid.
    pub async fn related(&self, bvid: &str) -> Result<Vec<MediaItem>> {
        let v = self.get_json(&format!("https://api.bilibili.com/x/web-interface/archive/related?bvid={}", urlencoding::encode(bvid))).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(v.get("data").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(video_to_item).collect())
    }
    /// Tags of a video (strings).
    pub async fn tags(&self, bvid: &str) -> Result<Vec<String>> {
        let v = self.get_json(&format!("https://api.bilibili.com/x/tag/archive/tags?bvid={}", urlencoding::encode(bvid))).await?;
        Ok(v.get("data").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(|t| t.get("tag_name").and_then(Value::as_str).map(str::to_string)).collect())
    }
    /// Video comments (main reply list). mode: 3 = hot, 2 = time. next = cursor for pagination (0 first page).
    pub async fn comments(&self, aid: i64, mode: u32, next: u32) -> Result<CommentPage> {
        let url = format!("https://api.bilibili.com/x/v2/reply/main?type=1&oid={aid}&mode={mode}&next={next}&ps=20&plat=1&web_location=1315875");
        let v = self.get_json(&url).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(parse_comment_page(&v))
    }
    /// Replies to one comment (楼中楼).
    pub async fn replies(&self, aid: i64, root: i64, next: u32) -> Result<CommentPage> {
        let url = format!("https://api.bilibili.com/x/v2/reply/reply?type=1&oid={aid}&root={root}&ps=20&pn={}&web_location=333.788", next.max(1));
        let v = self.get_json(&url).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let data = v.get("data").cloned().unwrap_or(Value::Null);
        let replies = data.get("replies").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(reply_to_comment).collect::<Vec<_>>();
        let total = data.get("page").and_then(|p| p.get("count")).and_then(Value::as_u64).unwrap_or(replies.len() as u64) as u32;
        let more = (replies.len() as u32) < total && next < 50;
        Ok(CommentPage { hot: vec![], replies, total, more, cursor: if more { (next.max(1) + 1).to_string() } else { String::new() } })
    }
    /// Like / follow-up actions on a comment. action: like | unlike | top | untop | report | delete | up | up_cancel.
    pub async fn comment_action(&self, action: &str, oid: i64, rpid: i64, message: Option<&str>) -> Result<Value> {
        let csrf = self.cookies.lock().unwrap().get("bili_jct").cloned().unwrap_or_default();
        if csrf.is_empty() { return Err(WPlayerError::AuthRequired("需要登录哔哩哔哩账号后才能操作评论".into())); }
        let (path, extra) = match action {
            "like" => ("https://api.bilibili.com/x/v2/reply/action", vec![("action", "1")]),
            "unlike" => ("https://api.bilibili.com/x/v2/reply/action", vec![("action", "0")]),
            "top" => ("https://api.bilibili.com/x/v2/reply/top", vec![("action", "1")]),
            "untop" => ("https://api.bilibili.com/x/v2/reply/top", vec![("action", "0")]),
            "up" => ("https://api.bilibili.com/x/v2/reply/reply/up", vec![("action", "1")]),
            "up_cancel" => ("https://api.bilibili.com/x/v2/reply/reply/up", vec![("action", "0")]),
            "report" => ("https://api.bilibili.com/x/v2/reply/report", vec![("reason", "1"), ("content", message.unwrap_or(""))]),
            "delete" => ("https://api.bilibili.com/x/v2/reply/del", vec![]),
            _ => return Err(WPlayerError::InvalidInput(format!("不支持的评论操作: {action}"))),
        };
        let mut form: Vec<(String, String)> = vec![("type".into(), "1".into()), ("oid".into(), oid.to_string()), ("rpid".into(), rpid.to_string()), ("csrf".into(), csrf)];
        for (k, v) in extra { form.push((k.into(), v.into())); }
        let resp = self.with_auth(self.http.post(path).header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).form(&form).send().await.map_err(http_err)?;
        let v: Value = resp.json().await.map_err(http_err)?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(v)
    }
    /// Like or unlike a video (archive). Requires a logged-in session (bili_jct csrf).
    pub async fn like_video(&self, aid: i64, like: bool) -> Result<()> {
        let csrf = self.cookies.lock().unwrap().get("bili_jct").cloned().unwrap_or_default();
        if csrf.is_empty() { return Err(WPlayerError::AuthRequired("需要登录哔哩哔哩账号后才能点赞视频".into())); }
        let form = [("aid", aid.to_string()), ("like", if like { "1".into() } else { "0".into() }), ("csrf", csrf)];
        let resp = self.with_auth(self.http.post("https://api.bilibili.com/x/web-interface/archive/like").header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).form(&form).send().await.map_err(http_err)?;
        let v: Value = resp.json().await.map_err(http_err)?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(())
    }
    /// Whether the logged-in user has favorited the video.
    pub async fn is_favorited(&self, aid: i64) -> Result<bool> {
        let v = self.get_json(&format!("https://api.bilibili.com/x/v2/archive/check?aid={aid}")).await?;
        Ok(v.pointer("/data/fav").and_then(Value::as_bool).unwrap_or(false))
    }
    /// Whether the logged-in user has liked the video.
    pub async fn has_liked(&self, aid: i64) -> Result<bool> {
        let v = self.get_json(&format!("https://api.bilibili.com/x/web-interface/archive/has/like?aid={aid}")).await?;
        Ok(v.get("data").and_then(Value::as_i64).unwrap_or(0) == 1)
    }
    /// Favorite folders of a user. rid=video aid, rtype=2.
    pub async fn favorite_folders(&self, rid: i64, rtype: u32) -> Result<Vec<FavFolder>> {
        let mut all: Vec<FavFolder> = Vec::new();
        for pn in 1..=5 {
            let v = self.get_json(&format!("https://api.bilibili.com/x/v3/fav/folder/created/list?up_mid={rid}&pn={pn}&ps=50")).await?;
            if v.get("code").and_then(Value::as_i64) != Some(0) { break; }
            let arr = v.pointer("/data/list").and_then(Value::as_array).cloned().unwrap_or_default();
            if arr.is_empty() { break; }
            for f in arr { all.push(FavFolder { id: f.get("id").and_then(Value::as_i64).unwrap_or(0), title: f.get("title").and_then(Value::as_str).unwrap_or("").to_string(), media_count: f.get("media_count").and_then(Value::as_i64).unwrap_or(0), attr: f.get("attr").and_then(Value::as_i64).unwrap_or(0) }); }
            let _ = rtype;
        }
        Ok(all)
    }
    /// Add or remove videos from favorite folders. Returns Err(AuthRequired) when not logged in.
    /// Whether a video is already in a given favorite folder.
    pub async fn folder_has_archive(&self, mid: i64, folder_id: i64, aid: i64) -> Result<bool> {
        for page in 1..=5 {
            let v = self.get_json(&format!("https://api.bilibili.com/x/v3/fav/resource/ids?media_id={folder_id}&pn={page}&ps=100&platform=web")).await?;
            if v.get("code").and_then(Value::as_i64).unwrap_or(-1) != 0 { return Err(api_err(v.get("code").and_then(Value::as_i64).unwrap_or(-1), v.get("message").and_then(Value::as_str).unwrap_or(""))); }
            let arr = v.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
            let _ = mid;
            if arr.iter().any(|x| x.get("id").and_then(Value::as_i64) == Some(aid)) { return Ok(true); }
            if arr.len() < 100 { break; }
        }
        Ok(false)
    }
    /// Create a new favorite folder (csrf from bili_jct cookie).
    pub async fn folder_create(&self, title: &str, intro: &str, private: bool) -> Result<FavFolder> {
        let csrf = self.cookies.lock().unwrap().get("bili_jct").cloned().unwrap_or_default();
        if csrf.is_empty() { return Err(WPlayerError::AuthRequired("需要登录哔哩哔哩账号后才能创建收藏夹".into())); }
        let form = [("title", title.to_string()), ("description", intro.to_string()), ("cover", String::new()), ("privacy", if private { "1".into() } else { "0".into() }), ("csrf", csrf)];
        let resp = self.with_auth(self.http.post("https://api.bilibili.com/x/v3/fav/folder/add").header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).form(&form).send().await.map_err(http_err)?;
        let v: Value = resp.json().await.map_err(http_err)?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let id = v.pointer("/data/id").and_then(Value::as_i64).or_else(|| v.pointer("/data/fid").and_then(Value::as_i64)).unwrap_or(0);
        Ok(FavFolder { id, title: title.to_string(), media_count: 0, attr: if private { 1 } else { 0 } })
    }
    /// Delete a favorite folder and its videos.
    pub async fn folder_delete(&self, folder_id: i64) -> Result<()> {
        let csrf = self.cookies.lock().unwrap().get("bili_jct").cloned().unwrap_or_default();
        if csrf.is_empty() { return Err(WPlayerError::AuthRequired("需要登录哔哩哔哩账号后才能删除收藏夹".into())); }
        let resp = self.with_auth(self.http.post("https://api.bilibili.com/x/v3/fav/folder/del").header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).form(&[("media_ids", folder_id.to_string()), ("platform", "web".into()), ("csrf", csrf)]).send().await.map_err(http_err)?;
        let v: Value = resp.json().await.map_err(http_err)?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(())
    }
    /// Videos in a favorite folder (favorite content list).
    pub async fn folder_items(&self, folder_id: i64, page: u32, limit: u32) -> Result<Vec<MediaItem>> {
        let v = self.get_json(&format!("https://api.bilibili.com/x/v3/fav/resource/list?media_id={folder_id}&pn={page}&ps={limit}&platform=web&order=mtime")).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let arr = v.pointer("/data/medias").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut out = Vec::new();
        for m in arr { let bvid = m.get("bvid").and_then(Value::as_str).unwrap_or(""); if bvid.is_empty() { continue; } let title = m.get("title").and_then(Value::as_str).unwrap_or("").to_string(); let author = m.pointer("/upper/name").and_then(Value::as_str).or_else(|| m.get("author").and_then(Value::as_str)).or_else(|| m.get("upper").and_then(Value::as_str)).unwrap_or("").to_string(); let mut pic = m.get("cover").and_then(Value::as_str).unwrap_or("").to_string(); if pic.is_empty() { pic = m.get("pic").and_then(Value::as_str).unwrap_or("").to_string(); } let cover = if let Some(r) = pic.strip_prefix("//") { format!("https://{r}") } else { pic }; let dur_s = m.get("duration").and_then(Value::as_u64).unwrap_or(0); let mut item = MediaItem { id: format!("bili:{bvid}"), source: Source::Bilibili, kind: MediaKind::Video, title, subtitle: author.clone(), artists: vec![Artist { name: author, id: None }], album: None, cover_url: if cover.is_empty() { None } else { Some(cover) }, duration_ms: dur_s * 1000, badges: vec!["B站".into(), "收藏".into()], native_id: Some(bvid.to_string()), cid: None, web_url: Some(format!("https://www.bilibili.com/video/{bvid}")), local_path: None }; item.badges.push(format!("播放 {}", m.get("cnt_info").and_then(|c| c.get("play")).and_then(Value::as_u64).unwrap_or(0))); out.push(item); }
        Ok(out)
    }
    pub async fn favorite_deal(&self, rid: i64, add: bool, folder_ids: &[i64]) -> Result<()> {
        let csrf = self.cookies.lock().unwrap().get("bili_jct").cloned().unwrap_or_default();
        if csrf.is_empty() { return Err(WPlayerError::AuthRequired("需要登录哔哩哔哩账号后才能收藏".into())); }
        let path = if add { "https://api.bilibili.com/x/v3/fav/resource/deal" } else { "https://api.bilibili.com/x/v3/fav/resource/batch-del" };
        let mut form: Vec<(String, String)> = if add {
            vec![("rid".into(), rid.to_string()), ("type".into(), "2".into()), ("add_media_ids".into(), folder_ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")), ("del_media_ids".into(), String::new()), ("csrf".into(), csrf)]
        } else {
            vec![("resources".into(), folder_ids.iter().map(|i| format!("{rid}:2")).collect::<Vec<_>>().join(",")), ("platform".into(), "web".into()), ("csrf".into(), csrf)]
        };
        let _ = &mut form;
        let resp = self.with_auth(self.http.post(path).header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).form(&form).send().await.map_err(http_err)?;
        let v: Value = resp.json().await.map_err(http_err)?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(())
    }
    /// Users the given mid follows (up to 5 pages).
    pub async fn following(&self, mid: i64) -> Result<Vec<UserSummary>> {
        let mut out: Vec<UserSummary> = Vec::new();
        for pn in 1..=5 {
            let v = self.get_json(&format!("https://api.bilibili.com/x/relation/followings?vmid={mid}&pn={pn}&ps=50&order=desc&order_type=attention")).await?;
            if v.get("code").and_then(Value::as_i64) != Some(0) { break; }
            let arr = v.pointer("/data/list").and_then(Value::as_array).cloned().unwrap_or_default();
            if arr.is_empty() { break; }
            for u in arr { out.push(UserSummary { mid: u.get("mid").and_then(Value::as_i64).unwrap_or(0), uname: u.get("uname").and_then(Value::as_str).unwrap_or("").to_string(), face: u.get("face").and_then(Value::as_str).unwrap_or("").to_string(), sign: u.get("sign").and_then(Value::as_str).unwrap_or("").to_string() }); }
            if out.len() >= 250 { break; }
        }
        Ok(out)
    }
    /// Watch history (needs login).
    pub async fn history(&self, cursor: u64) -> Result<Vec<MediaItem>> {
        let v = self.get_json(&format!("https://api.bilibili.com/x/web-interface/history/cursor?max={cursor}&view_at={cursor}&business=archive&ps=30")).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let arr = v.pointer("/data/list").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut out = Vec::new();
        for h in arr {
            // The history API returns flat records: { title, cover, history: { bvid, cid }, progress (seconds), duration (seconds), author_name, author_mid, tag_name, is_finish }.
            let Some(hb) = h.get("history") else { continue; };
            let bvid = hb.get("bvid").and_then(Value::as_str).unwrap_or("");
            if bvid.is_empty() { continue; }
            let title = clean_title(h.get("title").and_then(Value::as_str).unwrap_or(""));
            let author = h.get("author_name").and_then(Value::as_str).unwrap_or("").to_string();
            let pic = h.get("cover").and_then(Value::as_str).unwrap_or("");
            let cover = if let Some(rest) = pic.strip_prefix("//") { format!("https://{rest}") } else { pic.replace("http://", "https://") };
            let dur_s = h.get("duration").and_then(Value::as_u64).unwrap_or(0);
            let prog_s = h.get("progress").and_then(Value::as_u64).unwrap_or(0);
            let mut badges = vec!["B站".to_string()];
            if let Some(tag) = h.get("tag_name").and_then(Value::as_str) { if !tag.is_empty() { badges.push(tag.to_string()); } }
            if prog_s > 0 { badges.push(if h.get("is_finish").and_then(Value::as_u64).unwrap_or(0) == 1 { "已看完".to_string() } else { format!("看到 {}", format_duration(prog_s * 1000)) }); }
            out.push(MediaItem { id: format!("bili:{bvid}"), source: Source::Bilibili, kind: MediaKind::Video, title, subtitle: author.clone(), artists: vec![Artist { name: author, id: h.get("author_mid").and_then(Value::as_i64).map(|x| x.to_string()) }], album: None, cover_url: if cover.is_empty() { None } else { Some(cover) }, duration_ms: dur_s * 1000, badges, native_id: Some(bvid.to_string()), cid: hb.get("cid").and_then(Value::as_i64), web_url: Some(format!("https://www.bilibili.com/video/{bvid}")), local_path: None });
        }
        Ok(out)
    }
    /// Watch later list (needs login).
    pub async fn watch_later(&self) -> Result<Vec<MediaItem>> {
        let v = self.get_json("https://api.bilibili.com/x/v2/history/toview/web").await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let arr = v.get("data").and_then(|d| d.get("list")).and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(arr.iter().filter_map(|e| video_to_item(e)).collect())
    }
    /// Dynamic feed (followed uploaders' new videos).
    /// Add (aid) or remove (remove=true) a video from 稍后再看.
    pub async fn watch_later_toggle(&self, aid: i64, remove: bool) -> Result<()> {
        let csrf = self.cookies.lock().unwrap().get("bili_jct").cloned().unwrap_or_default();
        if csrf.is_empty() { return Err(WPlayerError::AuthRequired("需要登录哔哩哔哩账号后才能操作稍后再看".into())); }
        let resp = if remove {
            self.http.post("https://api.bilibili.com/x/v2/history/toview/del").header("Referer", REFERER).header("Origin", "https://www.bilibili.com").header("Cookie", self.cookie_header_value()).form(&[("aid", aid.to_string()), ("csrf", csrf)]).send().await.map_err(http_err)?
        } else {
            self.http.post("https://api.bilibili.com/x/v2/history/toview/add").header("Referer", REFERER).header("Origin", "https://www.bilibili.com").header("Cookie", self.cookie_header_value()).form(&[("aid", aid.to_string()), ("csrf", csrf)]).send().await.map_err(http_err)?
        };
        let v: Value = resp.json().await.map_err(http_err)?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(())
    }
    /// Whether the logged-in user has already added an archive to 稍后再看.
    pub async fn is_in_watch_later(&self, aid: i64) -> Result<bool> {
        let v = self.get_json("https://api.bilibili.com/x/v2/history/toview/web").await?;
        if v.get("code").and_then(Value::as_i64) != Some(0) { return Ok(false); }
        Ok(v.pointer("/data/list").and_then(Value::as_array).map(|a| a.iter().any(|x| x.get("aid").and_then(Value::as_i64) == Some(aid))).unwrap_or(false))
    }

    /// Following feed (followed uploaders' new videos), via the current web dynamic endpoint.
    pub async fn dynamic_feed(&self) -> Result<Vec<MediaItem>> {
        let v = self.get_json("https://api.bilibili.com/x/polymer/web-dynamic/v1/feed/all?timezone_offset=-480&type=all&offset=&page=1&features=itemOpusStyle,listOnlyfans,opusBigCover,onlyfansVote").await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let arr = v.pointer("/data/items").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut out: Vec<MediaItem> = Vec::new();
        for item in arr {
            let Some(archive) = item.pointer("/modules/module_dynamic/major/archive") else { continue; };
            let Some(bvid) = archive.get("bvid").and_then(Value::as_str) else { continue; };
            let author = item.pointer("/modules/module_author/name").and_then(Value::as_str).unwrap_or("").to_string();
            let mid = item.pointer("/modules/module_author/mid").and_then(Value::as_i64).map(|x| x.to_string());
            let pub_time = item.pointer("/modules/module_author/pub_time").and_then(Value::as_str).unwrap_or("").to_string();
            let title = clean_title(archive.get("title").and_then(Value::as_str).unwrap_or(""));
            let pic = archive.get("cover").and_then(Value::as_str).unwrap_or("");
            let cover = if let Some(rest) = pic.strip_prefix("//") { format!("https://{rest}") } else { pic.replace("http://", "https://") };
            let duration_ms = archive.get("duration_text").and_then(Value::as_str).map(parse_hms).unwrap_or(0);
            let mut badges = vec!["B站".to_string(), "关注动态".to_string()];
            if !pub_time.is_empty() { badges.push(pub_time); }
            if let Some(view) = archive.pointer("/stat/view").and_then(Value::as_str).and_then(|x| x.parse::<u64>().ok()) { badges.push(format_views(view)); }
            if out.iter().any(|x| x.native_id.as_deref() == Some(bvid)) { continue; }
            out.push(MediaItem { id: format!("bili:{bvid}"), source: Source::Bilibili, kind: MediaKind::Video, title, subtitle: author.clone(), artists: vec![Artist { name: author, id: mid }], album: None, cover_url: if cover.is_empty() { None } else { Some(cover) }, duration_ms, badges, native_id: Some(bvid.to_string()), cid: None, web_url: Some(format!("https://www.bilibili.com/video/{bvid}")), local_path: None });
        }
        Ok(out)
    }
    /// Recommended videos for the current user (falls back to the anonymous recommendation endpoint).
    pub async fn rcmd(&self, limit: u32) -> Result<Vec<MediaItem>> {
        let params: Vec<(&str, String)> = vec![("web_location", "1430650".into()), ("y_num", "4".into()), ("fresh_type", "4".into()), ("feed_version", "V8".into()), ("fresh_idx_1h", "1".into()), ("fetch_row", "1".into()), ("fresh_idx", "1".into()), ("brush", "0".into()), ("homepage_ver", "1".into()), ("ps", limit.to_string())];
        let mut v = self.get_signed("https://api.bilibili.com/x/web-interface/wbi/index/top/feed/rcmd", &params).await.unwrap_or(Value::Null);
        if v.get("code").and_then(Value::as_i64) != Some(0) || v.pointer("/data/item").and_then(Value::as_array).map(|a| a.is_empty()).unwrap_or(true) {
            v = self.get_json(&format!("https://api.bilibili.com/x/web-interface/index/top/rcmd?fresh_type=3&ps={limit}&version=1")).await?;
        }
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let arr = v.pointer("/data/item").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut out = Vec::new();
        for it in arr {
            let goto = it.get("goto").and_then(Value::as_str).unwrap_or(""); if !goto.is_empty() && goto != "av" { continue; } if it.get("bvid").and_then(Value::as_str).unwrap_or("").is_empty() { continue; }
            if let Some(mut item) = video_to_item(&it) { if let Some(rc) = it.get("rcmd_reason") { if let Some(s) = rc.as_str() { if !s.is_empty() { item.badges.push(s.to_string()); } } else if let Some(s) = rc.get("content").and_then(Value::as_str) { if !s.is_empty() { item.badges.push(s.to_string()); } } } out.push(item); }
        }
        Ok(out)
    }

    // ── Danmaku & subtitles ───────────────────────────────────────────
    /// Fetch all danmaku segments for a cid and return sorted by time.
    pub async fn danmaku(&self, cid: i64, duration_ms: u64) -> Result<Vec<Danmaku>> {
        let segments = ((duration_ms / 1000 / 360) + 1).clamp(1, 12) as i64;
        let mut all: Vec<Danmaku> = Vec::new();
        for seg in 1..=segments {
            let url = format!("https://api.bilibili.com/x/v2/dm/web/seg.so?type=1&oid={cid}&pid={cid}&segment_index={seg}");
            let resp = match self.http.get(&url).header("Referer", REFERER).send().await { Ok(r) => r, Err(_) => continue };
            let bytes = match resp.bytes().await { Ok(b) => b, Err(_) => continue };
            if bytes.is_empty() { continue; }
            let mut parsed = parse_danmaku_proto(&bytes);
            all.append(&mut parsed);
        }
        all.sort_by_key(|d| d.time_ms);
        Ok(all)
    }
    /// Fetch the subtitle list for a video (requires login for most videos).
    pub async fn subtitle_list(&self, bvid: &str, cid: i64, aid: i64) -> Result<Vec<SubtitleInfo>> {
        let v = self.get_json(&format!("https://api.bilibili.com/x/player/v2?bvid={}&cid={cid}&aid={aid}", urlencoding::encode(bvid))).await?;
        let arr = v.pointer("/data/subtitle/subtitles").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(arr.iter().map(|s| SubtitleInfo { lan: s.get("lan").and_then(Value::as_str).unwrap_or("").to_string(), lan_doc: s.get("lan_doc").and_then(Value::as_str).unwrap_or("").to_string(), url: s.get("subtitle_url").and_then(Value::as_str).unwrap_or("").to_string() }).filter(|s| !s.url.is_empty()).collect())
    }
    /// Fetch and parse a subtitle JSON file into synced lyrics.
    pub async fn subtitle(&self, url: &str) -> Result<Lyrics> {
        let fixed = if let Some(rest) = url.strip_prefix("//") { format!("https://{rest}") } else { url.to_string() };
        let v = self.get_json(&fixed).await?;
        Ok(parse_bilibili_subtitle(&v))
    }
}

impl Default for BilibiliClient { fn default() -> Self { Self::new() } }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavInfo { pub logged_in: bool, pub uname: String, pub mid: i64, pub face: String, pub level: i32 }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrLogin { pub url: String, pub key: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrPoll { pub code: i64, pub message: String, pub logged_in: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo { pub cid: i64, pub page: u32, pub title: String, pub duration_ms: u64 }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoDetail { pub item: MediaItem, pub aid: i64, pub desc: String, pub pages: Vec<PageInfo> }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamInfo { pub url: String, pub backup_urls: Vec<String>, pub codecs: String, pub codecid: u32, pub mime_type: String, pub width: u32, pub height: u32, pub bandwidth: u64, pub id: u32, pub frame_rate: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QualityOption { pub qn: u32, pub label: String, pub size_mb: String, pub mime: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayInfo { pub quality: u32, pub accept_quality: Vec<u32>, pub accept_desc: Vec<String>, pub videos: Vec<StreamInfo>, pub audios: Vec<StreamInfo>, pub progressive: Vec<StreamInfo> }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Danmaku { pub time_ms: u64, pub mode: u32, pub color: u32, pub font_size: u32, pub text: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentReply { pub id: i64, pub user: String, pub avatar: String, pub content: String, pub liked: u32, pub liked_self: bool, pub time_ms: i64, pub location: String, pub replies: u32, pub is_up: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentPage { pub hot: Vec<CommentReply>, pub replies: Vec<CommentReply>, pub total: u32, pub more: bool, pub cursor: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavFolder { pub id: i64, pub title: String, pub media_count: i64, #[serde(default)] pub attr: i64 }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSummary { pub mid: i64, pub uname: String, pub face: String, pub sign: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleInfo { pub lan: String, pub lan_doc: String, pub url: String }

fn clean_title(s: &str) -> String { s.replace("<em class=\"keyword\">", "").replace("</em>", "").replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">") }

fn video_to_item(v: &Value) -> Option<MediaItem> {
    let bvid = v.get("bvid").and_then(Value::as_str)?.to_string();
    let title = clean_title(v.get("title").and_then(Value::as_str).unwrap_or(""));
    let owner = v.get("owner").and_then(|o| o.get("name")).and_then(Value::as_str).unwrap_or("").to_string();
    let cover = v.get("pic").and_then(Value::as_str).map(|p| if let Some(rest) = p.strip_prefix("//") { format!("https://{rest}") } else { p.replace("http://", "https://") });
    let duration_ms = v.get("duration").and_then(Value::as_u64).unwrap_or(0) * 1000;
    let cid = v.get("cid").and_then(Value::as_i64);
    let mut badges = vec!["B站".to_string()];
    if let Some(tname) = v.get("tname").and_then(Value::as_str) { if !tname.is_empty() { badges.push(tname.to_string()); } }
    if let Some(stat) = v.get("stat") { if let Some(view) = stat.get("view").and_then(Value::as_u64) { badges.push(format_views(view)); } }
    Some(MediaItem { id: format!("bili:{bvid}"), source: Source::Bilibili, kind: MediaKind::Video, title, subtitle: owner.clone(), artists: vec![Artist { name: owner, id: v.pointer("/owner/mid").and_then(Value::as_i64).map(|i| i.to_string()) }], album: None, cover_url: cover, duration_ms, badges, native_id: Some(bvid.clone()), cid, web_url: Some(format!("https://www.bilibili.com/video/{bvid}")), local_path: None })
}

fn search_result_to_item(v: &Value) -> Option<MediaItem> {
    let bvid = v.get("bvid").and_then(Value::as_str)?.to_string();
    let title = clean_title(v.get("title").and_then(Value::as_str).unwrap_or(""));
    let owner = v.get("author").and_then(Value::as_str).unwrap_or("").to_string();
    let cover = v.get("pic").and_then(Value::as_str).map(|p| if let Some(rest) = p.strip_prefix("//") { format!("https://{rest}") } else { p.replace("http://", "https://") });
    let duration_ms = v.get("duration").and_then(Value::as_str).map(parse_hms).unwrap_or(0);
    let mut badges = vec!["B站".to_string()];
    if let Some(t) = v.get("typename").and_then(Value::as_str) { if !t.is_empty() { badges.push(t.to_string()); } }
    if let Some(pb) = v.get("play").and_then(Value::as_u64) { badges.push(format_views(pb)); }
    Some(MediaItem { id: format!("bili:{bvid}"), source: Source::Bilibili, kind: MediaKind::Video, title, subtitle: owner.clone(), artists: vec![Artist { name: owner, id: None }], album: None, cover_url: cover, duration_ms, badges, native_id: Some(bvid.clone()), cid: None, web_url: Some(format!("https://www.bilibili.com/video/{bvid}")), local_path: None })
}

fn parse_hms(s: &str) -> u64 { let parts: Vec<u64> = s.split(':').filter_map(|p| p.trim().parse().ok()).collect(); match parts.len() { 2 => parts[0] * 60_000 + parts[1] * 1000, 3 => parts[0] * 3_600_000 + parts[1] * 60_000 + parts[2] * 1000, _ => 0 } }

fn format_views(n: u64) -> String { if n >= 100_000_000 { format!("{:.1}亿", n as f64 / 1e8) } else if n >= 10_000 { format!("{:.1}万", n as f64 / 1e4) } else { n.to_string() } }

// ── Protobuf danmaku decoding (hand-written varint reader) ─────────────────

struct PbReader<'a> { buf: &'a [u8], pos: usize }
impl<'a> PbReader<'a> {
    fn new(buf: &'a [u8]) -> Self { Self { buf, pos: 0 } }
    fn done(&self) -> bool { self.pos >= self.buf.len() }
    fn varint(&mut self) -> Option<u64> { let mut out = 0u64; let mut shift = 0; loop { if self.pos >= self.buf.len() || shift > 63 { return None; } let b = self.buf[self.pos]; self.pos += 1; out |= ((b & 0x7f) as u64) << shift; if b & 0x80 == 0 { return Some(out); } shift += 7; } }
    fn bytes(&mut self) -> Option<&'a [u8]> { let len = self.varint()? as usize; if self.pos + len > self.buf.len() { return None; } let s = &self.buf[self.pos..self.pos + len]; self.pos += len; Some(s) }
    fn skip(&mut self, wire: u64) -> Option<()> { match wire { 0 => { self.varint()?; } 1 => { self.pos += 8; } 2 => { self.bytes()?; } 5 => { self.pos += 4; } _ => return None } if self.pos > self.buf.len() { None } else { Some(()) } }
}

/// Decode a DanmakuSegResponse protobuf payload into danmaku entries.
/// Each DanmakuElem: 1=id(varint) 2=progress(ms,varint) 3=mode 4=fontsize 5=color 6=midHash 7=content(string) ...
pub fn parse_danmaku_proto(buf: &[u8]) -> Vec<Danmaku> {
    let mut out = Vec::new();
    let mut r = PbReader::new(buf);
    while !r.done() {
        let Some(tag) = r.varint() else { break };
        let (field, wire) = ((tag >> 3) as u32, tag & 7);
        if field == 1 && wire == 2 {
            let Some(elem) = r.bytes() else { break };
            if let Some(d) = parse_danmaku_elem(elem) { out.push(d); }
        } else if r.skip(wire).is_none() { break; }
    }
    out
}

fn parse_danmaku_elem(buf: &[u8]) -> Option<Danmaku> {
    let mut r = PbReader::new(buf);
    let mut time_ms = 0u64; let mut mode = 1u32; let mut font_size = 25u32; let mut color = 0xFFFFFFu32; let mut text = String::new();
    while !r.done() {
        let tag = r.varint()?; let (field, wire) = ((tag >> 3) as u32, tag & 7);
        match (field, wire) {
            (2, 0) => time_ms = r.varint()?,
            (3, 0) => mode = r.varint()? as u32,
            (4, 0) => font_size = r.varint()? as u32,
            (5, 0) => color = r.varint()? as u32,
            (7, 2) => text = String::from_utf8_lossy(r.bytes()?).to_string(),
            _ => r.skip(wire)?,
        }
    }
    if text.is_empty() { return None; }
    Some(Danmaku { time_ms, mode, color, font_size, text })
}


#[derive(Clone)]
struct ProxyState { entries: Arc<Mutex<HashMap<String, ProxyEntry>>>, http: Client, counter: Arc<AtomicU64> }
#[derive(Clone)]
struct ProxyEntry { url: String, referer: String, cookie: String }

/// Handle to the running loopback media proxy.
#[derive(Clone)]
pub struct MediaProxy { pub base_url: String, state: ProxyState }

impl MediaProxy {
    /// Register an upstream URL and return a local proxy URL usable by the WebView.
    pub fn register(&self, url: &str) -> String { self.register_with(url, REFERER, "") }
    /// Register with explicit Referer and Cookie header (e.g. NetEase CDN or Bilibili stream).
    pub fn register_with(&self, url: &str, referer: &str, cookie: &str) -> String {
        let token = format!("{:x}", self.state.counter.fetch_add(1, Ordering::Relaxed));
        let mut entries = self.state.entries.lock().unwrap();
        if entries.len() > 2048 { entries.clear(); }
        entries.insert(token.clone(), ProxyEntry { url: url.to_string(), referer: referer.to_string(), cookie: cookie.to_string() });
        format!("{}/stream/{token}", self.base_url)
    }
}

async fn proxy_stream(State(state): State<ProxyState>, Path(token): Path<String>, headers: HeaderMap) -> Response {
    let Some(entry) = state.entries.lock().unwrap().get(&token).cloned() else { return Response::builder().status(StatusCode::NOT_FOUND).body(Body::from("unknown stream")).unwrap(); };
    let mut req = state.http.get(&entry.url).header("Referer", &entry.referer).header("User-Agent", UA).header("Origin", "https://www.bilibili.com");
    if !entry.cookie.is_empty() { req = req.header("Cookie", &entry.cookie); }
    if let Some(range) = headers.get(header::RANGE) { if let Ok(r) = range.to_str() { req = req.header("Range", r); } }
    let upstream = match req.send().await { Ok(u) => u, Err(e) => return Response::builder().status(StatusCode::BAD_GATEWAY).body(Body::from(format!("upstream error: {e}"))).unwrap() };
    let status = StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut builder = Response::builder().status(status)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "range, content-type")
        .header(header::ACCESS_CONTROL_EXPOSE_HEADERS, "content-range, content-length, accept-ranges");
    for name in [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::CONTENT_RANGE, header::ACCEPT_RANGES, header::CACHE_CONTROL] {
        if let Some(v) = upstream.headers().get(&name) { if let Ok(s) = v.to_str() { builder = builder.header(name, s); } }
    }
    let stream = upstream.bytes_stream().map(|c| c.map_err(|e| std::io::Error::other(e.to_string())));
    builder.body(Body::from_stream(stream)).unwrap_or_else(|_| Response::builder().status(StatusCode::BAD_GATEWAY).body(Body::from("bad response")).unwrap())
}

/// Start the loopback media proxy on an ephemeral port. Safe to call once per app.
pub async fn start_media_proxy() -> Result<MediaProxy> {
    let state = ProxyState { entries: Arc::new(Mutex::new(HashMap::new())), http: Client::builder().user_agent(UA).timeout(Duration::from_secs(60)).build().map_err(http_err)?, counter: Arc::new(AtomicU64::new(1)) };
    let app = Router::new().route("/stream/{token}", get(proxy_stream)).with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| WPlayerError::Io(e))?;
    let addr = listener.local_addr().map_err(|e| WPlayerError::Io(e))?;
    tokio::spawn(async move { let _ = axum::serve(listener, app).await; });
    Ok(MediaProxy { base_url: format!("http://127.0.0.1:{}", addr.port()), state })
}

fn reply_to_comment(r: &Value) -> CommentReply {
    let msg = r.get("content").and_then(|c| c.get("message")).and_then(Value::as_str).unwrap_or("").to_string();
    CommentReply {
        id: r.get("rpid").and_then(Value::as_i64).unwrap_or(0),
        user: r.pointer("/member/uname").and_then(Value::as_str).unwrap_or("").to_string(),
        avatar: r.pointer("/member/avatar").and_then(Value::as_str).unwrap_or("").to_string(),
        content: msg,
        liked: r.get("like").and_then(Value::as_u64).unwrap_or(0) as u32,
        liked_self: r.get("action").and_then(Value::as_i64).unwrap_or(0) == 1,
        time_ms: r.get("ctime").and_then(Value::as_i64).unwrap_or(0) * 1000,
        location: r.pointer("/reply_control/location").and_then(Value::as_str).unwrap_or("").trim_start_matches("IP属地：").to_string(),
        replies: r.get("rcount").and_then(Value::as_u64).unwrap_or(0) as u32,
        is_up: r.pointer("/reply_control/is_up_top").and_then(Value::as_bool).unwrap_or(false) || r.get("up_action").and_then(|a| a.get("like")).and_then(Value::as_bool).unwrap_or(false),
    }
}

fn parse_comment_page(v: &Value) -> CommentPage {
    let d = v.get("data").cloned().unwrap_or(Value::Null);
    let top = d.get("top_replies").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(reply_to_comment).collect::<Vec<_>>();
    let mut hot = d.get("hots").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(reply_to_comment).collect::<Vec<_>>();
    if hot.is_empty() { hot = top.clone(); }
    let replies = d.get("replies").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(reply_to_comment).collect::<Vec<_>>();
    let total = d.pointer("/cursor/all_count").and_then(Value::as_u64).or_else(|| d.pointer("/page/count").and_then(Value::as_u64)).unwrap_or(replies.len() as u64) as u32;
    let more = d.pointer("/cursor/is_end").and_then(Value::as_bool).map(|e| !e).unwrap_or(false);
    let cursor = d.pointer("/cursor/next").map(|n| n.as_u64().map(|x| x.to_string()).unwrap_or_else(|| n.as_str().unwrap_or("").to_string())).unwrap_or_default();
    CommentPage { hot, replies, total, more, cursor }
}

fn format_duration(ms: u64) -> String { let s = ms / 1000; format!("{}:{:02}", s / 60, s % 60) }

/// Convert Bilibili subtitle JSON (body: [{from,to,content,...}]) to synced lyrics.
pub fn parse_bilibili_subtitle(v: &Value) -> Lyrics {
    let arr = v.get("body").and_then(Value::as_array).cloned().unwrap_or_default();
    let lines: Vec<LyricLine> = arr.iter().filter_map(|l| { let from = l.get("from").and_then(Value::as_f64)?; let to = l.get("to").and_then(Value::as_f64)?; let content = l.get("content").and_then(Value::as_str)?.trim().to_string(); if content.is_empty() { return None; } Some(LyricLine { start_ms: (from * 1000.0).round() as u64, end_ms: Some((to * 1000.0).round() as u64), text: content, translation: None, romanization: None, words: vec![] }) }).collect();
    let synced = lines.iter().any(|l| l.start_ms > 0);
    Lyrics { synced, lines, raw: None, provider: Some("bilibili".into()), instrumental: false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decodes_danmaku_protobuf() {
        fn tag(field: u32, wire: u32) -> Vec<u8> { let mut v = vec![]; let mut x = ((field << 3) | wire) as u64; while x >= 0x80 { v.push((x & 0x7f) as u8 | 0x80); x >>= 7; } v.push(x as u8); v }
        fn varint(mut x: u64) -> Vec<u8> { let mut v = vec![]; while x >= 0x80 { v.push((x & 0x7f) as u8 | 0x80); x >>= 7; } v.push(x as u8); v }
        let mut elem = vec![];
        elem.extend(tag(2, 0)); elem.extend(varint(1500));
        elem.extend(tag(3, 0)); elem.extend(varint(1));
        elem.extend(tag(4, 0)); elem.extend(varint(25));
        elem.extend(tag(5, 0)); elem.extend(varint(16777215));
        elem.extend(tag(7, 2)); elem.extend(varint(5)); elem.extend(b"hello");
        let mut seg = vec![];
        seg.extend(tag(1, 2)); seg.extend(varint(elem.len() as u64)); seg.extend(&elem);
        let out = parse_danmaku_proto(&seg);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].time_ms, 1500);
        assert_eq!(out[0].text, "hello");
        assert_eq!(out[0].color, 0xFFFFFF);
        assert_eq!(out[0].mode, 1);
    }

    #[test]
    fn parses_subtitle_and_items() {
        let lyr = parse_bilibili_subtitle(&json!({"body":[{"from":1.5,"to":3.0,"content":" 你好 "},{"from":3.0,"to":4.2,"content":"世界"}]}));
        assert!(lyr.synced); assert_eq!(lyr.lines[0].start_ms, 1500); assert_eq!(lyr.lines[0].end_ms, Some(3000)); assert_eq!(lyr.lines[0].text, "你好");
        let item = video_to_item(&json!({"bvid":"BV1xx","title":"标题","pic":"//i0.hdslb.com/a.jpg","duration":213,"owner":{"name":"UP","mid":42},"stat":{"view":12000}})).unwrap();
        assert_eq!(item.id, "bili:BV1xx"); assert_eq!(item.source, Source::Bilibili); assert_eq!(item.cover_url.as_deref(), Some("https://i0.hdslb.com/a.jpg")); assert_eq!(item.duration_ms, 213000);
        let s = search_result_to_item(&json!({"bvid":"BV1yy","title":"<em class=\"keyword\">晴天</em>","pic":"//x.jpg","author":"UP","duration":"03:33","play":15000})).unwrap();
        assert_eq!(s.title, "晴天"); assert_eq!(s.duration_ms, 213000);
    }
}

#[cfg(test)]
mod qr_cookie_tests {
    use super::*;
    #[test]
    fn set_cookie_and_url_params_populate_session_cookies() {
        let c = BilibiliClient::new();
        c.cookies.lock().unwrap().insert("DedeUserID".into(), "42".into());
        c.cookies.lock().unwrap().insert("SESSDATA".into(), "raw%2Csess".into());
        c.cookies.lock().unwrap().insert("bili_jct".into(), "csrf123".into());
        let header = c.cookie_header_value();
        assert!(header.contains("SESSDATA=raw%2Csess"));
        assert!(header.contains("bili_jct=csrf123"));
        c.set_cookie("SESSDATA=; bili_jct=; buvid3=xyz");
        assert_eq!(c.cookies.lock().unwrap().get("SESSDATA"), None);
        assert_eq!(c.cookies.lock().unwrap().get("buvid3").map(|s| s.as_str()), Some("xyz"));
    }
}

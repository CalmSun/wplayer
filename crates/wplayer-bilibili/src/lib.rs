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

/// Web-equivalent DASH playurl request. Omits `try_look=1`: with a real logged-in VIP cookie that preview flag
/// made Bilibili answer qn=120/127 with only <=1080P even though the account could open 4K via a normal web playurl.
fn playurl_url(bvid: &str, cid: i64, qn: u32) -> String {
    format!("https://api.bilibili.com/x/player/playurl?bvid={}&cid={cid}&qn={qn}&fnval=4048&fnver=0&fourk=1&platform=pc", urlencoding::encode(bvid))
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
    /// One page of the public popular feed with the server's `data.no_more` termination flag.
    pub async fn popular_page(&self, page: u32, limit: u32) -> Result<PopularPage> {
        let page = page.max(1); let ps = limit.clamp(1, 50);
        let v = self.get_json(&format!("https://api.bilibili.com/x/web-interface/popular?ps={ps}&pn={page}")).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(parse_popular_page(&v, page, ps))
    }
    /// Popular videos (hot feed), first page only.
    pub async fn popular(&self, limit: u32) -> Result<Vec<MediaItem>> {
        Ok(self.popular_page(1, limit).await?.items)
    }
    /// Ranking list for a Bilibili category (`rid=0` is the whole site). Falls back to the popular
    /// feed only for the whole-site chart when the ranking endpoint is risk-controlled; a failed
    /// category request returns an error instead of silently showing unrelated videos.
    pub async fn ranking_for(&self, rid: i64, limit: u32) -> Result<Vec<MediaItem>> {
        let rid = rid.max(0);
        if let Ok(v) = self.get_json(&format!("https://api.bilibili.com/x/web-interface/ranking/v2?rid={rid}&type=all")).await {
            if v.get("code").and_then(Value::as_i64) == Some(0) {
                let mut items: Vec<MediaItem> = v.pointer("/data/list").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(video_to_item).collect();
                items.truncate(limit as usize);
                if !items.is_empty() { return Ok(items); }
            } else if rid != 0 {
                return Err(api_err(v.get("code").and_then(Value::as_i64).unwrap_or(-1), v.get("message").and_then(Value::as_str).unwrap_or("")));
            }
        } else if rid != 0 { return Err(WPlayerError::Provider("排行榜请求失败".into())); }
        if rid != 0 { return Ok(Vec::new()); }
        let mut items = self.popular(limit.max(20)).await?;
        for (i, it) in items.iter_mut().enumerate() { it.badges.push(format!("热门 #{}", i + 1)); }
        items.truncate(limit as usize);
        Ok(items)
    }
    /// Ranking list (whole-site default).
    pub async fn ranking(&self, limit: u32) -> Result<Vec<MediaItem>> { self.ranking_for(0, limit).await }
    /// WBI-signed video search, with unsigned fallback.
    pub async fn search(&self, keyword: &str, limit: u32, page: u32) -> Result<Vec<MediaItem>> { self.search_filtered(keyword, limit, page, None, None).await }
    /// Video search with optional ordering (totalrank/click/pubdate/dm/stow) and duration bucket (1:<10min 2:10-30 3:30-60 4:>60).
    pub async fn search_filtered(&self, keyword: &str, limit: u32, page: u32, order: Option<&str>, duration: Option<u32>) -> Result<Vec<MediaItem>> {
        Ok(self.search_page(keyword, limit, page, order, duration).await?.items)
    }
    /// Paginated video search. The page cursor is strictly a server page number: the caller only
    /// requests `next_page` from a real response, so the UI never invents an endless result stream.
    pub async fn search_page(&self, keyword: &str, limit: u32, page: u32, order: Option<&str>, duration: Option<u32>) -> Result<SearchPage> {
        let keyword = keyword.trim();
        if keyword.is_empty() { return Err(WPlayerError::InvalidInput("请输入要搜索的视频关键词".into())); }
        let page = page.max(1);
        let limit = limit.clamp(1, 50);
        let mut params: Vec<(&str, String)> = vec![("search_type", "video".into()), ("keyword", keyword.into()), ("page", page.to_string()), ("page_size", limit.to_string())];
        if let Some(o) = order { if !o.is_empty() { params.push(("order", o.into())); } }
        if let Some(d) = duration { if d > 0 { params.push(("duration", d.to_string())); } }
        let v = match self.get_signed("https://api.bilibili.com/x/web-interface/wbi/search/type", &params).await {
            Ok(v) if v.get("code").and_then(Value::as_i64) == Some(0) => v,
            _ => {
                let mut extra = String::new();
                if let Some(o) = order { if !o.is_empty() { extra.push_str(&format!("&order={o}")); } }
                if let Some(d) = duration { if d > 0 { extra.push_str(&format!("&duration={d}")); } }
                let v2 = self.get_json(&format!("https://api.bilibili.com/x/web-interface/search/type?search_type=video&keyword={}&page={page}&page_size={limit}{extra}", urlencoding::encode(keyword))).await?;
                let c2 = v2.get("code").and_then(Value::as_i64).unwrap_or(-1);
                if c2 != 0 { return Err(api_err(c2, v2.get("message").and_then(Value::as_str).unwrap_or(""))); }
                v2
            }
        };
        Ok(parse_search_page(&v, page, limit))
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
    /// One page of a user's submitted videos with real server page metadata (`data.page.pn/ps/count`).
    /// Unsigned non-WBI fallback is never trusted to paginate past page 1 when Bilibili risk-controls it.
    pub async fn user_videos_page(&self, mid: i64, page: u32) -> Result<UserVideosPage> {
        if mid <= 0 { return Err(WPlayerError::InvalidInput("无效的 UP 主 mid".into())); }
        let page = page.max(1);
        let params: Vec<(&str, String)> = vec![("mid", mid.to_string()), ("pn", page.to_string()), ("ps", "24".into()), ("order", "pubdate".into()), ("tid", "0".into()), ("platform", "web".into()), ("web_location", "1550101".into()), ("order_avoided", "true".into()), ("dm_img_list", "[]".into()), ("dm_img_str", "V2ViR0wgMS4wIChPcGVuR0wgRVMgMi4wIENocm9taXVtKQ".into()), ("dm_img_inter", "{\"ds\":[],\"wh\":[0,0,0],\"of\":[0,0,0]}".into())];
        let v = self.get_signed("https://api.bilibili.com/x/space/wbi/arc/search", &params).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(parse_user_videos_page(&v, mid, page, 24))
    }
    /// A user's submitted videos without pagination metadata (kept for callers that only need a list).
    pub async fn user_videos(&self, mid: i64, page: u32) -> Result<Vec<MediaItem>> {
        Ok(self.user_videos_page(mid, page).await?.items)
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
        // Browser-equivalent request: a fresh session has no buvid fingerprint yet, and Bilibili may withhold
        // high tiers (4K/HDR) or challenge an un-fingerprinted web request. prime_buvid only asks Bilibili for
        // its public buvid3/4 cookies; it never fabricates membership or bypasses the account's real entitlement.
        if self.cookies.lock().unwrap().get("buvid3").map(|s| s.is_empty()).unwrap_or(true) { self.prime_buvid().await; }
        let url = playurl_url(bvid, cid, qn);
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
        // data.quality can merely echo the requested qn (e.g. 112 while dash only carries 80/64/32/16).
        let quality = normalize_quality(quality, &videos);
        let served_tiers = served_tier_snapshot(&videos, &accept_quality, &accept_desc);
        Ok(PlayInfo { quality, accept_quality, accept_desc, videos, audios, progressive, served_tiers })
    }

    /// Full list of qualities the current session can *actually* play through DASH.
    ///
    /// Bilibili advertises the whole tariff ladder (up to 8K/HDR/Dolby) in `accept_quality`
    /// even for accounts/videos that cannot open those streams, and `data.quality` may echo
    /// the requested qn rather than a served stream. The only trustworthy source is the set
    /// of ids in `dash.video` returned for this session, so the probe asks for the top tier
    /// and exposes exactly the distinct stream ids that came back (with the real labels).
    pub async fn qualities_full(&self, bvid: &str, cid: i64, preferred_qn: u32) -> Result<Vec<QualityOption>> {
        let probe_qn = preferred_qn.max(127);
        let base = self.playurl(bvid, cid, probe_qn).await?;
        let mut out: Vec<QualityOption> = Vec::new();
        for v in &base.videos {
            if out.iter().any(|o| o.qn == v.id) { continue; }
            let label = base.accept_quality.iter().position(|q| *q == v.id).and_then(|i| base.accept_desc.get(i).cloned()).unwrap_or_else(|| quality_label(v.id));
            out.push(QualityOption { qn: v.id, label, size_mb: String::new(), mime: v.mime_type.clone() });
        }
        out.sort_by(|a, b| b.qn.cmp(&a.qn));
        if out.is_empty() { out = self.progressive_qualities(bvid, cid, preferred_qn).await?; }
        Ok(out)
    }
    /// Narrow a DASH playlist to the tier the caller actually chose. The playurl endpoint
    /// may return the whole ladder regardless of `qn`; returning every tier while reporting
    /// the server's maximum makes quality switches silently stay at the highest resolution.
    /// Returns `None` when the requested id was not served (caller can try the lower fallback).
    pub fn select_dash_quality(info: &mut PlayInfo, requested_qn: u32) -> bool {
        let available: Vec<u32> = info.videos.iter().map(|v| v.id).filter(|id| *id > 0).collect();
        if available.is_empty() { return true; } // progressive-only result: keep as served
        let target = if available.contains(&requested_qn) { requested_qn } else {
            match available.iter().copied().filter(|id| *id <= requested_qn).max() {
                Some(id) => id,
                None => return false,
            }
        };
        info.videos.retain(|v| v.id == target);
        info.quality = target;
        true
    }

    /// Resolve the highest playable quality not above `cap_qn` (0 = no cap).
    ///
    /// Only streams that were actually served are kept: a server echoing a higher requested
    /// qn no longer makes the player believe it is playing that tier, and every result carries
    /// a non-zero `quality` equal to the best video id the client can open.
    pub async fn playurl_capped(&self, bvid: &str, cid: i64, preferred_qn: u32, cap_qn: u32) -> Result<PlayInfo> {
        let mut qn = preferred_qn.max(16);
        if cap_qn > 0 && qn > cap_qn { qn = cap_qn; }
        // A single web-equivalent request (fourk=1, no try_look) returns the full ladder the account is
        // actually entitled to; no extra 120-tier probe is needed and anonymous playback stays fast.
        let mut info = self.playurl(bvid, cid, qn).await?;
        if cap_qn > 0 {
            info.videos.retain(|v| v.id <= cap_qn);
            let highest = info.videos.iter().map(|v| v.id).max().unwrap_or(0);
            if highest == 0 && info.videos.is_empty() && info.progressive.is_empty() {
                // The server ignored the cap and sent only tiers above it: ask again at the cap itself.
                if let Ok(again) = self.playurl(bvid, cid, cap_qn).await {
                    info = again;
                    info.videos.retain(|v| v.id <= cap_qn);
                }
            }
            if info.videos.is_empty() && info.progressive.is_empty() {
                let p = self.playurl_progressive(bvid, cid, cap_qn.min(64)).await?;
                if let Some(first) = p.progressive.first() { info.progressive = vec![first.clone()]; }
                info.quality = p.quality.min(cap_qn);
                return Ok(info);
            }
            info.quality = info.videos.iter().map(|v| v.id).max().unwrap_or(info.quality.min(cap_qn));
        }
        // Respect the caller's chosen tier even when the server returned a full ladder.
        // If that tier is not in this response, ask the endpoint for it explicitly (some
        // streams only include a subset of the ladder for the requested qn).
        let requested = preferred_qn.max(16);
        if !Self::select_dash_quality(&mut info, requested) {
            if let Ok(explicit) = self.playurl(bvid, cid, requested).await {
                let mut chosen = explicit;
                if cap_qn > 0 { chosen.videos.retain(|v| v.id <= cap_qn); }
                if Self::select_dash_quality(&mut chosen, requested) && !chosen.videos.is_empty() {
                    info = chosen;
                } else if let Some(best) = info.videos.iter().map(|v| v.id).filter(|id| *id <= requested).max() {
                    info.videos.retain(|v| v.id == best); info.quality = best;
                }
            }
        }
        if cap_qn > 0 && info.quality > cap_qn { info.quality = info.videos.iter().map(|v| v.id).max().unwrap_or(cap_qn).min(cap_qn); }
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
        Ok(PlayInfo { quality, accept_quality, accept_desc, videos: vec![], audios: vec![], progressive, served_tiers: vec![] })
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
        Ok(parse_reply_page(&v, next.max(1)))
    }
    /// Like / follow-up actions on a comment. action: like | unlike | top | untop | report | delete | up | up_cancel.
    pub async fn comment_action(&self, action: &str, oid: i64, rpid: i64, message: Option<&str>) -> Result<Value> {
        let csrf = self.cookies.lock().unwrap().get("bili_jct").cloned().unwrap_or_default();
        if csrf.is_empty() { return Err(WPlayerError::AuthRequired("需要登录哔哩哔哩账号后才能操作评论".into())); }
        if action == "add" {
            // Reply to a comment (楼中楼): the drawer passes the parent comment id in `rpid`.
            let text = message.unwrap_or("").trim();
            if text.is_empty() { return Err(WPlayerError::InvalidInput("回复内容不能为空".into())); }
            let form: Vec<(String, String)> = vec![("type".into(), "1".into()), ("oid".into(), oid.to_string()), ("root".into(), rpid.to_string()), ("parent".into(), rpid.to_string()), ("message".into(), text.to_string()), ("plat".into(), "1".into()), ("csrf".into(), csrf)];
            let resp = self.with_auth(self.http.post("https://api.bilibili.com/x/v2/reply/add").header("Referer", REFERER).header("Origin", "https://www.bilibili.com")).form(&form).send().await.map_err(http_err)?;
            let v: Value = resp.json().await.map_err(http_err)?;
            let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
            if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
            return Ok(v);
        }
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
            let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
            if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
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
    /// One page of a favorite folder's resources with real `data.has_more` / `data.info.media_count`.
    /// The resource endpoint accepts pn/ps (verified live: pn=1/ps=20 -> 20 rows has_more=true,
    /// pn=2/ps=20 -> 11 rows has_more=false for a 31-item public folder). Out-of-range pages return
    /// an empty list and must not be treated as an endless stream.
    pub async fn folder_items_page(&self, folder_id: i64, page: u32, limit: u32) -> Result<FavoriteItemsPage> {
        if folder_id <= 0 { return Err(WPlayerError::InvalidInput("无效的收藏夹 ID".into())); }
        let page = page.max(1); let ps = limit.clamp(1, 50);
        let v = self.get_json(&format!("https://api.bilibili.com/x/v3/fav/resource/list?media_id={folder_id}&pn={page}&ps={ps}&platform=web&order=mtime")).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(parse_favorite_items_page(&v, page, ps))
    }
    /// Videos in a favorite folder (favorite content list), first-page list helper.
    pub async fn folder_items(&self, folder_id: i64, page: u32, limit: u32) -> Result<Vec<MediaItem>> {
        Ok(self.folder_items_page(folder_id, page, limit).await?.items)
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
            let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
            if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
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
    ///
    /// Bilibili serves historical danmaku in 6-minute segments (`seg.so`). The previous formula capped at 12
    /// segments (72 min), and an unknown/zero duration requested only segment 1, silently dropping every later
    /// comment on long videos or cards whose duration had not arrived yet. Use the real duration to size the
    /// request, never exceed 200 segments (20 hours), and when duration is unknown keep advancing until the
    /// server returns an empty/missing segment. Known-duration requests are fetched concurrently in bounded batches.
    pub async fn danmaku(&self, cid: i64, duration_ms: u64) -> Result<Vec<Danmaku>> {
        const SEGMENT_MS: u64 = 360_000;
        const MAX_SEGMENTS: usize = 200;
        let seg_url = |seg: usize| format!("https://api.bilibili.com/x/v2/dm/web/seg.so?type=1&oid={cid}&pid={cid}&segment_index={seg}");
        let mut all: Vec<Danmaku> = Vec::new();
        if duration_ms > 0 {
            let segments = (((duration_ms + SEGMENT_MS - 1) / SEGMENT_MS) as usize).clamp(1, MAX_SEGMENTS);
            // Bounded concurrent batches: long videos no longer become N sequential round trips.
            for start in (0..segments).step_by(6) {
                let end = (start + 6).min(segments);
                let parts: Vec<Vec<Danmaku>> = futures_util::future::join_all((start + 1..=end).map(|seg| {
                    let url = seg_url(seg);
                    async move {
                        let resp = match self.http.get(&url).header("Referer", REFERER).send().await { Ok(r) => r, Err(_) => return Vec::new() };
                        match resp.bytes().await { Ok(b) if !b.is_empty() => parse_danmaku_proto(&b), _ => Vec::new() }
                    }
                })).await;
                for mut part in parts { all.append(&mut part); }
            }
        } else {
            // Unknown duration: probe sequentially until an empty segment (or the hard ceiling) so late comments are not lost.
            for seg in 1..=MAX_SEGMENTS {
                let resp = match self.http.get(&seg_url(seg)).header("Referer", REFERER).send().await { Ok(r) => r, Err(_) => break };
                let bytes = match resp.bytes().await { Ok(b) => b, Err(_) => break };
                if bytes.is_empty() { break; }
                let mut parsed = parse_danmaku_proto(&bytes);
                if parsed.is_empty() { break; }
                all.append(&mut parsed);
            }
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
    /// Signed player metadata (`/x/player/wbi/v2`): chapter/highlight `view_points` plus subtitle list.
    /// Anonymous requests work for public videos but may return an empty list. Rows with invalid ranges
    /// are dropped; chapters (`type == 2`) are kept in server order; other point kinds are preserved.
    pub async fn player_view_points(&self, bvid: &str, cid: i64, aid: i64) -> Result<Vec<ViewPoint>> {
        if bvid.trim().is_empty() || cid <= 0 { return Err(WPlayerError::InvalidInput("缺少有效的视频 BV 号或 cid".into())); }
        let params: Vec<(&str, String)> = vec![("aid", aid.to_string()), ("bvid", bvid.to_string()), ("cid", cid.to_string())];
        let v = self.get_signed("https://api.bilibili.com/x/player/wbi/v2", &params).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(parse_view_points(&v))
    }
    // ── Bangumi (PGV) ──────────────────────────────────────────────────
    /// Weekly bangumi airing timeline (`/pgc/web/timeline`). `before`/`after` are day offsets around today.
    pub async fn bangumi_timeline(&self) -> Result<Vec<BangumiDay>> {
        let v = self.get_json("https://api.bilibili.com/pgc/web/timeline?types=1&before=6&after=6").await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(parse_bangumi_timeline(&v))
    }
    /// Bangumi index (`/pgc/season/index/result`). `season_type`: 1 番剧, 2 国创, 4 纪录片, 5 电视剧.
    /// `order`: 2 播放最多, 3 追番最多, 4 评分最高, 5 最新上映.
    pub async fn bangumi_index(&self, season_type: u32, page: u32, pagesize: u32, order: u32) -> Result<BangumiIndexPage> {
        let page = page.max(1); let ps = pagesize.clamp(1, 50);
        let url = format!("https://api.bilibili.com/pgc/season/index/result?season_type={season_type}&page={page}&pagesize={ps}&order={order}&sort=0&type=1");
        let v = self.get_json(&url).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        Ok(parse_bangumi_index(&v, page, ps))
    }
    /// Bangumi season detail with full episode list (`/pgc/view/web/season?season_id=`).
    pub async fn bangumi_detail(&self, season_id: i64) -> Result<BangumiDetail> {
        if season_id <= 0 { return Err(WPlayerError::InvalidInput("无效的番剧 season_id".into())); }
        let v = self.get_json(&format!("https://api.bilibili.com/pgc/view/web/season?season_id={season_id}")).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        parse_bangumi_detail(&v).ok_or_else(|| WPlayerError::Provider("番剧详情缺少必要字段".into()))
    }
    /// Raw PGC payload: prefers DASH (fnval=4048) and falls back to progressive durl (fnval=0).
    /// Paid/VIP preview-only payloads are rejected; no quality narrowing is applied here.
    async fn bangumi_playurl_raw(&self, ep_id: i64, q: u32) -> Result<PlayInfo> {
        let url = format!("https://api.bilibili.com/pgc/player/web/playurl?ep_id={ep_id}&qn={q}&fnval=4048&fnver=0&fourk=1");
        let v = self.get_json(&url).await?;
        let code = v.get("code").and_then(Value::as_i64).unwrap_or(-1);
        if code != 0 { return Err(api_err(code, v.get("message").and_then(Value::as_str).unwrap_or(""))); }
        let d = v.get("result").cloned().unwrap_or(Value::Null);
        let rcode = d.get("code").and_then(Value::as_i64).unwrap_or(0);
        if rcode != 0 { return Err(api_err(rcode, d.get("message").and_then(Value::as_str).unwrap_or(""))); }
        // Paid/VIP episodes can still answer code=0 with a short preview durl (is_preview=1 / is_drm=true).
        // Never present that preview clip as the full episode.
        if let Some(reason) = bangumi_paywall_reason(&d) { return Err(WPlayerError::Unavailable(reason)); }
        let mut info = parse_play_data(&d, q);
        if info.videos.is_empty() && info.progressive.is_empty() {
            // Some sessions only answer with a progressive durl payload when fnval=0 is requested.
            let url2 = format!("https://api.bilibili.com/pgc/player/web/playurl?ep_id={ep_id}&qn={q}&fnval=0&fnver=0&fourk=1");
            if let Ok(v2) = self.get_json(&url2).await { if let Some(d2) = v2.get("result") { info = parse_play_data(d2, q); } }
        }
        if info.videos.is_empty() && info.progressive.is_empty() {
            return Err(WPlayerError::Unavailable("该剧集暂未返回可直接播放的视频流（可能需要登录或大会员权益）".into()));
        }
        Ok(info)
    }
    /// PGC playback for one episode (`/pgc/player/web/playurl?ep_id=`). The returned stream list is
    /// narrowed to the requested tier (or the highest served tier not above it) so manual quality
    /// switches and the quality cap actually take effect instead of replaying the top tier.
    pub async fn bangumi_playurl(&self, ep_id: i64, qn: u32, cap_qn: u32) -> Result<PlayInfo> {
        if ep_id <= 0 { return Err(WPlayerError::InvalidInput("无效的剧集 ep_id".into())); }
        let mut q = qn.max(16); if cap_qn > 0 && q > cap_qn { q = cap_qn; }
        let mut info = self.bangumi_playurl_raw(ep_id, q).await?;
        select_pgc_quality(&mut info, q);
        Ok(info)
    }
    /// Distinct video quality tiers actually served for a PGC episode (never the advertised ladder).
    pub async fn bangumi_qualities(&self, ep_id: i64, preferred_qn: u32) -> Result<Vec<QualityOption>> {
        let info = self.bangumi_playurl_raw(ep_id, preferred_qn.max(127)).await?;
        let mut out: Vec<QualityOption> = Vec::new();
        for v in &info.videos {
            if out.iter().any(|o| o.qn == v.id) { continue; }
            let label = info.accept_quality.iter().position(|q| *q == v.id).and_then(|i| info.accept_desc.get(i).cloned()).unwrap_or_else(|| quality_label(v.id));
            out.push(QualityOption { qn: v.id, label, size_mb: String::new(), mime: v.mime_type.clone() });
        }
        out.sort_by(|a, b| b.qn.cmp(&a.qn));
        if out.is_empty() { out.push(QualityOption { qn: info.quality, label: quality_label(info.quality), size_mb: String::new(), mime: "video/mp4".into() }); }
        Ok(out)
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
pub struct PlayInfo {
    pub quality: u32,
    pub accept_quality: Vec<u32>,
    pub accept_desc: Vec<String>,
    pub videos: Vec<StreamInfo>,
    pub audios: Vec<StreamInfo>,
    pub progressive: Vec<StreamInfo>,
    /// Complete distinct DASH video tiers the server delivered in the original response, captured
    /// before any manual/cap narrowing. Lets the UI explain what this session actually received
    /// versus what the archive advertised.
    #[serde(default)]
    pub served_tiers: Vec<ServedTier>,
}

/// One distinct video tier the server delivered for this request, with its real geometry and rate
/// (captured before the client narrows to the chosen tier or the user's ceiling).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ServedTier { pub qn: u32, pub label: String, pub width: u32, pub height: u32, pub bandwidth: u64, pub frame_rate: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Danmaku { pub time_ms: u64, pub mode: u32, pub color: u32, pub font_size: u32, pub text: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentReply { pub id: i64, pub user: String, pub avatar: String, pub content: String, pub liked: u32, pub liked_self: bool, pub time_ms: i64, pub location: String, pub replies: u32, pub is_up: bool, #[serde(default)] pub pictures: Vec<String> }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentPage { pub hot: Vec<CommentReply>, pub replies: Vec<CommentReply>, pub total: u32, pub more: bool, pub cursor: String }

/// One page of video search results. `total`/`total_pages` are the server's reported bounds;
/// `next_page` is absent when the response has no further result rows or reports the last page.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopularPage { pub items: Vec<MediaItem>, pub page: u32, pub page_size: u32, pub no_more: bool, pub next_page: Option<u32> }

/// Parse the public popular feed. The server has no total count; it reports `data.no_more`.
/// An empty row list always terminates; a full page continues unless `no_more` is true.
fn parse_popular_page(v: &Value, requested: u32, ps: u32) -> PopularPage {
    let d = v.get("data").cloned().unwrap_or(Value::Null);
    let raw = d.get("list").and_then(Value::as_array).cloned().unwrap_or_default();
    let items = raw.iter().filter_map(video_to_item).collect::<Vec<_>>();
    let no_more = d.get("no_more").and_then(Value::as_bool).unwrap_or(false);
    let next_page = if !raw.is_empty() && !no_more && raw.len() as u32 >= ps { Some(requested.max(1).saturating_add(1)) } else { None };
    PopularPage { items, page: requested.max(1), page_size: ps, no_more, next_page }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserVideosPage { pub items: Vec<MediaItem>, pub page: u32, pub page_size: u32, pub total: u32, pub total_pages: u32, pub next_page: Option<u32> }

fn user_archive_item(x: &Value, mid: i64) -> Option<MediaItem> {
    let bvid = x.get("bvid").and_then(Value::as_str).filter(|s| !s.is_empty())?.to_string();
    let title = clean_title(x.get("title").and_then(Value::as_str).unwrap_or(""));
    let author = x.get("author").and_then(Value::as_str).unwrap_or("").to_string();
    let pic = x.get("pic").and_then(Value::as_str).unwrap_or("");
    let cover = if let Some(rest) = pic.strip_prefix("//") { format!("https://{rest}") } else { pic.replace("http://", "https://") };
    let duration = x.get("length").and_then(Value::as_str).map(parse_hms).unwrap_or(0);
    let mut badges = vec!["B站".to_string()];
    if let Some(pc) = x.get("play").and_then(Value::as_u64) { badges.push(format_views(pc)); }
    Some(MediaItem { id: format!("bili:{bvid}"), source: Source::Bilibili, kind: MediaKind::Video, title, subtitle: author.clone(), artists: vec![Artist { name: author, id: Some(mid.to_string()) }], album: None, cover_url: if cover.is_empty() { None } else { Some(cover) }, duration_ms: duration, badges, native_id: Some(bvid.clone()), cid: None, web_url: Some(format!("https://www.bilibili.com/video/{bvid}")), local_path: None })
}

fn parse_user_videos_page(v: &Value, mid: i64, requested: u32, default_ps: u32) -> UserVideosPage {
    let d = v.get("data").cloned().unwrap_or(Value::Null);
    let p = d.get("page");
    let ps = p.and_then(|x| x.get("ps")).and_then(Value::as_u64).filter(|n| *n > 0).unwrap_or(default_ps as u64).min(200) as u32;
    let page = p.and_then(|x| x.get("pn")).and_then(Value::as_u64).filter(|n| *n > 0).unwrap_or(requested.max(1) as u64) as u32;
    let count_val = p.and_then(|x| x.get("count")).and_then(Value::as_u64);
    let total = count_val.unwrap_or(0).min(u32::MAX as u64) as u32;
    let total_pages = count_val.map(|c| (c.min(u32::MAX as u64).div_ceil(ps.max(1) as u64)) as u32).unwrap_or(0);
    let raw = d.pointer("/list/vlist").and_then(Value::as_array).cloned().unwrap_or_default();
    let items = raw.iter().filter_map(|x| user_archive_item(x, mid)).collect::<Vec<_>>();
    let next_page = if !raw.is_empty() && (if count_val.is_some() { page < total_pages } else { raw.len() as u32 >= ps }) { Some(page.saturating_add(1)) } else { None };
    UserVideosPage { items, page, page_size: ps, total, total_pages, next_page }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage { pub items: Vec<MediaItem>, pub page: u32, pub page_size: u32, pub total: u32, pub total_pages: u32, pub next_page: Option<u32> }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteItemsPage { pub items: Vec<MediaItem>, pub page: u32, pub page_size: u32, pub has_more: bool, pub total: u32, pub next_page: Option<u32> }

/// Parse `/x/v3/fav/resource/list`: `data.medias[]`, `data.has_more`, `data.info.media_count`.
/// Rows without a BV id are skipped. `has_more` and non-empty rows both gate the next page;
/// an empty page never invents `page+1` even if a stale has_more flag is present.
fn parse_favorite_items_page(v: &Value, requested: u32, ps: u32) -> FavoriteItemsPage {
    let d = v.get("data").cloned().unwrap_or(Value::Null);
    let raw = d.get("medias").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut items = Vec::new();
    for m in raw.iter() {
        let bvid = m.get("bvid").or_else(|| m.get("bv_id")).and_then(Value::as_str).unwrap_or("").trim();
        if bvid.is_empty() { continue; }
        let title = m.get("title").and_then(Value::as_str).unwrap_or("").to_string();
        let author = m.pointer("/upper/name").and_then(Value::as_str).or_else(|| m.get("author").and_then(Value::as_str)).unwrap_or("").to_string();
        let mut pic = m.get("cover").and_then(Value::as_str).unwrap_or("").to_string();
        if pic.is_empty() { pic = m.get("pic").and_then(Value::as_str).unwrap_or("").to_string(); }
        let cover = if let Some(r) = pic.strip_prefix("//") { format!("https://{r}") } else { pic.replace("http://", "https://") };
        let dur_s = m.get("duration").and_then(Value::as_u64).unwrap_or(0);
        let plays = m.get("cnt_info").and_then(|c| c.get("play")).and_then(Value::as_u64).unwrap_or(0);
        let mut badges = vec!["B站".to_string(), "收藏".to_string()];
        badges.push(format_views(plays));
        items.push(MediaItem { id: format!("bili:{bvid}"), source: Source::Bilibili, kind: MediaKind::Video, title, subtitle: author.clone(), artists: vec![Artist { name: author, id: m.pointer("/upper/mid").and_then(Value::as_i64).map(|x| x.to_string()) }], album: None, cover_url: if cover.is_empty() { None } else { Some(cover) }, duration_ms: dur_s * 1000, badges, native_id: Some(bvid.to_string()), cid: m.pointer("/ugc/first_cid").and_then(Value::as_i64), web_url: Some(format!("https://www.bilibili.com/video/{bvid}")), local_path: None });
    }
    let has_more = d.get("has_more").and_then(Value::as_bool).unwrap_or(false);
    let total = d.pointer("/info/media_count").and_then(Value::as_u64).unwrap_or(items.len() as u64).min(u32::MAX as u64) as u32;
    let next_page = if has_more && !raw.is_empty() { Some(requested.max(1).saturating_add(1)) } else { None };
    FavoriteItemsPage { items, page: requested.max(1), page_size: ps, has_more, total, next_page }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavFolder { pub id: i64, pub title: String, pub media_count: i64, #[serde(default)] pub attr: i64 }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSummary { pub mid: i64, pub uname: String, pub face: String, pub sign: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BangumiEpisode { pub season_id: i64, pub episode_id: i64, pub title: String, pub pub_index: String, pub pub_time: String, pub pub_ts: u64, pub cover: String, pub square_cover: String, pub delay: i64, pub delay_reason: String, pub plays: String, pub follows: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BangumiDay { pub date: String, pub date_ts: u64, pub day_of_week: u32, pub is_today: bool, pub episodes: Vec<BangumiEpisode> }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BangumiIndexItem { pub season_id: i64, pub media_id: i64, pub title: String, pub subtitle: String, pub cover: String, pub index_show: String, pub badge: String, pub score: String, pub order: String, pub season_type: u32 }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BangumiIndexPage { pub items: Vec<BangumiIndexItem>, pub page: u32, pub page_size: u32, pub total: u32, pub has_next: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BangumiEpisodeDetail { pub id: i64, pub aid: i64, pub bvid: String, pub cid: i64, pub title: String, pub long_title: String, pub duration_ms: u64, pub cover: String, pub pub_time: i64, pub badge: String, pub show_title: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BangumiDetail { pub season_id: i64, pub title: String, pub cover: String, pub evaluate: String, pub rating_score: f64, pub rating_count: u64, pub areas: Vec<String>, pub styles: Vec<String>, pub new_ep: String, pub publish: String, pub views: u64, pub follow_text: String, pub episodes: Vec<BangumiEpisodeDetail> }

fn https_url(raw: &str) -> String { if let Some(rest) = raw.strip_prefix("//") { format!("https://{rest}") } else { raw.replace("http://", "https://") } }

/// Parse the weekly bangumi airing timeline (`result[]` days with `episodes[]`).
pub(crate) fn parse_bangumi_timeline(v: &Value) -> Vec<BangumiDay> {
    let days = v.get("result").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for day in days {
        let episodes: Vec<BangumiEpisode> = day.get("episodes").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(|e| {
            let season_id = e.get("season_id").and_then(Value::as_i64)?;
            if season_id <= 0 { return None; }
            let title = e.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
            if title.is_empty() { return None; }
            Some(BangumiEpisode { season_id, episode_id: e.get("episode_id").and_then(Value::as_i64).unwrap_or(0), title, pub_index: e.get("pub_index").and_then(Value::as_str).unwrap_or("").to_string(), pub_time: e.get("pub_time").and_then(Value::as_str).unwrap_or("").to_string(), pub_ts: e.get("pub_ts").and_then(Value::as_u64).unwrap_or(0), cover: https_url(e.get("cover").and_then(Value::as_str).unwrap_or("")), square_cover: https_url(e.get("square_cover").and_then(Value::as_str).unwrap_or("")), delay: e.get("delay").and_then(Value::as_i64).unwrap_or(0), delay_reason: e.get("delay_reason").and_then(Value::as_str).unwrap_or("").to_string(), plays: e.get("plays").and_then(Value::as_str).unwrap_or("").to_string(), follows: e.get("follows").and_then(Value::as_str).unwrap_or("").to_string() })
        }).collect();
        out.push(BangumiDay { date: day.get("date").and_then(Value::as_str).unwrap_or("").to_string(), date_ts: day.get("date_ts").and_then(Value::as_u64).unwrap_or(0), day_of_week: day.get("day_of_week").and_then(Value::as_u64).unwrap_or(0) as u32, is_today: day.get("is_today").and_then(Value::as_i64).unwrap_or(0) == 1, episodes });
    }
    out
}

/// Parse the bangumi index result page. `has_next` is the server's pagination flag; `total` bounds pages.
pub(crate) fn parse_bangumi_index(v: &Value, requested: u32, ps: u32) -> BangumiIndexPage {
    let d = v.get("data").cloned().unwrap_or(Value::Null);
    let raw = d.get("list").and_then(Value::as_array).cloned().unwrap_or_default();
    let items: Vec<BangumiIndexItem> = raw.iter().filter_map(|it| {
        let season_id = it.get("season_id").and_then(Value::as_i64)?;
        let title = it.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if season_id <= 0 || title.is_empty() { return None; }
        Some(BangumiIndexItem { season_id, media_id: it.get("media_id").and_then(Value::as_i64).unwrap_or(0), title, subtitle: it.get("subTitle").and_then(Value::as_str).unwrap_or("").to_string(), cover: https_url(it.get("cover").and_then(Value::as_str).unwrap_or("")), index_show: it.get("index_show").and_then(Value::as_str).unwrap_or("").to_string(), badge: it.get("badge").and_then(Value::as_str).unwrap_or("").to_string(), score: it.get("score").and_then(Value::as_str).unwrap_or("").to_string(), order: it.get("order").and_then(Value::as_str).unwrap_or("").to_string(), season_type: it.get("season_type").and_then(Value::as_u64).unwrap_or(0) as u32 })
    }).collect();
    let total = d.get("total").and_then(Value::as_u64).unwrap_or(items.len() as u64).min(u32::MAX as u64) as u32;
    let has_next = d.get("has_next").and_then(Value::as_i64).unwrap_or(0) == 1 && !raw.is_empty();
    BangumiIndexPage { items, page: requested, page_size: ps, total, has_next }
}

/// Parse `/pgc/view/web/season` into a normalized detail. Episodes without a valid cid are dropped.
pub(crate) fn parse_bangumi_detail(v: &Value) -> Option<BangumiDetail> {
    let r = v.get("result")?;
    let season_id = r.get("season_id").and_then(Value::as_i64)?;
    let title = r.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if season_id <= 0 || title.is_empty() { return None; }
    let episodes: Vec<BangumiEpisodeDetail> = r.get("episodes").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(|e| {
        let id = e.get("id").and_then(Value::as_i64).or_else(|| e.get("ep_id").and_then(Value::as_i64))?;
        let cid = e.get("cid").and_then(Value::as_i64).unwrap_or(0);
        if id <= 0 || cid <= 0 { return None; }
        let ep_title = e.get("title").and_then(Value::as_str).unwrap_or("").to_string();
        let long = e.get("long_title").and_then(Value::as_str).unwrap_or("").to_string();
        let show = e.get("show_title").and_then(Value::as_str).unwrap_or("").to_string();
        let label = if !show.is_empty() { show } else if long.is_empty() { ep_title.clone() } else if ep_title.is_empty() { long.clone() } else { format!("第{ep_title}话 {long}") };
        Some(BangumiEpisodeDetail { id, aid: e.get("aid").and_then(Value::as_i64).unwrap_or(0), bvid: e.get("bvid").and_then(Value::as_str).unwrap_or("").to_string(), cid, title: ep_title, long_title: long, duration_ms: e.get("duration").and_then(Value::as_u64).unwrap_or(0), cover: https_url(e.get("cover").and_then(Value::as_str).unwrap_or("")), pub_time: e.get("pub_time").and_then(Value::as_i64).unwrap_or(0), badge: e.get("badge").and_then(Value::as_str).unwrap_or("").to_string(), show_title: label })
    }).collect();
    let areas = r.get("areas").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(|a| a.get("name").and_then(Value::as_str).map(str::to_string)).collect();
    let styles = r.get("styles").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_str).map(str::to_string).collect();
    let rating_score = r.pointer("/rating/score").and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0);
    Some(BangumiDetail { season_id, title, cover: https_url(r.get("cover").and_then(Value::as_str).unwrap_or("")), evaluate: r.get("evaluate").and_then(Value::as_str).unwrap_or("").to_string(), rating_score, rating_count: r.pointer("/rating/count").and_then(Value::as_u64).unwrap_or(0), areas, styles, new_ep: r.get("new_ep").and_then(|n| n.get("desc")).and_then(Value::as_str).unwrap_or("").to_string(), publish: r.get("publish").and_then(Value::as_str).unwrap_or("").to_string(), views: r.pointer("/stat/views").and_then(Value::as_u64).unwrap_or(0), follow_text: r.pointer("/stat/follow_text").and_then(Value::as_str).unwrap_or("").to_string(), episodes })
}

/// Detect a preview-only or DRM-protected PGC playback payload that must not be treated as a full episode.
pub(crate) fn bangumi_paywall_reason(d: &Value) -> Option<String> {
    let preview = d.get("is_preview").and_then(Value::as_i64).unwrap_or(0) == 1;
    let drm = d.get("is_drm").and_then(Value::as_bool).unwrap_or(false);
    if preview || drm { Some("该剧集为付费或大会员内容，当前会话只能获取试看片段，无法完整播放".into()) } else { None }
}

/// Narrow a raw PGC DASH ladder to the requested tier (or the highest served tier not above it).
/// `qn=127` (default) selects the highest served tier; a lower manual choice actually switches down.
/// Progressive-only payloads are kept as served. Returns true when DASH tiers were narrowed.
pub(crate) fn select_pgc_quality(info: &mut PlayInfo, requested_qn: u32) -> bool {
    let available: Vec<u32> = info.videos.iter().map(|v| v.id).filter(|id| *id > 0).collect();
    if available.is_empty() { return false; } // progressive-only result: keep as served
    let target = if available.contains(&requested_qn) { requested_qn } else {
        match available.iter().copied().filter(|id| *id <= requested_qn).max() { Some(id) => id, None => *available.iter().max().unwrap_or(&requested_qn) }
    };
    info.videos.retain(|v| v.id == target);
    info.quality = target;
    true
}

/// Parse one playurl payload (DASH preferred, durl fallback) shared by PGC episodes.
pub(crate) fn parse_play_data(d: &Value, requested_qn: u32) -> PlayInfo {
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
        progressive.push(StreamInfo { url: base, backup_urls: backups, codecs: "progressive".into(), codecid: 0, mime_type: "video/mp4".into(), width: 0, height: 0, bandwidth: 0, id: requested_qn, frame_rate: String::new() });
    }
    let quality = normalize_quality(quality, &videos);
    let served_tiers = served_tier_snapshot(&videos, &accept_quality, &accept_desc);
    PlayInfo { quality, accept_quality, accept_desc, videos, audios, progressive, served_tiers }
}

/// Frame rate of a DASH variant as a comparable number. Accepts plain numbers ("29.970", "60") and
/// rational strings ("30000/1001"); invalid or non-positive values become 0 so they sort last.
pub(crate) fn parse_frame_rate(raw: &str) -> f64 {
    let text = raw.trim();
    if text.is_empty() { return 0.0; }
    if let Some((a, b)) = text.split_once('/') {
        let (Ok(a), Ok(b)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) else { return 0.0; };
        return if a > 0.0 && b > 0.0 { a / b } else { 0.0 };
    }
    match text.parse::<f64>() { Ok(n) if n.is_finite() && n > 0.0 => n, _ => 0.0 }
}
/// Distinct DASH tiers present in one raw playurl response, highest id first, labelled from the
/// server's advertised description when it matches, otherwise from the canonical labels.
pub(crate) fn served_tier_snapshot(videos: &[StreamInfo], accept_quality: &[u32], accept_desc: &[String]) -> Vec<ServedTier> {
    let mut out: Vec<ServedTier> = Vec::new();
    for v in videos {
        if v.id == 0 { continue; }
        // The same tier is usually offered in several codecs; keep the best variant as the tier's representative,
        // using the same priority as playback: frame rate first, then geometry area, then bitrate.
        if let Some(existing) = out.iter_mut().find(|o| o.qn == v.id) {
            let existing_key = (parse_frame_rate(&existing.frame_rate), existing.width as u64 * existing.height as u64, existing.bandwidth);
            let candidate_key = (parse_frame_rate(&v.frame_rate), v.width as u64 * v.height as u64, v.bandwidth);
            if candidate_key > existing_key { existing.width = v.width; existing.height = v.height; existing.bandwidth = v.bandwidth; existing.frame_rate = v.frame_rate.clone(); }
            continue;
        }
        let label = accept_quality.iter().position(|q| *q == v.id).and_then(|i| accept_desc.get(i).cloned()).unwrap_or_else(|| quality_label(v.id));
        out.push(ServedTier { qn: v.id, label, width: v.width, height: v.height, bandwidth: v.bandwidth, frame_rate: v.frame_rate.clone() });
    }
    out.sort_by(|a, b| b.qn.cmp(&a.qn));
    out
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ViewPoint { pub kind: u32, pub from_sec: u64, pub to_sec: u64, pub content: String, pub img_url: String }

/// Parse `data.view_points[]` from `/x/player/wbi/v2`. Keep only rows with a non-empty title and
/// `to > from` (Bilibili occasionally emits zero-length or sentinel `to = -1` rows). `kind` maps
/// the API `type`: 2 is a chapter (`from`/`to` seconds), 1 is a high-energy highlight point.
pub(crate) fn parse_view_points(v: &Value) -> Vec<ViewPoint> {
    let arr = v.pointer("/data/view_points").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for p in arr {
        let kind = p.get("type").and_then(Value::as_u64).unwrap_or(0) as u32;
        let from = p.get("from").and_then(Value::as_f64).unwrap_or(-1.0);
        let to = p.get("to").and_then(Value::as_f64).unwrap_or(-1.0);
        let content = p.get("content").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if content.is_empty() || from < 0.0 || to <= from { continue; }
        let img = p.get("imgUrl").and_then(Value::as_str).unwrap_or("");
        let img_url = if let Some(rest) = img.strip_prefix("//") { format!("https://{rest}") } else { img.replace("http://", "https://") };
        out.push(ViewPoint { kind, from_sec: from.round() as u64, to_sec: to.round() as u64, content, img_url });
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleInfo { pub lan: String, pub lan_doc: String, pub url: String }

fn clean_title(s: &str) -> String { s.replace("<em class=\"keyword\">", "").replace("</em>", "").replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">") }

/// Canonical Bilibili quality labels for ids that may be advertised without a description.
fn quality_label(qn: u32) -> String {
    match qn {
        127 => "超高清 8K",
        126 => "杜比视界",
        125 => "真彩 HDR",
        120 => "超清 4K",
        116 => "高清 1080P60",
        112 => "高清 1080P+",
        80 => "高清 1080P",
        74 => "高清 720P60",
        64 => "高清 720P",
        32 => "清晰 480P",
        16 => "流畅 360P",
        other => return format!("Q{other}"),
    }.to_string()
}

/// `quality` reported by the player must be a stream that was actually returned.
/// `data.quality` only echoes the requested tier (or a tariff default), so when DASH
/// streams exist the effective quality is simply the highest served video id; when only
/// progressive streams exist the server's quality is kept as-is.
fn normalize_quality(server_quality: u32, videos: &[StreamInfo]) -> u32 {
    match videos.iter().map(|v| v.id).max() { Some(best) if best > 0 => best, _ => server_quality }
}

fn video_to_item(v: &Value) -> Option<MediaItem> {
    let bvid = v.get("bvid").and_then(Value::as_str).filter(|s| !s.trim().is_empty())?.trim().to_string();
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

/// Normalize a video-search response. Bilibili omits `next` or returns an empty result array on
/// the last page; either ends pagination. If `next` is a newer signed cursor instead of a small
/// page number, do not guess it: page N+1 is safe only when the server's next value is N+1.
fn parse_search_page(v: &Value, requested: u32, page_size: u32) -> SearchPage {
    let d = v.get("data");
    let items: Vec<MediaItem> = d.and_then(|x| x.get("result")).and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(search_result_to_item).collect();
    let total = d.and_then(|x| x.get("numResults")).and_then(Value::as_u64).unwrap_or(items.len() as u64).min(u32::MAX as u64) as u32;
    let total_pages = d.and_then(|x| x.get("numPages")).and_then(Value::as_u64).unwrap_or(0).min(u32::MAX as u64) as u32;
    let server_page = d.and_then(|x| x.get("page")).and_then(Value::as_u64).filter(|p| *p > 0).unwrap_or(requested as u64) as u32;
    let size = d.and_then(|x| x.get("pagesize")).and_then(Value::as_u64).filter(|p| *p > 0).unwrap_or(page_size as u64) as u32;
    let next = d.and_then(|x| x.get("next"));
    let next_page = next.and_then(|n| n.as_u64().or_else(|| n.as_str().and_then(|s| s.parse().ok())))
        .filter(|n| *n == server_page as u64 + 1 && *n <= total_pages as u64)
        .map(|n| n as u32)
        .filter(|_| !items.is_empty());
    SearchPage { items, page: server_page, page_size: size, total, total_pages, next_page }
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
struct ProxyEntry { urls: Vec<String>, referer: String, cookie: String }

/// Handle to the running loopback media proxy.
#[derive(Clone)]
pub struct MediaProxy { pub base_url: String, state: ProxyState }

impl MediaProxy {
    /// Register an upstream URL and return a local proxy URL usable by the WebView.
    pub fn register(&self, url: &str) -> String { self.register_with(url, REFERER, "") }
    /// Register with explicit Referer and Cookie header (e.g. NetEase CDN or Bilibili stream).
    pub fn register_with(&self, url: &str, referer: &str, cookie: &str) -> String {
        self.register_failover(url, &[], referer, cookie)
    }
    /// Register a primary stream URL plus ordered CDN mirrors returned by the provider.
    /// mpv/WebView only see one loopback URL; the proxy can retry the same byte range on a mirror
    /// when a particular CDN edge rejects or drops the request (observed as intermittent 403s).
    pub fn register_failover(&self, primary: &str, backups: &[String], referer: &str, cookie: &str) -> String {
        let token = format!("{:x}", self.state.counter.fetch_add(1, Ordering::Relaxed));
        let mut entries = self.state.entries.lock().unwrap();
        if entries.len() > 2048 { entries.clear(); }
        let mut urls = Vec::new();
        for u in std::iter::once(primary).chain(backups.iter().map(String::as_str)) {
            let u = u.trim(); if !u.is_empty() && !urls.iter().any(|x: &String| x == u) { urls.push(u.to_string()); }
        }
        entries.insert(token.clone(), ProxyEntry { urls, referer: referer.to_string(), cookie: cookie.to_string() });
        format!("{}/stream/{token}", self.base_url)
    }
}

fn upstream_request(client: &Client, entry: &ProxyEntry, url: &str, range: Option<&str>) -> reqwest::RequestBuilder {
    let mut req = client.get(url).header("Referer", &entry.referer).header("User-Agent", UA).header("Origin", "https://www.bilibili.com");
    if !entry.cookie.is_empty() { req = req.header("Cookie", &entry.cookie); }
    if let Some(r) = range { req = req.header("Range", r); }
    req
}

/// A CDN can reject a single edge request while a mirror still serves the same stream. Retry
/// auth/rate-limit/server failures and transport errors on backup URLs with the identical Range.
fn should_try_next_cdn(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 401 | 403 | 408 | 425 | 429 | 500..=599)
}

async fn proxy_stream(State(state): State<ProxyState>, Path(token): Path<String>, headers: HeaderMap) -> Response {
    let Some(entry) = state.entries.lock().unwrap().get(&token).cloned() else { return Response::builder().status(StatusCode::NOT_FOUND).body(Body::from("unknown stream")).unwrap(); };
    if entry.urls.is_empty() { return Response::builder().status(StatusCode::BAD_GATEWAY).body(Body::from("no upstream url")).unwrap(); }
    let range = headers.get(header::RANGE).and_then(|r| r.to_str().ok());
    let mut last_error: Option<String> = None;
    let mut last_status: Option<StatusCode> = None;
    let mut chosen = None;
    for url in &entry.urls {
        match upstream_request(&state.http, &entry, url, range).send().await {
            Ok(upstream) => {
                let status = upstream.status();
                if should_try_next_cdn(status) { last_status = Some(StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY)); last_error = None; continue; }
                chosen = Some(upstream); break;
            }
            Err(e) => { last_error = Some(format!("upstream error: {e}")); }
        }
    }
    let Some(upstream) = chosen else {
        let status = last_status.unwrap_or(StatusCode::BAD_GATEWAY);
        let body = last_error.unwrap_or_else(|| "all upstream CDN mirrors refused the request".into());
        return Response::builder().status(status).body(Body::from(body)).unwrap();
    };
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
        pictures: comment_picture_urls(r),
    }
}

/// Extract Bilibili comment pictures (`content.pictures[].img_src`) as https URLs, ignoring malformed
/// or duplicate entries. Bilibili sometimes returns protocol-relative or http URLs; both are upgraded.
fn comment_picture_urls(r: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in r.pointer("/content/pictures").and_then(Value::as_array).cloned().unwrap_or_default() {
        let raw = p.get("img_src").and_then(Value::as_str).unwrap_or("").trim();
        if raw.is_empty() { continue; }
        let url = if let Some(rest) = raw.strip_prefix("//") { format!("https://{rest}") } else if let Some(rest) = raw.strip_prefix("http://") { format!("https://{rest}") } else { raw.to_string() };
        if !url.starts_with("https://") || url.contains(char::is_whitespace) { continue; }
        if !out.iter().any(|x| x == &url) { out.push(url); }
    }
    out
}

/// Parse a reply-thread page. Bilibili can return fewer than 20 replies even when more pages exist
/// (and may omit `replies` entirely on the last page), so termination uses the server's page
/// position/size against the total, not the length of the current response or a hard page cap.
fn parse_reply_page(v: &Value, requested: u32) -> CommentPage {
    let d = v.get("data").cloned().unwrap_or(Value::Null);
    let replies = d.get("replies").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(reply_to_comment).collect::<Vec<_>>();
    let page = d.get("page");
    let total = page.and_then(|p| p.get("count")).and_then(Value::as_u64)
        .or_else(|| d.pointer("/root/rcount").and_then(Value::as_u64))
        .unwrap_or(replies.len() as u64) as u32;
    let num = page.and_then(|p| p.get("num")).and_then(Value::as_u64).filter(|n| *n > 0).unwrap_or(requested as u64);
    let size = page.and_then(|p| p.get("size")).and_then(Value::as_u64).unwrap_or(20);
    let more = !replies.is_empty() && size > 0 && num.saturating_mul(size) < total as u64;
    CommentPage { hot: vec![], replies, total, more, cursor: if more { requested.saturating_add(1).to_string() } else { String::new() } }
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

    #[test]
    fn search_pages_expose_real_server_cursor_and_stop_on_last_or_empty_page() {
        let body = json!({"code": 0, "data": {
            "page": 1, "pagesize": 24, "numResults": 1000, "numPages": 42, "next": 2,
            "result": [{"bvid": "BV1one", "title": "<em class=\"keyword\">晴天</em>", "duration": "03:33", "author": "A"}]
        }});
        let first = parse_search_page(&body, 1, 24);
        assert_eq!((first.page, first.page_size, first.total, first.total_pages), (1, 24, 1000, 42));
        assert_eq!(first.next_page, Some(2));
        assert_eq!(first.items.len(), 1);
        assert_eq!(first.items[0].id, "bili:BV1one");
        assert_eq!(first.items[0].title, "晴天");
        // The last reported page has no next cursor even if the field were stale.
        let last = parse_search_page(&json!({"data": {"page": 42, "pagesize": 24, "numResults": 1000, "numPages": 42, "next": 43, "result": [{"bvid": "BVlast"}]}}), 42, 24);
        assert_eq!(last.next_page, None);
        // Empty result rows end pagination even when metadata claims more pages.
        let empty = parse_search_page(&json!({"data": {"page": 2, "pagesize": 24, "numResults": 1000, "numPages": 42, "next": 3, "result": []}}), 2, 24);
        assert!(empty.next_page.is_none() && empty.items.is_empty());
        // Missing/opaque next cursors must not be guessed as page+1.
        let opaque = parse_search_page(&json!({"data": {"page": 2, "pagesize": 24, "numResults": 60, "numPages": 3, "next": "opaque-token", "result": [{"bvid": "BVopaque"}]}}), 2, 24);
        assert_eq!(opaque.next_page, None);
        // A short or invalid row does not produce a fake video; absent counts stay bounded/zero.
        let sparse = parse_search_page(&json!({"data": {"result": [{"title": "no id"}, {"bvid": "BVok"}], "numResults": 18446744073709551615u64}}), 1, 24);
        assert_eq!(sparse.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["bili:BVok"]);
        assert_eq!(sparse.total, u32::MAX);
        assert_eq!((sparse.page, sparse.page_size, sparse.next_page), (1, 24, None));
    }

    #[test]
    fn user_videos_pages_use_data_page_count_and_never_invent_next_on_empty_or_last() {
        let first = parse_user_videos_page(&json!({"data": {"page": {"pn": 1, "ps": 24, "count": 64}, "list": {"vlist": [
            {"bvid": "BV1", "title": "作品1", "author": "UP甲", "length": "03:21", "play": 15000, "pic": "//i0.hdslb.com/bfs/archive/a.jpg"},
            {"bvid": "", "title": "缺ID的行"},
            {"title": "只有标题没有ID"}
        ]}}}), 123, 1, 24);
        assert_eq!((first.page, first.page_size, first.total, first.total_pages), (1, 24, 64, 3));
        assert_eq!(first.next_page, Some(2));
        assert_eq!(first.items.len(), 1, "rows without a bvid are dropped, not fabricated");
        assert_eq!(first.items[0].id, "bili:BV1");
        assert_eq!(first.items[0].duration_ms, 201_000);
        assert_eq!(first.items[0].subtitle, "UP甲");
        assert_eq!(first.items[0].cover_url.as_deref(), Some("https://i0.hdslb.com/bfs/archive/a.jpg"));
        assert_eq!(first.items[0].artists[0].id.as_deref(), Some("123"));
        // Exact multiple: count=48 -> pages=2; page 2 is last with no next.
        let last = parse_user_videos_page(&json!({"data": {"page": {"pn": 2, "ps": 24, "count": 48}, "list": {"vlist": [{"bvid": "BVlast"}]}}}), 123, 2, 24);
        assert_eq!((last.total_pages, last.next_page), (2, None));
        // Missing count falls back to page_size length; an empty page never offers another page.
        let rows24: Vec<Value> = (0..24).map(|i| json!({"bvid": format!("BV{i}")})).collect();
        let noCountFull = parse_user_videos_page(&json!({"data": {"page": {"pn": 1, "ps": 24}, "list": {"vlist": rows24}}}), 123, 1, 24);
        assert_eq!((noCountFull.next_page, noCountFull.total), (Some(2), 0));
        let noCountOne = parse_user_videos_page(&json!({"data": {"page": {"pn": 1}, "list": {"vlist": [{"bvid": "BVx"}]}}}), 123, 1, 24);
        assert_eq!(noCountOne.next_page, None);
        let empty = parse_user_videos_page(&json!({"data": {"page": {"pn": 1, "ps": 24, "count": 0}, "list": {"vlist": []}}}), 123, 1, 24);
        assert_eq!((empty.items.len(), empty.total_pages, empty.next_page), (0, 0, None));
    }

    fn stream(id: u32, mime: &str) -> StreamInfo { StreamInfo { url: format!("https://cdn/{id}.m4s"), backup_urls: vec![], codecs: "avc1".into(), codecid: 7, mime_type: mime.into(), width: 0, height: 0, bandwidth: 1, id, frame_rate: "30".into() } }

    #[test]
    fn playurl_requests_full_web_ladder_without_preview_flag() {
        let url = playurl_url("BV1test", 123, 127);
        assert!(url.contains("fnval=4048") && url.contains("fourk=1") && url.contains("platform=pc"));
        assert!(!url.contains("try_look=1"));
    }

    #[test]
    fn quality_is_only_the_streams_actually_served() {
        // The tariff advertises 112 (1080P+) but the session only serves 80/64/32/16.
        let served = vec![stream(80, "video/mp4"), stream(64, "video/mp4"), stream(32, "video/mp4"), stream(16, "video/mp4")];
        assert_eq!(normalize_quality(112, &served), 80);
        assert_eq!(normalize_quality(0, &served), 80);
        // Only progressive (no DASH video) keeps the server's quality untouched.
        assert_eq!(normalize_quality(64, &[]), 64);
        // A 4K/HDR capable session that really receives those ids is exposed honestly.
        let wide = vec![stream(127, "video/mp4"), stream(126, "video/mp4"), stream(120, "video/mp4"), stream(80, "video/mp4")];
        assert_eq!(normalize_quality(120, &wide), 127);
        // Capped playlists must be filtered before normalization so the reported tier matches playback.
        let mut capped = wide.clone(); capped.retain(|v| v.id <= 80);
        assert_eq!(normalize_quality(120, &capped), 80);
        assert_eq!(quality_label(127), "超高清 8K"); assert_eq!(quality_label(120), "超清 4K"); assert_eq!(quality_label(112), "高清 1080P+"); assert_eq!(quality_label(999), "Q999");
    }

    #[test]
    fn served_tier_snapshot_keeps_all_delivered_tiers_with_real_geometry() {
        // Same story: tariff advertises up to 4K but the anonymous response only carries 1080P and below.
        // The snapshot records exactly what arrived (distinct ids, highest-bitrate codec variant per id),
        // so a stale low ceiling or a missing login can be diagnosed without trusting `accept_quality`.
        let mut v1080h = stream(80, "video/mp4"); v1080h.width = 1920; v1080h.height = 1080; v1080h.bandwidth = 4111160; v1080h.frame_rate = "30".into();
        let mut v1080a = stream(80, "video/mp4"); v1080a.width = 1920; v1080a.height = 1080; v1080a.bandwidth = 2265742;
        let mut v480 = stream(32, "video/mp4"); v480.width = 852; v480.height = 480; v480.bandwidth = 811648;
        let snaps = served_tier_snapshot(&[v480.clone(), v1080h.clone(), v1080a, v1080h.clone()], &[120, 116, 80, 32], &["超清 4K".into(), "高清 1080P60".into(), "高清 1080P".into(), "清晰 480P".into()]);
        assert_eq!(snaps.iter().map(|t| t.qn).collect::<Vec<_>>(), vec![80, 32]);
        assert_eq!((snaps[0].width, snaps[0].height, snaps[0].frame_rate.as_str()), (1920, 1080, "30"));
        assert!(snaps[0].bandwidth >= 2_265_742);
        assert_eq!(snaps[0].label, "高清 1080P");
        assert_eq!(snaps[1].label, "清晰 480P");
        assert!(served_tier_snapshot(&[], &[120], &[]).is_empty());
        // A real 4K+ delivery is preserved as such, including the full ladder that arrived.
        let mut v4k = stream(120, "video/mp4"); v4k.width = 3840; v4k.height = 2160; v4k.bandwidth = 25_000_000; v4k.frame_rate = "60".into();
        let wide = served_tier_snapshot(&[v1080h, v4k], &[120, 80], &["超清 4K".into(), "高清 1080P".into()]);
        assert_eq!(wide.iter().map(|t| t.qn).collect::<Vec<_>>(), vec![120, 80]);
        assert_eq!((wide[0].label.as_str(), wide[0].width, wide[0].height), ("超清 4K", 3840, 2160));
    }

    #[test]
    fn served_tier_snapshot_prefers_higher_frame_rate_variant_within_one_tier() {
        // Same qn can carry several encodings/frame rates. The tier representative must follow playback priority:
        // higher frame rate first, then larger geometry, then bitrate (not bitrate alone).
        let mut slow = stream(80, "video/mp4"); slow.width = 1920; slow.height = 1080; slow.bandwidth = 9_000_000; slow.frame_rate = "30".into();
        let mut fast = stream(80, "video/mp4"); fast.width = 1920; fast.height = 1080; fast.bandwidth = 4_000_000; fast.frame_rate = "60".into();
        let snaps = served_tier_snapshot(&[slow.clone(), fast.clone()], &[80], &["高清 1080P".into()]);
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].frame_rate, "60");
        assert_eq!(snaps[0].bandwidth, 4_000_000);
        // Order of delivery must not matter.
        let reversed = served_tier_snapshot(&[fast, slow], &[80], &[]);
        assert_eq!((reversed[0].frame_rate.as_str(), reversed[0].bandwidth), ("60", 4_000_000));
        // Equal frame rate: larger geometry then higher bitrate wins.
        let mut uhd = stream(120, "video/mp4"); uhd.width = 3840; uhd.height = 2160; uhd.bandwidth = 3_000_000; uhd.frame_rate = "60".into();
        let mut fhd = stream(120, "video/mp4"); fhd.width = 1920; fhd.height = 1080; fhd.bandwidth = 8_000_000; fhd.frame_rate = "60".into();
        let s = served_tier_snapshot(&[fhd.clone(), uhd.clone()], &[120], &[]);
        assert_eq!((s[0].width, s[0].height, s[0].bandwidth), (3840, 2160, 3_000_000));
        // Rational fps parsing and invalid values.
        assert!((parse_frame_rate("30000/1001") - 29.97002997).abs() < 1e-4);
        assert_eq!(parse_frame_rate("60"), 60.0);
        assert_eq!(parse_frame_rate("abc"), 0.0);
        assert_eq!(parse_frame_rate("-1"), 0.0);
        assert_eq!(parse_frame_rate(""), 0.0);
        let mut bad = stream(80, "video/mp4"); bad.bandwidth = 99_000_000; bad.frame_rate = "".into();
        let mut good = stream(80, "video/mp4"); good.bandwidth = 2_000_000; good.frame_rate = "29.970".into();
        let r = served_tier_snapshot(&[bad, good], &[80], &[]);
        assert_eq!((r[0].frame_rate.as_str(), r[0].bandwidth), ("29.970", 2_000_000));
    }

    #[test]
    fn choosing_a_lower_quality_narrows_the_served_dash_ladder() {
        let mut info = PlayInfo { quality: 80, accept_quality: vec![80,64,32,16], accept_desc: vec![], videos: vec![stream(80,"video/mp4"),stream(64,"video/mp4"),stream(32,"video/mp4"),stream(16,"video/mp4")], audios: vec![], progressive: vec![], served_tiers: vec![] };
        assert!(BilibiliClient::select_dash_quality(&mut info, 64));
        assert_eq!(info.quality, 64); assert_eq!(info.videos.len(), 1); assert_eq!(info.videos[0].id, 64);
        // Server serves a full ladder even when only qn=64 was requested: the chosen tier is selected.
        let mut chosen = PlayInfo { quality: 64, accept_quality: vec![80,64], accept_desc: vec![], videos: vec![stream(80,"video/mp4"),stream(64,"video/mp4")], audios: vec![], progressive: vec![], served_tiers: vec![] };
        assert!(BilibiliClient::select_dash_quality(&mut chosen, 64)); assert_eq!(chosen.quality, 64); assert_eq!(chosen.videos.len(), 1);
        // Missing exact tier: fall back to the nearest lower served tier, not a higher one.
        let mut missing = PlayInfo { quality: 80, accept_quality: vec![80,64], accept_desc: vec![], videos: vec![stream(80,"video/mp4"),stream(64,"video/mp4")], audios: vec![], progressive: vec![], served_tiers: vec![] };
        // 32 is absent, so it must not claim to be playing 32 or silently pick the higher 80.
        assert!(!BilibiliClient::select_dash_quality(&mut missing, 32));
        let mut nearest = PlayInfo { quality: 80, accept_quality: vec![80,64,32], accept_desc: vec![], videos: vec![stream(80,"video/mp4"),stream(64,"video/mp4"),stream(32,"video/mp4")], audios: vec![], progressive: vec![], served_tiers: vec![] };
        assert!(BilibiliClient::select_dash_quality(&mut nearest, 48)); assert_eq!(nearest.quality, 32); assert_eq!(nearest.videos.len(), 1); assert_eq!(nearest.videos[0].id, 32);
        // Nothing at or below the request: caller is told it was not served.
        let mut tooLow = PlayInfo { quality: 80, accept_quality: vec![80], accept_desc: vec![], videos: vec![stream(80,"video/mp4")], audios: vec![], progressive: vec![], served_tiers: vec![] };
        assert!(!BilibiliClient::select_dash_quality(&mut tooLow, 16)); assert_eq!(tooLow.videos.len(), 1);
        // Progressive-only results are left untouched.
        let mut prog = PlayInfo { quality: 32, accept_quality: vec![32], accept_desc: vec![], videos: vec![], audios: vec![], progressive: vec![stream(32,"video/mp4")], served_tiers: vec![] };
        assert!(BilibiliClient::select_dash_quality(&mut prog, 32)); assert_eq!(prog.quality, 32); assert_eq!(prog.progressive.len(), 1);
    }

    #[test]
    fn view_points_parse_chapters_and_skip_invalid_rows() {
        let v = json!({"code": 0, "data": {"view_points": [
            {"type": 2, "from": 0, "to": 62, "content": "一个草根", "imgUrl": "http://i0.hdslb.com/bfs/vchapter/44659182796_0.jpg"},
            {"type": 2, "from": 62, "to": 149, "content": "一个童星", "imgUrl": "//i0.hdslb.com/x.jpg"},
            {"type": 1, "from": 12.4, "to": 20.6, "content": "高能看点"},
            {"type": 2, "from": 100, "to": 100, "content": "零时长"},
            {"type": 2, "from": 100, "to": -1, "content": "非法结束"},
            {"type": 2, "from": -5, "to": 30, "content": "负起点"},
            {"type": 2, "from": 10, "to": 20, "content": "   "}
        ]}});
        let pts = parse_view_points(&v);
        assert_eq!(pts.len(), 3);
        assert_eq!(pts[0], ViewPoint { kind: 2, from_sec: 0, to_sec: 62, content: "一个草根".into(), img_url: "https://i0.hdslb.com/bfs/vchapter/44659182796_0.jpg".into() });
        assert_eq!(pts[1].img_url, "https://i0.hdslb.com/x.jpg");
        assert_eq!((pts[2].kind, pts[2].from_sec, pts[2].to_sec), (1, 12, 21));
        assert!(parse_view_points(&json!({"data": {"view_points": null}})).is_empty());
        assert!(parse_view_points(&json!({"data": {}})).is_empty());
    }

    #[test]
    fn popular_pages_use_no_more_and_empty_rows_to_terminate() {
        let rows = |n: usize| -> Vec<Value> { (0..n).map(|i| json!({"bvid": format!("BV{i}"), "title": format!("热门{i}"), "owner": {"name": "UP", "mid": 7}, "duration": 120, "stat": {"view": 15000}})).collect() };
        let first = parse_popular_page(&json!({"data": {"list": rows(24), "no_more": false}}), 1, 24);
        assert_eq!(first.items.len(), 24);
        assert_eq!((first.page, first.page_size, first.no_more, first.next_page), (1, 24, false, Some(2)));
        // Server says no_more: stop even on a full page.
        let end = parse_popular_page(&json!({"data": {"list": rows(24), "no_more": true}}), 2, 24);
        assert_eq!((end.no_more, end.next_page), (true, None));
        // Short page also ends pagination; empty list ends it even when no_more is stale false.
        let short = parse_popular_page(&json!({"data": {"list": rows(10), "no_more": false}}), 3, 24);
        assert_eq!(short.next_page, None);
        let empty = parse_popular_page(&json!({"data": {"list": [], "no_more": false}}), 40, 24);
        assert!(empty.items.is_empty() && empty.next_page.is_none());
        // Missing no_more is treated as not-at-end for a full page, as server omits it on some responses.
        let missing = parse_popular_page(&json!({"data": {"list": rows(24)}}), 1, 24);
        assert_eq!(missing.next_page, Some(2));
    }

    #[test]
    fn ranking_items_keep_owner_metadata_and_view_count_for_category_charts() {
        let v = json!({"data": {"list": [
            {"bvid": "BVrank1", "title": "音乐榜第一", "owner": {"name": "UP甲", "mid": 42}, "duration": 181, "stat": {"view": 123456}, "pic": "//i0.hdslb.com/x.jpg", "tname": "音乐"},
            {"bvid": "", "title": "缺BV"}
        ]}});
        let items: Vec<MediaItem> = v.pointer("/data/list").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(video_to_item).collect();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "bili:BVrank1");
        assert_eq!(items[0].subtitle, "UP甲");
        assert!(items[0].badges.iter().any(|b| b == "12.3万"), "badges: {:?}", items[0].badges);
    }

    #[test]
    fn favorite_items_pages_follow_has_more_and_media_count() {
        let rows = |n: usize| -> Vec<Value> { (0..n).map(|i| json!({"bvid": format!("BVfav{i}"), "title": format!("收藏{i}"), "upper": {"mid": 5, "name": "UP"}, "cover": "http://i0.hdslb.com/c.jpg", "duration": 60, "cnt_info": {"play": 123456}, "ugc": {"first_cid": 777}})).collect() };
        let first = parse_favorite_items_page(&json!({"data": {"info": {"media_count": 31}, "has_more": true, "medias": rows(20)}}), 1, 20);
        assert_eq!((first.page, first.page_size, first.has_more, first.total, first.next_page), (1, 20, true, 31, Some(2)));
        assert_eq!(first.items.len(), 20);
        assert_eq!(first.items[0].cid, Some(777));
        assert!(first.items[0].badges.contains(&"12.3万".to_string()), "badges: {:?}", first.items[0].badges);
        assert_eq!(first.items[0].cover_url.as_deref(), Some("https://i0.hdslb.com/c.jpg"));
        let last = parse_favorite_items_page(&json!({"data": {"info": {"media_count": 31}, "has_more": false, "medias": rows(11)}}), 2, 20);
        assert_eq!((last.has_more, last.next_page, last.items.len()), (false, None, 11));
        // Empty page with stale has_more=true still terminates; missing BV rows are skipped.
        let empty = parse_favorite_items_page(&json!({"data": {"has_more": true, "medias": []}}), 3, 20);
        assert!(empty.next_page.is_none() && empty.items.is_empty());
        let bad = parse_favorite_items_page(&json!({"data": {"has_more": true, "medias": [{"bvid": "", "title": "no id"}, {"bvid": "BVok"}]}}), 1, 20);
        assert_eq!(bad.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["bili:BVok"]);
        assert_eq!(bad.next_page, Some(2));
    }

    #[tokio::test]
    async fn media_proxy_falls_back_to_mirror_only_for_retryable_failures_and_keeps_range() {
        use axum::http::StatusCode;
        assert!(should_try_next_cdn(StatusCode::FORBIDDEN));
        assert!(should_try_next_cdn(StatusCode::TOO_MANY_REQUESTS));
        assert!(should_try_next_cdn(StatusCode::BAD_GATEWAY));
        assert!(!should_try_next_cdn(StatusCode::NOT_FOUND));
        assert!(!should_try_next_cdn(StatusCode::RANGE_NOT_SATISFIABLE));
        assert!(!should_try_next_cdn(StatusCode::OK));
        // Two local HTTP origins: the primary rejects with 403, the mirror returns distinct bytes and records Range.
        let mirror = Router::new().route("/mirror", get(|headers: HeaderMap| async move {
            (StatusCode::PARTIAL_CONTENT, [(header::CONTENT_RANGE, "bytes 10-14/20"), (header::CACHE_CONTROL, "no-store")], format!("mirror:{}", headers.get(header::RANGE).and_then(|r| r.to_str().ok()).unwrap_or("no-range")))
        }));
        let ml = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let ma = ml.local_addr().unwrap();
        tokio::spawn(async move { let _ = axum::serve(ml, mirror).await; });
        let primary = Router::new().route("/primary", get(|| async { (StatusCode::FORBIDDEN, "blocked") }));
        let pl = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let pa = pl.local_addr().unwrap();
        tokio::spawn(async move { let _ = axum::serve(pl, primary).await; });
        let state = ProxyState { entries: Arc::new(Mutex::new(HashMap::new())), http: Client::builder().timeout(Duration::from_secs(5)).build().unwrap(), counter: Arc::new(AtomicU64::new(1)) };
        let proxy = MediaProxy { base_url: "http://127.0.0.1".into(), state: state.clone() };
        let local = proxy.register_failover(&format!("http://{pa}/primary"), &[format!("http://{ma}/mirror"), format!("http://{ma}/mirror")], "https://www.bilibili.com/", "");
        let token = local.rsplit('/').next().unwrap().to_string();
        assert_eq!(state.entries.lock().unwrap()[&token].urls.len(), 2, "duplicate mirrors should not be retried");
        let response = proxy_stream(State(state.clone()), Path(token.clone()), HeaderMap::new()).await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(response.headers().get(header::CONTENT_RANGE).unwrap(), "bytes 10-14/20");
        let mut range = HeaderMap::new(); range.insert(header::RANGE, "bytes=10-14".parse().unwrap());
        let response = proxy_stream(State(state.clone()), Path(token.clone()), range).await;
        let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(&bytes[..], b"mirror:bytes=10-14");
        // Every mirror refused: surface an error, never a fake success.
        let failed = proxy.register_failover(&format!("http://{pa}/primary"), &[], "https://www.bilibili.com/", "");
        let response = proxy_stream(State(state), Path(failed.rsplit('/').next().unwrap().to_string()), HeaderMap::new()).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn comment_pictures_are_upgraded_deduped_and_sanitised() {
        let row = json!({"content":{"pictures":[{"img_src":"http://i0.hdslb.com/a.jpg"},{"img_src":"//i0.hdslb.com/b.png"},{"img_src":"https://i0.hdslb.com/a.jpg"},{"img_src":"https://i0.hdslb.com/a b.jpg"},{"img_src":"ftp://i0.hdslb.com/c.png"},{}]}});
        assert_eq!(comment_picture_urls(&row), vec!["https://i0.hdslb.com/a.jpg".to_string(), "https://i0.hdslb.com/b.png".to_string()]);
        assert!(comment_picture_urls(&json!({"content":{"message":"only text"}})).is_empty());
        assert!(comment_picture_urls(&json!({"content":{"pictures":"not-array"}})).is_empty());
    }

    #[test]
    fn comment_pages_keep_reply_metadata_and_pagination() {
        let hot = json!({"code":0,"data":{"hots":[{"rpid":12,"member":{"uname":"热评用户","avatar":"//face"},"content":{"message":"hot body"},"like":321,"action":1,"ctime":1700000000,"rcount":6,"reply_control":{"location":"IP属地：广东"}}],"replies":null,"cursor":{"all_count":7496,"is_end":false,"next":2}}});
        let page = parse_comment_page(&hot);
        assert_eq!(page.hot.len(), 1); let h = &page.hot[0];
        assert_eq!((h.id, h.user.as_str(), h.content.as_str(), h.liked, h.liked_self, h.replies, h.location.as_str()), (12, "热评用户", "hot body", 321, true, 6, "广东"));
        assert_eq!(h.time_ms, 1700000000000);
        assert!(page.replies.is_empty() && page.more && page.cursor == "2" && page.total == 7496);
        // Last page: is_end stops pagination.
        let end = json!({"code":0,"data":{"replies":[{"rpid":13,"member":{"uname":"u"},"content":{"message":"last"}}],"cursor":{"all_count":2,"is_end":true,"next":0}}});
        let p2 = parse_comment_page(&end); assert_eq!(p2.replies.len(), 1); assert!(!p2.more); assert_eq!(p2.total, 2); assert!(p2.hot.is_empty());
        // Missing cursor arrays must not panic and yield an empty page.
        let empty = parse_comment_page(&json!({"code":0,"data":{}}));
        assert!(empty.hot.is_empty() && empty.replies.is_empty() && !empty.more && empty.total == 0);
        // Pictures: http/protocol-relative upgraded to https, blanks/malformed/deduped rows handled; hostile schemes are not upgraded.
        let with_pics = parse_comment_page(&json!({"code":0,"data":{"replies":[{"rpid":21,"member":{"uname":"pic"},"content":{"message":"看图","pictures":[{"img_src":"http://i0.hdslb.com/bfs/new_dyn/a.jpg","img_width":1280},{"img_src":"//i0.hdslb.com/bfs/new_dyn/b.png"},{"img_src":"https://i0.hdslb.com/bfs/new_dyn/a.jpg"},{"img_src":"   "},{"img_src":"javascript:alert(1)"},{"width":10},{"img_src":"https://i0.hdslb.com/bfs/new_dyn/bad url.jpg"}]}}]}}));
        assert_eq!(with_pics.replies.len(), 1);
        assert_eq!(with_pics.replies[0].pictures, vec!["https://i0.hdslb.com/bfs/new_dyn/a.jpg".to_string(), "https://i0.hdslb.com/bfs/new_dyn/b.png".to_string()]);
        // Old responses without pictures (or without content.pictures) still deserialize with an empty list.
        let legacy = parse_comment_page(&json!({"code":0,"data":{"replies":[{"rpid":22,"content":{"message":"无图"}},{"rpid":23,"content":{"message":"null pics","pictures":null}}]}}));
        assert!(legacy.replies.iter().all(|c| c.pictures.is_empty()));
        let restored: CommentReply = serde_json::from_value(json!({"id":3,"user":"a","avatar":"","content":"old","liked":0,"likedSelf":false,"timeMs":0,"location":"","replies":0,"isUp":false})).unwrap();
        assert!(restored.pictures.is_empty());
    }

    #[test]
    fn reply_pages_follow_server_cursor_without_false_termination() {
        let page = |num: u32, size: u32, count: u32, ids: Vec<u32>| {
            let replies: Vec<Value> = ids.iter().map(|id| json!({"rpid": id, "member": {"uname": format!("user{id}")}, "content": {"message": format!("body{id}")}, "ctime": 1700000000u64 + *id as u64})).collect();
            json!({"code": 0, "data": {"page": {"num": num, "size": size, "count": count}, "replies": replies}})
        };
        // Server clamps page size to 3 even though the client asks for 20: still more pages.
        let first = parse_reply_page(&page(1, 3, 5, vec![101, 102, 103]), 1);
        assert_eq!((first.replies.len(), first.total, first.more), (3, 5, true));
        assert_eq!(first.cursor, "2");
        let second = parse_reply_page(&page(2, 3, 5, vec![104, 105]), 2);
        assert_eq!((second.replies.len(), second.total, second.more), (2, 5, false));
        assert!(second.cursor.is_empty());
        // Page cap removed: a long thread stays paginable even when the final page is shorter than 20.
        let late = parse_reply_page(&page(53, 20, 234, vec![2001, 2002]), 53);
        assert_eq!((late.total, late.more, late.cursor.as_str()), (234, false, ""));
        let earlier = parse_reply_page(&page(11, 20, 234, vec![1991]), 11);
        assert_eq!((earlier.total, earlier.more, earlier.cursor.as_str()), (234, true, "12"));
        // Empty tail ends pagination even if metadata still suggests more.
        let end = parse_reply_page(&json!({"data": {"page": {"num": 55, "size": 20, "count": 234}}}), 55);
        assert!(!end.more && end.replies.is_empty());
        // Count falls back to the root metadata when page count is missing.
        let fallback = parse_reply_page(&json!({"data": {"page": {"size": 2}, "root": {"rcount": 3}, "replies": [{"rpid": 1}, {"rpid": 2}]}}), 1);
        assert_eq!((fallback.total, fallback.more), (3, true));
    }
}
#[cfg(test)]
mod bangumi_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn timeline_parses_days_and_episodes_and_skips_invalid() {
        let v = json!({"result": [{"date": "12-17", "date_ts": 100, "day_of_week": 4, "is_today": 0, "episodes": [{"season_id": 374576, "episode_id": 8558167, "title": "新米奇妙妙屋 第一季", "pub_index": "第11话", "pub_time": "10:00", "pub_ts": 1797472800u64, "cover": "http://i0.hdslb.com/a.png", "square_cover": "//i0.hdslb.com/b.png", "delay": 0, "delay_reason": "", "plays": "-", "follows": "-"}, {"season_id": 0, "title": "bad"}, {"season_id": 9, "title": ""}]}, {"date": "12-18", "is_today": 1, "episodes": []}]});
        let days = parse_bangumi_timeline(&v);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].episodes.len(), 1);
        assert_eq!(days[0].episodes[0].cover, "https://i0.hdslb.com/a.png");
        assert_eq!(days[0].episodes[0].square_cover, "https://i0.hdslb.com/b.png");
        assert_eq!(days[0].episodes[0].pub_index, "第11话");
        assert!(days[1].is_today && days[1].episodes.is_empty());
    }
    #[test]
    fn index_page_uses_server_total_and_has_next_and_drops_bad_rows() {
        let v = json!({"data": {"total": 4282, "has_next": 1, "list": [{"season_id": 33415, "media_id": 28228813, "title": "名侦探柯南（中配）", "subTitle": "小学生的侦探生活", "cover": "http://x/c.png", "index_show": "更新至第1284话", "badge": "大会员", "score": "8.8", "order": "22.6亿次播放", "season_type": 1}, {"season_id": 0, "title": "bad"}]}});
        let p = parse_bangumi_index(&v, 1, 20);
        assert_eq!((p.items.len(), p.total, p.has_next), (1, 4282, true));
        assert_eq!(p.items[0].title, "名侦探柯南（中配）");
        assert_eq!(p.items[0].cover, "https://x/c.png");
        assert_eq!(p.items[0].score, "8.8");
        // Empty list ends paging even if has_next is stale.
        let end = parse_bangumi_index(&json!({"data": {"total": 4282, "has_next": 1, "list": []}}), 215, 20);
        assert!(!end.has_next && end.items.is_empty());
    }
    #[test]
    fn detail_builds_episode_labels_and_drops_missing_cid() {
        let v = json!({"result": {"season_id": 33415, "title": "名侦探柯南（中配）", "cover": "http://x/cover.png", "evaluate": "简介", "rating": {"score": 8.8, "count": 49903}, "areas": [{"name": "日本"}], "styles": ["推理", "悬疑"], "new_ep": {"desc": "每周六19:30更新"}, "publish": {"pub_time": 1}, "stat": {"views": 2256542803u64, "follow_text": "944万系列追番"}, "episodes": [{"id": 323085, "aid": 540491915, "bvid": "BV1wi4y1b7rM", "cid": 184593713, "title": "1", "long_title": "云霄飞车杀人事件", "duration": 1494000, "cover": "http://x/ep.png", "pub_time": 1588244400, "badge": "", "show_title": "第1话 云霄飞车杀人事件"}, {"id": 2, "cid": 0, "title": "2"}]}});
        let d = parse_bangumi_detail(&v).expect("detail");
        assert_eq!(d.episodes.len(), 1);
        assert_eq!(d.rating_score, 8.8);
        assert_eq!(d.areas, vec!["日本"]);
        assert_eq!(d.episodes[0].show_title, "第1话 云霄飞车杀人事件");
        assert_eq!(d.episodes[0].duration_ms, 1494000);
        assert_eq!(d.cover, "https://x/cover.png");
        assert_eq!(d.new_ep, "每周六19:30更新");
        assert!(parse_bangumi_detail(&json!({"result": {"season_id": 0, "title": "x"}})).is_none());
    }
    #[test]
    fn play_data_prefers_dash_and_falls_back_to_durl() {
        let dash = json!({"quality": 32, "accept_quality": [80, 64, 32, 16], "accept_description": ["高清 1080P", "高清 720P", "清晰 480P", "流畅 360P"], "dash": {"video": [{"baseUrl": "https://v/32.m4s", "id": 32, "bandwidth": 600000, "codecs": "avc1", "codecid": 7, "width": 852, "height": 480}, {"baseUrl": "https://v/16.m4s", "id": 16, "bandwidth": 300000}], "audio": [{"baseUrl": "https://a/30280.m4s", "id": 30280, "bandwidth": 128000}]}});
        let info = parse_play_data(&dash, 64);
        assert_eq!(info.quality, 32);
        assert_eq!(info.videos.len(), 2);
        assert_eq!(info.audios.len(), 1);
        assert!(info.progressive.is_empty());
        // Echoed quality without a matching dash id is normalized to the real served tier.
        let echo = json!({"quality": 112, "dash": {"video": [{"baseUrl": "https://v/32.m4s", "id": 32, "bandwidth": 1}]}});
        assert_eq!(parse_play_data(&echo, 112).quality, 32);
        let durl = json!({"quality": 16, "durl": [{"url": "https://v/full.mp4", "backup_url": ["https://v2/full.mp4"]}]});
        let p = parse_play_data(&durl, 64);
        assert_eq!(p.videos.len(), 0);
        assert_eq!(p.progressive.len(), 1);
        assert_eq!(p.progressive[0].url, "https://v/full.mp4");
        assert_eq!(p.progressive[0].backup_urls, vec!["https://v2/full.mp4"]);
        // Preview-only payload without a stream stays empty so the caller can surface a clear error.
        let none = parse_play_data(&json!({"quality": 32, "is_preview": 1, "drm": true}), 64);
        assert!(none.videos.is_empty() && none.progressive.is_empty());
    }
    #[test]
    fn dash_quality_selection_prefers_highest_served_including_4k_and_respects_cap() {
        let mut info = PlayInfo { quality: 127, accept_quality: vec![127, 120, 116, 80, 64, 32, 16], accept_desc: vec!["8K".into(), "4K".into(), "1080P60".into(), "1080P".into(), "720P".into(), "480P".into(), "360P".into()], videos: vec![StreamInfo { url: "https://v/32.m4s".into(), backup_urls: vec![], codecs: "avc1".into(), codecid: 7, mime_type: "video/mp4".into(), width: 852, height: 480, bandwidth: 1, id: 32, frame_rate: "".into() }, StreamInfo { url: "https://v/80.m4s".into(), backup_urls: vec![], codecs: "avc1".into(), codecid: 7, mime_type: "video/mp4".into(), width: 1920, height: 1080, bandwidth: 2, id: 80, frame_rate: "".into() }, StreamInfo { url: "https://v/120.m4s".into(), backup_urls: vec![], codecs: "hev1".into(), codecid: 12, mime_type: "video/mp4".into(), width: 3840, height: 2160, bandwidth: 3, id: 120, frame_rate: "60".into() }], audios: vec![], progressive: vec![], served_tiers: vec![] };
        // Default request (127, no cap) narrows to the best served tier: 4K here.
        assert!(BilibiliClient::select_dash_quality(&mut info, 127));
        assert_eq!(info.quality, 120);
        assert_eq!(info.videos.len(), 1);
        assert_eq!((info.videos[0].id, info.videos[0].width, info.videos[0].height), (120, 3840, 2160));
        // When only lower tiers are served (e.g. anonymous session), 4K request falls back to the highest served tier.
        let mut anon = info.clone();
        anon.videos = vec![StreamInfo { url: "https://v/sd.m4s".into(), backup_urls: vec![], codecs: "avc1".into(), codecid: 7, mime_type: "video/mp4".into(), width: 852, height: 480, bandwidth: 1, id: 32, frame_rate: "".into() }, StreamInfo { url: "https://v/fhd.m4s".into(), backup_urls: vec![], codecs: "avc1".into(), codecid: 7, mime_type: "video/mp4".into(), width: 1920, height: 1080, bandwidth: 2, id: 80, frame_rate: "".into() }];
        assert!(BilibiliClient::select_dash_quality(&mut anon, 127));
        assert_eq!(anon.quality, 80);
        assert_eq!(anon.videos.len(), 1);
        assert_eq!(anon.videos[0].id, 80);
    }
    #[test]
    fn pgc_quality_selection_respects_manual_choice_and_cap() {
        let ladder = |ids: &[u32]| -> PlayInfo { PlayInfo { quality: 32, accept_quality: vec![80, 64, 32, 16], accept_desc: vec!["高清 1080P".into(), "高清 720P".into(), "清晰 480P".into(), "流畅 360P".into()], videos: ids.iter().map(|id| StreamInfo { url: format!("https://v/{id}.m4s"), backup_urls: vec![], codecs: "avc1".into(), codecid: 7, mime_type: "video/mp4".into(), width: 0, height: 0, bandwidth: 1, id: *id, frame_rate: String::new() }).collect(), audios: vec![], progressive: vec![], served_tiers: vec![] } };
        // Server returns 80/64/32/16 as it commonly does, regardless of the requested qn.
        let mut info = ladder(&[80, 64, 32, 16]);
        assert!(select_pgc_quality(&mut info, 127));
        assert_eq!((info.quality, info.videos.len(), info.videos[0].id), (80, 1, 80));
        // Manual switch to 480P must reduce to the 32 stream; a request with cap=32 arrives as qn=32.
        let mut info = ladder(&[80, 64, 32, 16]);
        assert!(select_pgc_quality(&mut info, 32));
        assert_eq!((info.quality, info.videos.len(), info.videos[0].id), (32, 1, 32));
        // A tier that was not served falls back to the highest one not above the request (e.g. 116 -> 80).
        let mut info = ladder(&[80, 64, 32, 16]);
        assert!(select_pgc_quality(&mut info, 116));
        assert_eq!((info.quality, info.videos[0].id), (80, 80));
        // Un-capped 4K request over a 4K-capable session keeps the 120 stream.
        let mut info = ladder(&[120, 112, 80, 64, 32]);
        assert!(select_pgc_quality(&mut info, 127));
        assert_eq!((info.quality, info.videos.len(), info.videos[0].id), (120, 1, 120));
        // Requesting a lower tier than any served one (e.g. 16 against [32,16] works; against [80] keeps 80 rather than returning nothing).
        let mut info = ladder(&[80]);
        assert!(select_pgc_quality(&mut info, 16));
        assert_eq!((info.quality, info.videos.len(), info.videos[0].id), (80, 1, 80));
        // Progressive-only payloads are left untouched.
        let mut prog = PlayInfo { quality: 16, accept_quality: vec![], accept_desc: vec![], videos: vec![], audios: vec![], progressive: vec![StreamInfo { url: "https://v/p.mp4".into(), backup_urls: vec![], codecs: "progressive".into(), codecid: 0, mime_type: "video/mp4".into(), width: 0, height: 0, bandwidth: 0, id: 127, frame_rate: String::new() }], served_tiers: vec![] };
        assert!(!select_pgc_quality(&mut prog, 32));
        assert_eq!((prog.quality, prog.progressive.len()), (16, 1));
    }
    #[test]
    fn paywall_preview_or_drm_is_rejected_as_full_episode() {
        assert!(bangumi_paywall_reason(&json!({"is_preview": 1, "is_drm": false})).is_some());
        assert!(bangumi_paywall_reason(&json!({"is_preview": 0, "is_drm": true})).is_some());
        assert!(bangumi_paywall_reason(&json!({"is_preview": 1, "is_drm": true})).is_some());
        assert!(bangumi_paywall_reason(&json!({"is_preview": 0, "is_drm": false, "durl": [{"url": "https://v/free.mp4"}]})).is_none());
        assert!(bangumi_paywall_reason(&json!({})).is_none());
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

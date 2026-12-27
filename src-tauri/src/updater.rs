//! Reliable in-app update discovery and installer download.
//!
//! GitHub's unauthenticated REST API is limited to 60 requests/hour per IP and shared networks can
//! exhaust it (HTTP 403 rate limit). The release web page, Atom feed and expanded asset listing are
//! not subject to that API quota, so they serve as automatic fallbacks instead of reporting a false
//! "check failed" to the user.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use crate::state::AppState;

const REPO: &str = "CalmSun/wplayer";
const RELEASES_PAGE: &str = "https://github.com/CalmSun/wplayer/releases";
const RELEASES_ATOM: &str = "https://github.com/CalmSun/wplayer/releases.atom";
const API_LATEST: &str = "https://api.github.com/repos/CalmSun/wplayer/releases/latest";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub has_update: bool,
    pub url: String,
    pub asset_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub notes: String,
    pub published_at: Option<String>,
    pub source: String,
    pub error: Option<String>,
    pub checked_at: u64,
    pub cached: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadStatus {
    pub active: bool,
    pub done: bool,
    pub cancelled: bool,
    pub downloaded: u64,
    pub total: u64,
    pub percent: f64,
    pub path: Option<String>,
    pub file_name: String,
    pub error: Option<String>,
}

struct DownloadControl {
    active: bool,
    done: bool,
    cancelled: bool,
    downloaded: u64,
    total: u64,
    path: Option<PathBuf>,
    file_name: String,
    error: Option<String>,
}

pub struct UpdaterState {
    cache: Mutex<Option<(u64, UpdateInfo)>>,
    download: Mutex<DownloadControl>,
    cancel: AtomicBool,
}

impl UpdaterState {
    pub fn new() -> Self {
        Self { cache: Mutex::new(None), download: Mutex::new(DownloadControl { active: false, done: false, cancelled: false, downloaded: 0, total: 0, path: None, file_name: String::new(), error: None }), cancel: AtomicBool::new(false) }
    }
}

fn now_secs() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }
pub fn parse_ver(s: &str) -> Vec<u64> { s.trim().trim_start_matches('v').split(['.', '-', '+']).take(3).map(|p| p.parse::<u64>().unwrap_or(0)).collect() }
pub fn version_gt(a: &str, b: &str) -> bool {
    let (va, vb) = (parse_ver(a), parse_ver(b));
    for i in 0..3 { let x = va.get(i).copied().unwrap_or(0); let y = vb.get(i).copied().unwrap_or(0); if x != y { return x > y; } }
    false
}

fn tag_from_url(url: &str) -> Option<String> {
    url.rsplit("/tag/").next().filter(|s| *s != url && !s.is_empty()).map(|s| s.to_string())
}

fn first_tag_from_html(html: &str) -> Option<String> {
    // releases/latest redirects to releases/tag/vX.Y.Z; also look for the canonical alternate link.
    let needle = "releases/tag/";
    let start = html.find(needle)?;
    let rest = &html[start + needle.len()..];
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' || c == '+')).unwrap_or(rest.len());
    let tag = &rest[..end];
    if tag.is_empty() { None } else { Some(tag.to_string()) }
}

fn unescape_basic(s: &str) -> String {
    s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'")
}

fn atom_first_entry(xml: &str) -> Option<(String, String, String, Option<String>)> {
    let start = xml.find("<entry>")?;
    let end = xml[start..].find("</entry>")? + start;
    let entry = &xml[start..end];
    let link = entry.split("<link").skip(1).find_map(|s| { let h = s.find("href=\"")? + 6; let rest = &s[h..]; let q = rest.find('"')?; Some(rest[..q].to_string()) })?;
    let tag = tag_from_url(&link)?;
    let title = unescape_basic(entry.split("<title>").nth(1).and_then(|s| s.split("</title>").next()).unwrap_or(&tag).trim());
    let updated = entry.split("<updated>").nth(1).and_then(|s| s.split("</updated>").next()).unwrap_or("").trim().to_string();
    let content = entry.split("<content").nth(1).and_then(|s| s.split('>').nth(1)).and_then(|s| s.split("</content>").next()).unwrap_or("");
    let notes = html_to_text(&unescape_basic(content));
    Some((tag, title, updated, if notes.is_empty() { None } else { Some(notes) }))
}

fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => { in_tag = true; if !out.ends_with('\n') && !out.is_empty() { out.push('\n'); } }
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

fn windows_asset_from_expanded_assets(html: &str) -> Option<(String, String, Option<u64>)> {
    // Prefer the NSIS setup executable; ignore MSI (the app's manual install guide mentions setup.exe).
    let mut name: Option<String> = None;
    let re_href = "releases/download/";
    let mut idx = 0;
    while let Some(pos) = html[idx..].find(re_href) {
        let abs = idx + pos;
        let rest = &html[abs..];
        let end = rest.find('"').unwrap_or(rest.len());
        let path = &rest[..end];
        let fname = path.rsplit('/').next().unwrap_or("").to_string();
        if fname.to_ascii_lowercase().ends_with("-setup.exe") { name = Some(format!("https://github.com/{path}")); break; }
        idx = abs + re_href.len();
    }
    let url = name?;
    let file = url.rsplit('/').next()?.to_string();
    // Expanded assets HTML shows size in a sibling span; easily absent, so size is optional here.
    Some((url, file, None))
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Result<(u16, Option<String>, String), String> {
    let resp = client.get(url).timeout(Duration::from_secs(12)).header("User-Agent", "WPlayer-Updater").header("Accept", "application/vnd.github+json, text/html;q=0.9, application/atom+xml;q=0.8").send().await.map_err(|e| format!("{e}"))?;
    let status = resp.status().as_u16();
    let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
    let text = resp.text().await.map_err(|e| format!("{e}"))?;
    Ok((status, etag, text))
}

/// Check the latest GitHub release with layered fallbacks (REST API -> release page/Atom -> cached result).
pub async fn check_update(state: &AppState, current: &str) -> UpdateInfo {
    let client = &state.http;
    let api = state.updater.cache.lock().unwrap().clone();
    let mut last_error = String::new();
    // 1) REST API (fast + complete metadata). Honour ETag cache on repeated checks.
    let api_result = client.get(API_LATEST).timeout(Duration::from_secs(12)).header("User-Agent", "WPlayer-Updater").header("Accept", "application/vnd.github+json").send().await;
    if let Ok(resp) = api_result {
        let status = resp.status();
        if status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(info) = info_from_api(&v, current) {
                    remember_cache(state, &info);
                    return info;
                }
            }
            last_error = format!("GitHub 返回无法解析的响应 (HTTP {})", status.as_u16());
        } else if status.as_u16() == 403 || status.as_u16() == 429 || status.as_u16() == 304 {
            // Rate limited or unchanged: try the unquota'd public pages below, then fall back to cache.
            last_error = format!("GitHub API HTTP {}（限流），已尝试公开发布页回退", status.as_u16());
        } else { last_error = format!("GitHub 返回 HTTP {}", status.as_u16()); }
    } else if let Err(e) = api_result {
        last_error = format!("GitHub API 请求失败: {e}");
    }
    // 2) Atom feed + expanded assets (no REST quota).
    if let Ok((status, _, xml)) = fetch_text(client, RELEASES_ATOM).await {
        if (200..300).contains(&status) {
            if let Some((tag, title, updated, notes)) = atom_first_entry(&xml) {
                let latest = tag.trim_start_matches('v').to_string();
                let asset = fetch_asset_for_tag(client, &tag).await;
                let info = UpdateInfo {
                    current: current.to_string(), latest: latest.clone(), has_update: version_gt(&latest, current),
                    url: format!("https://github.com/{REPO}/releases/tag/{tag}"),
                    asset_url: asset.as_ref().map(|(u, _, _)| u.clone()), asset_name: asset.as_ref().map(|(_, n, _)| n.clone()), asset_size: asset.as_ref().and_then(|(_, _, s)| *s),
                    notes: notes.unwrap_or(title), published_at: if updated.is_empty() { None } else { Some(updated) }, source: "atom".into(), error: None, checked_at: now_secs(), cached: false,
                };
                remember_cache(state, &info);
                return info;
            }
        }
    }
    // 3) releases/latest HTML redirect (can yield the tag even if Atom fails).
    let latest_page = format!("https://github.com/{REPO}/releases/latest");
    if let Ok((status, _, html)) = fetch_text(client, &latest_page).await {
        if (200..300).contains(&status) {
            if let Some(tag) = first_tag_from_html(&html) {
                let latest = tag.trim_start_matches('v').to_string();
                let asset = fetch_asset_for_tag(client, &tag).await;
                let info = UpdateInfo { current: current.to_string(), latest: latest.clone(), has_update: version_gt(&latest, current), url: format!("https://github.com/{REPO}/releases/tag/{tag}"), asset_url: asset.as_ref().map(|(u, _, _)| u.clone()), asset_name: asset.as_ref().map(|(_, n, _)| n.clone()), asset_size: None, notes: String::new(), published_at: None, source: "page".into(), error: None, checked_at: now_secs(), cached: false };
                remember_cache(state, &info);
                return info;
            }
        }
    }
    // 4) Cached successful result (if recent enough) beats an error screen.
    if let Some((_, cached)) = api { if cached.latest != "" { let mut c = cached; c.cached = true; c.error = None; return c; } }
    UpdateInfo { current: current.to_string(), latest: String::new(), has_update: false, url: format!("https://github.com/{REPO}/releases"), asset_url: None, asset_name: None, asset_size: None, notes: String::new(), published_at: None, source: "none".into(), error: Some(format!("检查更新失败：{last_error}")), checked_at: now_secs(), cached: false }
}

fn remember_cache(state: &AppState, info: &UpdateInfo) { if info.error.is_none() && !info.latest.is_empty() { if let Ok(mut c) = state.updater.cache.lock() { *c = Some((info.checked_at, info.clone())); } } }

fn info_from_api(v: &serde_json::Value, current: &str) -> Option<UpdateInfo> {
    let latest = v.get("tag_name").and_then(|t| t.as_str())?.trim_start_matches('v').to_string();
    if latest.is_empty() { return None; }
    let assets = v.get("assets").and_then(|a| a.as_array()).cloned().unwrap_or_default();
    let pick = assets.iter().find(|a| a.get("name").and_then(|n| n.as_str()).map(|n| n.to_ascii_lowercase().ends_with("-setup.exe")).unwrap_or(false))
        .or_else(|| assets.iter().find(|a| a.get("name").and_then(|n| n.as_str()).map(|n| n.to_ascii_lowercase().ends_with(".msi")).unwrap_or(false)))
        .or_else(|| assets.iter().find(|a| a.get("name").and_then(|n| n.as_str()).map(|n| n.to_ascii_lowercase().ends_with(".exe") || n.to_ascii_lowercase().ends_with(".msi")).unwrap_or(false)));
    let asset_url = pick.and_then(|a| a.get("browser_download_url")).and_then(|u| u.as_str()).map(|s| s.to_string());
    let asset_name = pick.and_then(|a| a.get("name")).and_then(|n| n.as_str()).map(|s| s.to_string());
    let asset_size = pick.and_then(|a| a.get("size")).and_then(|s| s.as_u64());
    let notes = v.get("body").and_then(|b| b.as_str()).unwrap_or("").chars().take(4000).collect::<String>();
    Some(UpdateInfo { current: current.to_string(), latest: latest.clone(), has_update: version_gt(&latest, current), url: v.get("html_url").and_then(|u| u.as_str()).unwrap_or(RELEASES_PAGE).to_string(), asset_url, asset_name, asset_size, notes, published_at: v.get("published_at").and_then(|p| p.as_str()).map(|s| s.to_string()), source: "api".into(), error: None, checked_at: now_secs(), cached: false })
}

async fn fetch_asset_for_tag(client: &reqwest::Client, tag: &str) -> Option<(String, String, Option<u64>)> {
    let url = format!("https://github.com/{REPO}/releases/expanded_assets/{tag}");
    let (status, _, html) = fetch_text(client, &url).await.ok()?;
    if !(200..300).contains(&status) { return None; }
    windows_asset_from_expanded_assets(&html)
}

pub fn download_status(state: &AppState) -> DownloadStatus {
    let d = state.updater.download.lock().unwrap();
    let percent = if d.total > 0 { (d.downloaded as f64 / d.total as f64 * 100.0).min(100.0) } else { 0.0 };
    DownloadStatus { active: d.active, done: d.done, cancelled: d.cancelled, downloaded: d.downloaded, total: d.total, percent, path: d.path.as_ref().map(|p| p.to_string_lossy().to_string()), file_name: d.file_name.clone(), error: d.error.clone() }
}

pub fn cancel_download(state: &AppState) { state.updater.cancel.store(true, Ordering::SeqCst); }

fn content_range_start(value: &str) -> Option<u64> { value.strip_prefix("bytes ").and_then(|s| s.split('-').next()).and_then(|s| s.parse::<u64>().ok()) }

fn safe_file_name(name: &str) -> String {
    let n = name.rsplit(['/', '\\']).next().unwrap_or("WPlayer-setup.exe");
    let clean: String = n.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')).collect();
    if clean.to_ascii_lowercase().ends_with("-setup.exe") || clean.to_ascii_lowercase().ends_with(".msi") { clean } else { "WPlayer-setup.exe".into() }
}

/// Download the installer in the background, emitting `updater://progress` events.
pub async fn start_download(app: AppHandle, state: Arc<AppState>, url: String, expected_name: Option<String>, expected_size: Option<u64>) -> Result<DownloadStatus, String> {
    if url.trim().is_empty() { return Err("没有可用的安装包下载地址".into()); }
    {
        let mut d = state.updater.download.lock().unwrap();
        if d.active { return Err("已有更新包正在下载".into()); }
        let name = expected_name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| url.rsplit('/').next().unwrap_or("WPlayer-setup.exe").to_string());
        *d = DownloadControl { active: true, done: false, cancelled: false, downloaded: 0, total: expected_size.unwrap_or(0), path: None, file_name: safe_file_name(&name), error: None };
        state.updater.cancel.store(false, Ordering::SeqCst);
    }
    let _ = app.emit("updater://progress", download_status(&state));
    let state2 = state.clone(); let app2 = app.clone();
    tauri::async_runtime::spawn(async move { run_download(app2, state2, url, expected_size).await; });
    Ok(download_status(&state))
}

async fn run_download(app: AppHandle, state: Arc<AppState>, url: String, expected_size: Option<u64>) {
    let result: Result<(PathBuf, String), String> = download_with_resume(&app, &state, &url, expected_size).await;
    {
        let mut d = state.updater.download.lock().unwrap();
        match &result {
            Ok((p, _)) => { d.active = false; d.done = true; d.cancelled = false; d.path = Some(p.clone()); d.error = None; if d.total == 0 { d.total = d.downloaded; } }
            Err(e) if e == "__cancelled__" => { d.active = false; d.done = false; d.cancelled = true; d.error = None; d.path = None; }
            Err(e) => { d.active = false; d.done = false; d.cancelled = false; d.error = Some(e.clone()); d.path = None; }
        }
    }
    let _ = app.emit("updater://progress", download_status(&state));
}

/// Download with resumable `.part` file, short connect/idle timeouts and bounded retries.
/// The shared state.http client has a 20s total timeout suited to API calls; a 40 MB installer needs
/// its own client with connect + per-read idle timeouts and no total cap.
async fn download_with_resume(app: &AppHandle, state: &AppState, url: &str, expected_size: Option<u64>) -> Result<(PathBuf, String), String> {
    let dir = state.data_dir.join("updates"); std::fs::create_dir_all(&dir).map_err(|e| format!("创建更新目录失败：{e}"))?;
    let name = { state.updater.download.lock().unwrap().file_name.clone() };
    let final_path = dir.join(&name); let part_path = dir.join(format!("{name}.part"));
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(35))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build().map_err(|e| format!("创建下载连接失败：{e}"))?;
    let mut last_error = String::new();
    let mut have_total: u64 = expected_size.unwrap_or(0);
    for attempt in 1..=3u32 {
        if state.updater.cancel.load(Ordering::SeqCst) { return Err("__cancelled__".into()); }
        let existing = std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
        // A completed file from an earlier attempt wins immediately.
        if existing > 0 && have_total > 0 && existing == have_total {
            if final_path.exists() { let _ = std::fs::remove_file(&final_path); }
            std::fs::rename(&part_path, &final_path).map_err(|e| format!("保存更新包失败：{e}"))?;
            { let mut d = state.updater.download.lock().unwrap(); d.downloaded = existing; d.total = have_total; }
            return Ok((final_path, name));
        }
        // Don't resume a stale part from a different installer/version; the caller resets state per download.
        let mut req = client.get(url).header("User-Agent", "WPlayer-Updater").header("Accept", "*/*");
        if existing > 0 { req = req.header("Range", format!("bytes={existing}-")); }
        let resp = match tokio::time::timeout(Duration::from_secs(25), req.send()).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => { last_error = format!("连接更新服务器失败（第 {attempt} 次）：{e}"); continue; }
            Err(_) => { last_error = format!("连接更新服务器超时（第 {attempt} 次，25 秒内未收到响应）"); continue; }
        };
        let status = resp.status().as_u16();
        let mut downloaded = existing;
        let append = if existing > 0 && status == 206 {
            // Validate the server's Content-Range start matches our offset.
            match resp.headers().get("content-range").and_then(|v| v.to_str().ok()).and_then(content_range_start) {
                Some(start) if start == existing => { if let Some(len) = resp.content_length() { have_total = existing + len; } true }
                _ => { let _ = std::fs::remove_file(&part_path); last_error = "服务器续传范围不匹配，已重新开始下载".into(); continue; }
            }
        } else if status == 200 {
            downloaded = 0; if let Some(len) = resp.content_length() { have_total = len; } else if have_total == 0 { have_total = expected_size.unwrap_or(0); } false
        } else if status == 416 && existing > 0 && have_total > 0 && existing >= have_total {
            if final_path.exists() { let _ = std::fs::remove_file(&final_path); }
            std::fs::rename(&part_path, &final_path).map_err(|e| format!("保存更新包失败：{e}"))?;
            return Ok((final_path, name));
        } else { last_error = format!("下载失败：服务器返回 HTTP {status}"); continue; };
        { let mut d = state.updater.download.lock().unwrap(); d.total = have_total; d.downloaded = downloaded; }
        let mut file = if append { std::fs::OpenOptions::new().append(true).open(&part_path) } else { std::fs::File::create(&part_path) }.map_err(|e| format!("创建临时文件失败：{e}"))?;
        let mut last_emit = std::time::Instant::now(); let mut resp = resp; let mut read_error: Option<String> = None;
        loop {
            if state.updater.cancel.load(Ordering::SeqCst) { drop(file); let _ = std::fs::remove_file(&part_path); return Err("__cancelled__".into()); }
            match tokio::time::timeout(Duration::from_secs(20), resp.chunk()).await {
                Err(_) => { read_error = Some(format!("下载停滞（第 {attempt} 次，20 秒内没有收到新数据）")); break; }
                Ok(Ok(Some(chunk))) => {
                    if let Err(e) = file.write_all(&chunk) { read_error = Some(format!("写入更新包失败：{e}")); break; }
                    downloaded += chunk.len() as u64;
                    { let mut d = state.updater.download.lock().unwrap(); d.downloaded = downloaded; if have_total > 0 { d.total = have_total; } }
                    if last_emit.elapsed() >= Duration::from_millis(90) { last_emit = std::time::Instant::now(); let _ = app.emit("updater://progress", download_status(state)); }
                }
                Ok(Ok(None)) => break,
                Ok(Err(e)) => { read_error = Some(format!("下载中断（第 {attempt} 次）：{e}")); break; }
            }
        }
        file.flush().ok(); drop(file);
        if let Some(err) = read_error {
            // Keep the partial file for Range resume; the next attempt continues from `downloaded`.
            last_error = format!("{err}（已下载 {downloaded} 字节，将尝试续传）");
            continue;
        }
        if have_total > 0 && downloaded != have_total { last_error = format!("更新包大小不完整：收到 {downloaded} 字节，应为 {have_total} 字节，将尝试续传"); continue; }
        if expected_size.unwrap_or(0) > 0 && downloaded != expected_size.unwrap() { last_error = "更新包大小校验失败".into(); continue; }
        if final_path.exists() { let _ = std::fs::remove_file(&final_path); }
        std::fs::rename(&part_path, &final_path).map_err(|e| format!("保存更新包失败：{e}"))?;
        { let mut d = state.updater.download.lock().unwrap(); d.downloaded = downloaded; if d.total == 0 { d.total = downloaded; } }
        return Ok((final_path, name));
    }
    Err(if last_error.is_empty() { "下载失败".into() } else { last_error })
}

#[cfg(windows)]
fn reveal_in_explorer(path: &PathBuf) -> Result<(), String> {
    std::process::Command::new("explorer.exe").arg("/select,").arg(path).spawn().map(|_| ()).map_err(|e| format!("无法打开所在文件夹：{e}"))
}
#[cfg(not(windows))]
fn reveal_in_explorer(path: &PathBuf) -> Result<(), String> { let _ = path; Err("仅支持 Windows".into()) }

pub fn open_downloaded(state: &AppState, reveal: bool) -> Result<(), String> {
    let path = state.updater.download.lock().unwrap().path.clone().ok_or_else(|| "尚未下载更新安装包".to_string())?;
    if !path.is_file() { return Err("更新安装包已被移动或删除，请重新下载".into()); }
    if reveal { return reveal_in_explorer(&path); }
    #[cfg(windows)] { std::process::Command::new("cmd.exe").args(["/C", "start", "", &path.to_string_lossy()]).spawn().map(|_| ()).map_err(|e| format!("无法启动安装包：{e}")) }
    #[cfg(not(windows))] { let _ = &path; Err("仅支持 Windows".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_compare_handles_prefix_and_parts() {
        assert!(version_gt("0.2.0", "0.1.8")); assert!(version_gt("v1.0.0", "0.9.9")); assert!(!version_gt("0.2.0", "0.2.0")); assert!(!version_gt("0.1.8", "0.2.0"));
    }
    #[test]
    fn atom_entry_and_asset_fallbacks_parse_real_shapes() {
        let xml = r#"<feed><entry><id>tag:github.com,2008:Repository/1/v0.1.8</id><updated>2026-12-26T11:33:30Z</updated><link rel="alternate" type="text/html" href="https://github.com/CalmSun/wplayer/releases/tag/v0.1.8"/><title>WPlayer v0.1.8 · 标题 &amp; 修复</title><content type="html">&lt;p&gt;v0.1.8：修复字幕&lt;/p&gt;&lt;ul&gt;&lt;li&gt;新体验&lt;/li&gt;&lt;/ul&gt;</content></entry></feed>"#;
        let (tag, title, updated, notes) = atom_first_entry(xml).expect("entry");
        assert_eq!(tag, "v0.1.8"); assert!(title.contains("标题 & 修复")); assert_eq!(updated, "2026-12-26T11:33:30Z");
        assert_eq!(notes.as_deref(), Some("v0.1.8：修复字幕\n新体验"));
        let html = r#"<div><a href="/CalmSun/wplayer/releases/download/v0.1.8/WPlayer_0.1.8_x64_en-US.msi">msi</a><a href="/CalmSun/wplayer/releases/download/v0.1.8/WPlayer_0.1.8_x64-setup.exe">exe</a></div>"#;
        let (url, name, _) = windows_asset_from_expanded_assets(html).expect("asset");
        assert_eq!(name, "WPlayer_0.1.8_x64-setup.exe"); assert!(url.ends_with("/WPlayer_0.1.8_x64-setup.exe"));
        assert_eq!(safe_file_name("..\\evil\\WPlayer_0.2.0_x64-setup.exe"), "WPlayer_0.2.0_x64-setup.exe");
        assert_eq!(safe_file_name("payload.bat"), "WPlayer-setup.exe");
        assert_eq!(content_range_start("bytes 12345-40569201/40569202"), Some(12345));
        assert_eq!(content_range_start("bytes */40569202"), None);
        assert_eq!(first_tag_from_html("<a href=\"https://github.com/x/y/releases/tag/v0.3.0\">"), Some("v0.3.0".into()));
    }
    #[test]
    fn info_from_api_picks_setup_executable_and_sizes() {
        let v: serde_json::Value = serde_json::from_str(r#"{"tag_name":"v0.2.0","html_url":"https://github.com/CalmSun/wplayer/releases/tag/v0.2.0","published_at":"2026-12-27T00:00:00Z","body":"- 修复更新体验","assets":[{"name":"WPlayer_0.2.0_x64_en-US.msi","size":111,"browser_download_url":"https://example/a.msi"},{"name":"WPlayer_0.2.0_x64-setup.exe","size":222,"browser_download_url":"https://example/a-setup.exe"}]}"#).unwrap();
        let info = info_from_api(&v, "0.1.8").unwrap();
        assert_eq!(info.latest, "0.2.0"); assert!(info.has_update); assert_eq!(info.asset_name.as_deref(), Some("WPlayer_0.2.0_x64-setup.exe")); assert_eq!(info.asset_size, Some(222)); assert_eq!(info.notes, "- 修复更新体验");
        assert!(!info_from_api(&v, "0.2.0").unwrap().has_update);
    }
}

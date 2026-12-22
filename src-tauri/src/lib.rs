//! WPlayer desktop host: wires the Rust providers to the Vue UI over Tauri IPC.

mod extras;
mod mpv;
mod state;

use state::AppState;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};
use wplayer_core::MediaItem;

type St<'a> = State<'a, Arc<AppState>>;

fn err<E: std::fmt::Display>(e: E) -> String { e.to_string() }

#[tauri::command]
fn ping() -> &'static str { "pong" }

// ── App info & preferences ──────────────────────────────────────────────
#[tauri::command]
fn app_info(app: tauri::AppHandle, state: St<'_>) -> serde_json::Value {
    let cfg = state.config.lock().unwrap().clone();
    serde_json::json!({
        "version": app.package_info().version.to_string(),
        "dataDir": state.data_dir.to_string_lossy(),
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "prefs": cfg,
    })
}

#[tauri::command]
async fn pick_folder(app: tauri::AppHandle) -> Result<String, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder()).await.map_err(|e| e.to_string())?;
    Ok(picked.map(|p| p.to_string()).unwrap_or_default())
}
#[tauri::command]
fn save_prefs(state: St<'_>, prefs: serde_json::Value) -> Result<(), String> { state.save_config(prefs).map_err(err) }

#[tauri::command]
async fn check_update(app: tauri::AppHandle, state: St<'_>) -> Result<serde_json::Value, String> {
    let current = app.package_info().version.to_string();
    Ok(extras::check_update(&state, &current).await)
}

// ── Tray / desktop lyrics / global keys ─────────────────────────────────
#[tauri::command]
async fn lyrics_window_set(app: tauri::AppHandle, open: bool) -> Result<(), String> {
    // Must be async: creating or destroying a WebView2 window from a synchronous command blocks
    // the main thread event loop and deadlocks the new webview (it stayed about:blank and froze IPC).
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if open { extras::open_lyrics_window(&app2) } else { extras::close_lyrics_window(&app2); Ok(()) }
    }).await.map_err(|e| e.to_string())?
}
#[tauri::command]
fn lyrics_window_state() -> bool { extras::lyrics_window_open() }
#[tauri::command]
fn lyrics_window_drag(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("lyrics") { w.start_dragging().map_err(err) } else { Ok(()) }
}
/// Tray / shortcut: flip the desktop-lyrics lock state and tell the lyrics window (it may be click-through, so it cannot handle clicks itself).
#[tauri::command]
fn lyrics_window_set_locked(app: tauri::AppHandle, locked: bool) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("lyrics") {
        extras::set_lyrics_locked(locked);
        w.set_ignore_cursor_events(locked).map_err(err)?;
        w.set_always_on_top(true).ok();
        let _ = w.set_focus();
        let _ = w.emit("lyrics://locked-changed", locked);
    }
    let _ = app.emit("lyrics://locked-changed", locked);
    Ok(())
}
#[tauri::command]
fn lyrics_window_get_locked() -> bool { extras::lyrics_locked() }
#[tauri::command]
fn lyrics_window_save_state(app: tauri::AppHandle, state: serde_json::Value) -> Result<(), String> {
    // Persist settings in config.json so a freshly opened lyrics window gets the user's chosen style.
    if let Some(st) = app.try_state::<Arc<AppState>>() {
        let mut cfg = st.config.lock().unwrap().clone();
        if let Some(o) = cfg.as_object_mut() { o.insert("lyricsStyle".into(), state); }
        st.save_config(cfg).map_err(err)?;
    }
    Ok(())
}
#[tauri::command]
fn lyrics_window_read_state(app: tauri::AppHandle) -> serde_json::Value {
    app.try_state::<Arc<AppState>>().and_then(|st| st.config.lock().unwrap().get("lyricsStyle").cloned()).unwrap_or(serde_json::json!({}))
}
#[tauri::command]
fn lyrics_broadcast(app: tauri::AppHandle, payload: serde_json::Value) {
    // Also forward to the lyrics window directly: BroadcastChannel can miss messages when the window was just created.
    if let Some(w) = app.get_webview_window("lyrics") { let _ = w.emit("lyrics://state", payload.clone()); }
    let _ = app.emit("lyrics://state", payload);
}
#[tauri::command]
fn lyrics_window_set_passthrough(app: tauri::AppHandle, passthrough: bool) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("lyrics") { w.set_ignore_cursor_events(passthrough).map_err(err) } else { Ok(()) }
}
#[tauri::command]
fn lyrics_window_debug(app: tauri::AppHandle) -> serde_json::Value {
    match app.get_webview_window("lyrics") {
        Some(w) => serde_json::json!({ "exists": true, "url": w.url().map(|u| u.to_string()).unwrap_or_default(), "title": w.title().unwrap_or_default(), "visible": w.is_visible().unwrap_or(false), "size": w.outer_size().ok().map(|s| (s.width, s.height)) }),
        None => serde_json::json!({ "exists": false }),
    }
}
#[tauri::command]
fn tray_set_title(app: tauri::AppHandle, title: String) -> Result<(), String> {
    if let Some(t) = app.tray_by_id("wplayer-tray") { t.set_tooltip(Some(title)).map_err(err) } else { Ok(()) }
}

// ── Equalizer ───────────────────────────────────────────────────────────
#[tauri::command]
fn eq_get() -> serde_json::Value { let (freqs, gains, preamp, enabled) = wplayer_audio::eq_state(); serde_json::json!({ "freqs": freqs, "gains": gains, "preamp": preamp, "enabled": enabled }) }
#[tauri::command]
fn eq_set(gains: Vec<f32>, preamp: f32, enabled: bool) -> serde_json::Value { wplayer_audio::set_eq_gains(&gains); wplayer_audio::set_eq_preamp(preamp); wplayer_audio::set_eq_enabled(enabled); eq_get() }

// ── Local library ───────────────────────────────────────────────────────
#[tauri::command]
async fn library_tracks(state: St<'_>) -> Result<Vec<wplayer_library::Track>, String> { state.library.tracks().map_err(err) }
#[tauri::command]
async fn library_videos(state: St<'_>) -> Result<Vec<wplayer_library::VideoItem>, String> { state.library.videos().map_err(err) }
#[tauri::command]
async fn library_albums(state: St<'_>) -> Result<Vec<wplayer_library::AlbumSummary>, String> { state.library.albums().map_err(err) }
#[tauri::command]
async fn library_artists(state: St<'_>) -> Result<Vec<wplayer_library::ArtistSummary>, String> { state.library.artists().map_err(err) }
#[tauri::command]
async fn library_scan(state: St<'_>, folders: Vec<String>) -> Result<wplayer_library::ScanReport, String> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || lib.scan_folders(&folders)).await.map_err(|e| err(e))?.map_err(err)
}
#[tauri::command]
async fn library_scan_configured(state: St<'_>) -> Result<wplayer_library::ScanReport, String> {
    let folders = state.config.lock().unwrap().get("folders").and_then(|v| v.as_array()).cloned().unwrap_or_default().iter().filter_map(|v| v.as_str().map(str::to_string)).collect::<Vec<_>>();
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || lib.scan_folders(&folders)).await.map_err(|e| err(e))?.map_err(err)
}
#[tauri::command]
async fn library_mark_played(state: St<'_>, id: String, kind: String) -> Result<(), String> {
    if kind == "video" { state.library.mark_video_played(&id).map_err(err) } else { state.library.mark_track_played(&id).map_err(err) }
}
#[tauri::command]
async fn library_set_video_duration(state: St<'_>, id: String, duration_ms: u64) -> Result<(), String> { state.library.update_video_duration(&id, duration_ms).map_err(err) }

// ── User playlists (SQLite) ─────────────────────────────────────────────
#[tauri::command]
async fn playlists(state: St<'_>) -> Result<Vec<wplayer_library::Playlist>, String> { state.library.playlists().map_err(err) }
#[tauri::command]
async fn playlist_create(state: St<'_>, name: String) -> Result<wplayer_library::Playlist, String> {
    let id = format!("pl:{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    state.library.create_playlist(&id, &name).map_err(err)
}
#[tauri::command]
async fn playlist_delete(state: St<'_>, id: String) -> Result<(), String> { state.library.delete_playlist(&id).map_err(err) }
#[tauri::command]
async fn playlist_items(state: St<'_>, id: String) -> Result<Vec<wplayer_library::PlayEntry>, String> { state.library.playlist_items(&id).map_err(err) }
#[tauri::command]
async fn playlist_add(state: St<'_>, id: String, item: MediaItem) -> Result<(), String> {
    let json = serde_json::to_string(&item).map_err(err)?;
    state.library.add_playlist_item(&id, &item.id, &item.title, &json).map_err(err)
}
#[tauri::command]
async fn playlist_remove(state: St<'_>, id: String, position: i64) -> Result<(), String> { state.library.remove_playlist_item(&id, position).map_err(err) }

// ── Rust audio engine ───────────────────────────────────────────────────
#[tauri::command]
fn audio_load(state: St<'_>, path: String, track_id: String, autoplay: bool, start_ms: u64, duration_ms: Option<u64>) -> Result<(), String> {
    let mut req = wplayer_audio::AudioLoadRequest::new(path, track_id).autoplay(autoplay).start_ms(start_ms);
    if let Some(d) = duration_ms { req = req.duration_ms(d); }
    state.audio.load(req);
    Ok(())
}
/// Cache layout: <data>/audio-cache/<safe_id>.<ext>. Returns the cached path and whether it already exists.
fn audio_cache_dir(state: &AppState) -> std::path::PathBuf {
    let cfg = state.config.lock().unwrap();
    cfg.get("cacheDir").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| state.data_dir.join("audio-cache"))
}
#[tauri::command]
fn audio_cache_get_dir(state: St<'_>) -> String { audio_cache_dir(&state).to_string_lossy().to_string() }
#[tauri::command]
fn audio_cache_set_dir(state: St<'_>, dir: String) -> Result<String, String> {
    let dir = dir.trim().to_string();
    let mut cfg = state.config.lock().unwrap().clone();
    if dir.is_empty() { if let Some(o) = cfg.as_object_mut() { o.remove("cacheDir"); } }
    else { std::fs::create_dir_all(&dir).map_err(err)?; if let Some(o) = cfg.as_object_mut() { o.insert("cacheDir".into(), serde_json::Value::String(dir)); } }
    state.save_config(cfg).map_err(err)?;
    Ok(audio_cache_dir(&state).to_string_lossy().to_string())
}
fn audio_cache_path(state: &AppState, track_id: &str, ext: &str) -> std::path::PathBuf {
    let safe_id: String = track_id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    audio_cache_dir(state).join(format!("{safe_id}.{}", if ext.is_empty() { "mp3".into() } else { ext }))
}
#[tauri::command]
fn audio_cache_get(state: St<'_>, track_id: String, ext: Option<String>) -> Option<String> {
    let path = audio_cache_path(&state, &track_id, ext.as_deref().unwrap_or("mp3"));
    if path.exists() && std::fs::metadata(&path).map(|m| m.len() > 1024).unwrap_or(false) { Some(path.to_string_lossy().to_string()) } else { None }
}
#[tauri::command]
fn audio_cache_clear(state: St<'_>) -> Result<u64, String> {
    let dir = audio_cache_dir(&state);
    let mut freed = 0u64;
    if let Ok(rd) = std::fs::read_dir(&dir) { for e in rd.flatten() { if let Ok(m) = e.metadata() { if m.is_file() { freed += m.len(); let _ = std::fs::remove_file(e.path()); } } } }
    Ok(freed)
}
#[tauri::command]
async fn audio_load_url(state: St<'_>, url: String, track_id: String, autoplay: bool, start_ms: u64, duration_ms: Option<u64>, ext: Option<String>) -> Result<String, String> {
    let cache_dir = audio_cache_dir(&state);
    std::fs::create_dir_all(&cache_dir).map_err(err)?;
    let ext = ext.unwrap_or_else(|| "mp3".into());
    let path = audio_cache_path(&state, &track_id, &ext);
    let cached = path.exists() && std::fs::metadata(&path).map(|m| m.len() > 1024).unwrap_or(false);
    if !cached {
        let mut req = state.http.get(&url).header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36").header("Referer", "https://music.163.com/");
        if url.contains("bilibili") || url.contains("bilivideo") || url.contains("hdslb") { req = req.header("Referer", "https://www.bilibili.com/"); }
        let resp = req.send().await.map_err(err)?;
        if !resp.status().is_success() { return Err(format!("音频流请求失败: HTTP {}", resp.status())); }
        let bytes = resp.bytes().await.map_err(err)?;
        if bytes.len() < 1024 { return Err("音频流为空或不可用".into()); }
        let tmp = path.with_extension("part");
        std::fs::write(&tmp, &bytes).map_err(err)?;
        std::fs::rename(&tmp, &path).map_err(err)?;
    }
    let mut req = wplayer_audio::AudioLoadRequest::new(path.to_string_lossy().to_string(), track_id).autoplay(autoplay).start_ms(start_ms);
    if let Some(d) = duration_ms { req = req.duration_ms(d); }
    state.audio.load(req);
    Ok(path.to_string_lossy().to_string())
}
/// Ensure an audio file is cached locally, downloading it only when missing. Returns its path.
#[tauri::command]
async fn audio_cache_ensure(state: St<'_>, url: String, track_id: String, ext: Option<String>) -> Result<String, String> {
    let cache_dir = audio_cache_dir(&state);
    std::fs::create_dir_all(&cache_dir).map_err(err)?;
    let path = audio_cache_path(&state, &track_id, ext.as_deref().unwrap_or("mp3"));
    if path.exists() && std::fs::metadata(&path).map(|m| m.len() > 1024).unwrap_or(false) { return Ok(path.to_string_lossy().to_string()); }
    let mut req = state.http.get(&url).header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36").header("Referer", "https://music.163.com/");
    if url.contains("bilibili") || url.contains("bilivideo") || url.contains("hdslb") { req = req.header("Referer", "https://www.bilibili.com/"); }
    let resp = req.send().await.map_err(err)?;
    if !resp.status().is_success() { return Err(format!("音频流请求失败: HTTP {}", resp.status())); }
    let bytes = resp.bytes().await.map_err(err)?;
    if bytes.len() < 1024 { return Err("音频流为空或不可用".into()); }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(err)?;
    std::fs::rename(&tmp, &path).map_err(err)?;
    Ok(path.to_string_lossy().to_string())
}
#[tauri::command]
fn audio_play(state: St<'_>) { state.audio.play(); }
#[tauri::command]
fn audio_pause(state: St<'_>) { state.audio.pause(); }
#[tauri::command]
fn audio_toggle(state: St<'_>) { state.audio.toggle(); }
#[tauri::command]
fn audio_stop(state: St<'_>) { state.audio.stop(); }
#[tauri::command]
fn audio_seek(state: St<'_>, ms: u64) { state.audio.seek(ms); }
#[tauri::command]
fn audio_set_volume(state: St<'_>, volume: f32) { state.audio.set_volume(volume); }
#[tauri::command]
fn audio_status(state: St<'_>) -> wplayer_core::AudioStatus { state.audio.status() }
#[tauri::command]
fn audio_spectrum(state: St<'_>) -> Vec<f32> { state.audio.spectrum() }

// ── NetEase ─────────────────────────────────────────────────────────────
#[tauri::command]
async fn ne_search(state: St<'_>, keywords: String, limit: Option<u32>, offset: Option<u32>) -> Result<Vec<MediaItem>, String> {
    state.netease.search_songs(&keywords, limit.unwrap_or(30), offset.unwrap_or(0)).await.map_err(err)
}
#[tauri::command]
async fn ne_hot_search(state: St<'_>) -> Result<Vec<String>, String> { state.netease.hot_search().await.map_err(err) }
#[tauri::command]
async fn ne_song_url(state: St<'_>, id: i64, quality: Option<String>) -> Result<wplayer_core::ResolvedAudio, String> {
    state.netease.song_url(id, wplayer_netease::Quality::from_str_loose(quality.as_deref().unwrap_or("exhigh"))).await.map_err(err)
}
#[tauri::command]
async fn ne_lyric(state: St<'_>, id: i64) -> Result<wplayer_core::Lyrics, String> { state.netease.lyric(id).await.map_err(err) }
#[tauri::command]
async fn ne_toplist(state: St<'_>) -> Result<Vec<wplayer_netease::PlaylistInfo>, String> { state.netease.toplist().await.map_err(err) }
#[tauri::command]
async fn ne_playlist(state: St<'_>, id: i64) -> Result<(wplayer_netease::PlaylistInfo, Vec<MediaItem>), String> { state.netease.playlist_detail(id).await.map_err(err) }
#[tauri::command]
async fn ne_recommended(state: St<'_>) -> Result<Vec<wplayer_netease::PlaylistInfo>, String> { state.netease.recommended_playlists().await.map_err(err) }
#[tauri::command]
async fn ne_recommend_songs(state: St<'_>) -> Result<Vec<MediaItem>, String> { state.netease.recommend_songs().await.map_err(err) }
#[tauri::command]
async fn ne_account(state: St<'_>) -> Result<Option<wplayer_netease::Account>, String> {
    match state.netease.account().await { Ok(a) => Ok(Some(a)), Err(wplayer_core::WPlayerError::AuthRequired(_)) => Ok(None), Err(e) => Err(err(e)) }
}
#[tauri::command]
async fn ne_qr_key(state: St<'_>) -> Result<wplayer_netease::QrSession, String> { state.netease.qr_key().await.map_err(err) }
#[tauri::command]
async fn ne_qr_check(state: St<'_>, key: String) -> Result<wplayer_netease::QrStatus, String> {
    let r = state.netease.qr_check(&key).await.map_err(err)?;
    if r.logged_in { state.persist_netease_cookie(); }
    Ok(r)
}
#[tauri::command]
async fn ne_login_phone(state: St<'_>, phone: String, password: String, countrycode: Option<String>) -> Result<wplayer_netease::Account, String> {
    let acc = state.netease.login_cellphone(&phone, &password, countrycode.as_deref().unwrap_or("86")).await.map_err(err)?;
    state.persist_netease_cookie();
    Ok(acc)
}
#[tauri::command]
async fn ne_import_cookie(state: St<'_>, cookie: String) -> Result<wplayer_netease::Account, String> { let acc = state.netease.import_cookie(&cookie).await.map_err(err)?; state.persist_netease_cookie(); Ok(acc) }
#[tauri::command]
async fn ne_logout(state: St<'_>) -> Result<(), String> { state.netease.logout().await.map_err(err)?; state.clear_secret("netease"); Ok(()) }
#[tauri::command]
async fn ne_like(state: St<'_>, id: i64, like: bool) -> Result<(), String> { state.netease.like(id, like).await.map_err(err) }
#[tauri::command]
async fn ne_likelist(state: St<'_>, uid: i64) -> Result<Vec<i64>, String> { state.netease.likelist(uid).await.map_err(err) }
#[tauri::command]
async fn ne_comments(state: St<'_>, id: i64, limit: Option<u32>, offset: Option<u32>) -> Result<Vec<wplayer_netease::Comment>, String> { state.netease.comments(id, limit.unwrap_or(30), offset.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn ne_comments_page(state: St<'_>, id: i64, limit: Option<u32>, offset: Option<u32>) -> Result<wplayer_netease::CommentPage, String> { state.netease.comments_page(id, limit.unwrap_or(30), offset.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn ne_comments_latest(state: St<'_>, id: i64, limit: Option<u32>, offset: Option<u32>, before_time: Option<i64>) -> Result<wplayer_netease::CommentPage, String> { state.netease.comments_sorted(id, limit.unwrap_or(20), offset.unwrap_or(0), before_time).await.map_err(err) }
#[tauri::command]
async fn ne_comment_like(state: St<'_>, song_id: i64, comment_id: String, like: bool) -> Result<(), String> { state.netease.like_comment(song_id, &comment_id, like).await.map_err(err) }
#[tauri::command]
async fn ne_intelligence(state: St<'_>, song_id: i64, playlist_id: Option<i64>) -> Result<Vec<MediaItem>, String> { state.netease.intelligence_list(song_id, playlist_id.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn ne_user_detail(state: St<'_>, uid: i64) -> Result<serde_json::Value, String> { state.netease.user_detail(uid).await.map_err(err) }
#[tauri::command]
async fn ne_liked_songs(state: St<'_>, uid: i64) -> Result<Vec<MediaItem>, String> { state.netease.liked_songs(uid).await.map_err(err) }
/// Directory where NetEase downloads (audio + sidecar .lrc) are written. Configurable via `downloadDir` in config.json.
fn download_dir(state: &AppState) -> std::path::PathBuf {
    let cfg = state.config.lock().unwrap();
    cfg.get("downloadDir").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| state.data_dir.join("downloads").join("netease"))
}
fn safe_file_stem(name: &str) -> String {
    let safe: String = name.chars().map(|c| if r#"/\:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    let safe = safe.trim().trim_end_matches('.').to_string();
    if safe.is_empty() { "song".into() } else { safe }
}
fn write_lrc_sidecar(path: &std::path::Path, lyrics: &wplayer_core::Lyrics) {
    if lyrics.lines.is_empty() { return; }
    let lrc = lyrics.lines.iter().map(|line| { let total = line.start_ms; let m = total / 60000; let sec = (total % 60000) as f64 / 1000.0; format!("[{:02}:{:05.2}]{}\n", m, sec, line.text) }).collect::<String>();
    let _ = std::fs::write(path.with_extension("lrc"), lrc);
}
static DOWNLOAD_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
async fn ne_download(state: St<'_>, song_id: i64, quality: Option<String>, name: Option<String>) -> Result<String, String> {
    let dir = download_dir(&state);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let title = name.unwrap_or_else(|| format!("song-{song_id}"));
    let path = dir.join(format!("{}.mp3", safe_file_stem(&title)));
    let q = wplayer_netease::Quality::from_str_loose(quality.as_deref().unwrap_or("exhigh"));
    state.netease.download_song(song_id, q, &path).await.map_err(err)?;
    if let Ok(lyrics) = state.netease.lyric(song_id).await { write_lrc_sidecar(&path, &lyrics); }
    Ok(path.to_string_lossy().to_string())
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NeDownloadItem { song_id: i64, name: Option<String> }
#[tauri::command]
async fn ne_download_batch(app: tauri::AppHandle, state: St<'_>, items: Vec<NeDownloadItem>, quality: Option<String>) -> Result<serde_json::Value, String> {
    let dir = download_dir(&state);
    std::fs::create_dir_all(&dir).map_err(err)?;
    DOWNLOAD_CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
    let q = wplayer_netease::Quality::from_str_loose(quality.as_deref().unwrap_or("exhigh"));
    let total = items.len();
    let mut ok = 0usize; let mut paths: Vec<String> = Vec::new(); let mut failed: Vec<serde_json::Value> = Vec::new(); let mut cancelled = false;
    for (i, item) in items.iter().enumerate() {
        if DOWNLOAD_CANCEL.load(std::sync::atomic::Ordering::SeqCst) { cancelled = true; break; }
        let title = item.name.clone().unwrap_or_else(|| format!("song-{}", item.song_id));
        let _ = app.emit("ne-download-progress", serde_json::json!({"done": i, "total": total, "name": title, "status": "downloading"}));
        let path = dir.join(format!("{}.mp3", safe_file_stem(&title)));
        match state.netease.download_song(item.song_id, q, &path).await {
            Ok(_) => {
                if let Ok(lyrics) = state.netease.lyric(item.song_id).await { write_lrc_sidecar(&path, &lyrics); }
                ok += 1; paths.push(path.to_string_lossy().to_string());
                let _ = app.emit("ne-download-progress", serde_json::json!({"done": i + 1, "total": total, "name": title, "status": "ok"}));
            }
            Err(e) => {
                failed.push(serde_json::json!({"songId": item.song_id, "name": title, "error": e.to_string()}));
                let _ = app.emit("ne-download-progress", serde_json::json!({"done": i + 1, "total": total, "name": title, "status": "failed", "error": e.to_string()}));
            }
        }
    }
    Ok(serde_json::json!({"ok": ok, "failed": failed, "paths": paths, "cancelled": cancelled, "total": total}))
}
#[tauri::command]
fn ne_download_cancel() { DOWNLOAD_CANCEL.store(true, std::sync::atomic::Ordering::SeqCst); }
#[tauri::command]
fn ne_download_dir_get(state: St<'_>) -> String { download_dir(&state).to_string_lossy().to_string() }
#[tauri::command]
fn ne_download_dir_set(state: St<'_>, dir: String) -> Result<String, String> {
    let dir = dir.trim().to_string();
    let mut cfg = state.config.lock().unwrap().clone();
    if dir.is_empty() { if let Some(o) = cfg.as_object_mut() { o.remove("downloadDir"); } }
    else { let p = std::path::PathBuf::from(&dir); std::fs::create_dir_all(&p).map_err(err)?; if !p.is_dir() { return Err("该路径不是文件夹".into()); } if let Some(o) = cfg.as_object_mut() { o.insert("downloadDir".into(), serde_json::Value::String(dir)); } }
    state.save_config(cfg).map_err(err)?;
    Ok(download_dir(&state).to_string_lossy().to_string())
}
#[tauri::command]
async fn ne_download_pick_dir(app: tauri::AppHandle) -> Result<String, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder()).await.map_err(|e| e.to_string())?;
    Ok(picked.map(|p| p.to_string()).unwrap_or_default())
}

#[tauri::command]
async fn ne_cloud_drive(state: St<'_>, limit: Option<u32>, offset: Option<u32>) -> Result<Vec<wplayer_netease::CloudSong>, String> { state.netease.cloud_drive(limit.unwrap_or(50), offset.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn ne_cloud_all(state: St<'_>) -> Result<Vec<wplayer_netease::CloudSong>, String> {
    // kaoyan-helper v3.2.3 loads every cloud page up to 100 pages so the count is complete.
    let mut all: Vec<wplayer_netease::CloudSong> = Vec::new();
    for page in 0..100u32 {
        let chunk = state.netease.cloud_drive(200, page * 200).await.map_err(err)?;
        let n = chunk.len();
        if page == 0 && n == 0 { break; }
        all.extend(chunk);
        if n < 200 { break; }
    }
    Ok(all)
}

#[tauri::command]
async fn ne_user_playlists(state: St<'_>, uid: i64, limit: Option<u32>, offset: Option<u32>) -> Result<Vec<wplayer_netease::PlaylistInfo>, String> { state.netease.user_playlists(uid, limit.unwrap_or(50), offset.unwrap_or(0)).await.map_err(err) }

// ── Bilibili ────────────────────────────────────────────────────────────
#[tauri::command]
async fn bili_popular(state: St<'_>, limit: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.popular(limit.unwrap_or(24)).await.map_err(err) }
#[tauri::command]
async fn bili_ranking(state: St<'_>, limit: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.ranking(limit.unwrap_or(24)).await.map_err(err) }
#[tauri::command]
async fn bili_search_filtered(state: St<'_>, keyword: String, limit: Option<u32>, page: Option<u32>, order: Option<String>, duration: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.search_filtered(&keyword, limit.unwrap_or(24), page.unwrap_or(1), order.as_deref(), duration).await.map_err(err) }
#[tauri::command]
async fn bili_follow(state: St<'_>, mid: i64, follow: bool) -> Result<(), String> { state.bilibili.follow_user(mid, follow).await.map_err(err) }
#[tauri::command]
async fn bili_coin(state: St<'_>, aid: i64, multiply: Option<u32>, also_like: Option<bool>) -> Result<(), String> { state.bilibili.coin_video(aid, multiply.unwrap_or(1), also_like.unwrap_or(false)).await.map_err(err) }
#[tauri::command]
async fn bili_user_videos(state: St<'_>, mid: i64, page: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.user_videos(mid, page.unwrap_or(1)).await.map_err(err) }
#[tauri::command]
async fn bili_search(state: St<'_>, keyword: String, limit: Option<u32>, page: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.search(&keyword, limit.unwrap_or(24), page.unwrap_or(1)).await.map_err(err) }
#[tauri::command]
async fn bili_view(state: St<'_>, bvid: String) -> Result<wplayer_bilibili::VideoDetail, String> { state.bilibili.view(&bvid).await.map_err(err) }
#[tauri::command]
async fn bili_playurl(state: St<'_>, bvid: String, cid: i64, qn: Option<u32>, progressive: Option<bool>) -> Result<serde_json::Value, String> {
    let info = if progressive.unwrap_or(false) { state.bilibili.playurl_progressive(&bvid, cid, qn.unwrap_or(64)).await.map_err(err)? } else { state.bilibili.playurl(&bvid, cid, qn.unwrap_or(80)).await.map_err(err)? };
    serde_json::to_value(info).map_err(err)
}
#[tauri::command]
async fn bili_qualities_full(state: St<'_>, bvid: String, cid: i64, preferred: Option<u32>) -> Result<Vec<wplayer_bilibili::QualityOption>, String> { state.bilibili.qualities_full(&bvid, cid, preferred.unwrap_or(80)).await.map_err(err) }
#[tauri::command]
async fn bili_playurl_capped(state: St<'_>, bvid: String, cid: i64, qn: Option<u32>, cap: Option<u32>) -> Result<wplayer_bilibili::PlayInfo, String> { state.bilibili.playurl_capped(&bvid, cid, qn.unwrap_or(80), cap.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn bili_rcmd(state: St<'_>, limit: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.rcmd(limit.unwrap_or(24)).await.map_err(err) }

#[tauri::command]
async fn bili_qualities(state: St<'_>, bvid: String, cid: i64, preferred: Option<u32>) -> Result<Vec<wplayer_bilibili::QualityOption>, String> { state.bilibili.progressive_qualities(&bvid, cid, preferred.unwrap_or(64)).await.map_err(err) }
#[tauri::command]
async fn bili_danmaku(state: St<'_>, cid: i64, duration_ms: Option<u64>) -> Result<Vec<wplayer_bilibili::Danmaku>, String> { state.bilibili.danmaku(cid, duration_ms.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn bili_subtitles(state: St<'_>, bvid: String, cid: i64, aid: i64) -> Result<Vec<wplayer_bilibili::SubtitleInfo>, String> { state.bilibili.subtitle_list(&bvid, cid, aid).await.map_err(err) }
#[tauri::command]
async fn bili_subtitle(state: St<'_>, url: String) -> Result<wplayer_core::Lyrics, String> { state.bilibili.subtitle(&url).await.map_err(err) }
#[tauri::command]
async fn bili_nav(state: St<'_>) -> Result<wplayer_bilibili::NavInfo, String> { state.bilibili.nav().await.map_err(err) }
#[tauri::command]
async fn bili_qr_generate(state: St<'_>) -> Result<wplayer_bilibili::QrLogin, String> { state.bilibili.qr_generate().await.map_err(err) }
#[tauri::command]
async fn bili_qr_poll(state: St<'_>, key: String) -> Result<wplayer_bilibili::QrPoll, String> {
    let r = state.bilibili.qr_poll(&key).await.map_err(err)?;
    if r.logged_in { state.persist_bilibili_cookie(); }
    Ok(r)
}
#[tauri::command]
async fn bili_logout(state: St<'_>) -> Result<(), String> { state.bilibili.logout(); state.clear_secret("bilibili"); Ok(()) }
#[tauri::command]
async fn bili_related(state: St<'_>, bvid: String) -> Result<Vec<MediaItem>, String> { state.bilibili.related(&bvid).await.map_err(err) }
#[tauri::command]
async fn bili_comments(state: St<'_>, aid: i64, mode: Option<u32>, next: Option<u32>) -> Result<wplayer_bilibili::CommentPage, String> { state.bilibili.comments(aid, mode.unwrap_or(3), next.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn bili_replies(state: St<'_>, aid: i64, root: i64, next: Option<u32>) -> Result<wplayer_bilibili::CommentPage, String> { state.bilibili.replies(aid, root, next.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn bili_comment_action(state: St<'_>, action: String, oid: i64, rpid: i64, message: Option<String>) -> Result<serde_json::Value, String> {
    state.bilibili.comment_action(&action, oid, rpid, message.as_deref()).await.map_err(err)
}
#[tauri::command]
async fn bili_archive_like_set(state: St<'_>, aid: i64, like: bool) -> Result<(), String> { state.bilibili.like_video(aid, like).await.map_err(err) }
#[tauri::command]
async fn bili_archive_favorite(state: St<'_>, aid: i64) -> Result<bool, String> { state.bilibili.is_favorited(aid).await.map_err(err) }
#[tauri::command]
async fn bili_archive_like(state: St<'_>, aid: i64) -> Result<bool, String> { state.bilibili.has_liked(aid).await.map_err(err) }
#[tauri::command]
async fn bili_favorite_folders(state: St<'_>, rid: i64, rtype: Option<u32>) -> Result<Vec<wplayer_bilibili::FavFolder>, String> { state.bilibili.favorite_folders(rid, rtype.unwrap_or(2)).await.map_err(err) }
#[tauri::command]
async fn bili_favorite_folder_create(state: St<'_>, title: String, description: Option<String>, private: Option<bool>) -> Result<wplayer_bilibili::FavFolder, String> { state.bilibili.folder_create(&title, description.as_deref().unwrap_or(""), private.unwrap_or(false)).await.map_err(err) }
#[tauri::command]
async fn bili_favorite_folder_delete(state: St<'_>, folder_id: i64) -> Result<(), String> { state.bilibili.folder_delete(folder_id).await.map_err(err) }
#[tauri::command]
async fn bili_favorite_folder_items(state: St<'_>, folder_id: i64, page: Option<u32>, limit: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.folder_items(folder_id, page.unwrap_or(1), limit.unwrap_or(24)).await.map_err(err) }
#[tauri::command]
async fn bili_folder_has_archive(state: St<'_>, mid: i64, folder_id: i64, aid: i64) -> Result<bool, String> { state.bilibili.folder_has_archive(mid, folder_id, aid).await.map_err(err) }
#[tauri::command]
async fn bili_favorite_deal(state: St<'_>, rid: i64, add: bool, folder_ids: Vec<i64>) -> Result<(), String> { state.bilibili.favorite_deal(rid, add, &folder_ids).await.map_err(err) }
#[tauri::command]
async fn bili_following(state: St<'_>, mid: i64) -> Result<Vec<wplayer_bilibili::UserSummary>, String> { state.bilibili.following(mid).await.map_err(err) }
#[tauri::command]
async fn bili_history(state: St<'_>, cursor: Option<u64>) -> Result<Vec<MediaItem>, String> { state.bilibili.history(cursor.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn bili_watch_later_toggle(state: St<'_>, aid: i64, remove: Option<bool>) -> Result<(), String> { state.bilibili.watch_later_toggle(aid, remove.unwrap_or(false)).await.map_err(err) }
#[tauri::command]
async fn bili_is_in_later(state: St<'_>, aid: i64) -> Result<bool, String> { state.bilibili.is_in_watch_later(aid).await.map_err(err) }
#[tauri::command]
async fn bili_later(state: St<'_>) -> Result<Vec<MediaItem>, String> { state.bilibili.watch_later().await.map_err(err) }
#[tauri::command]
async fn bili_related_tags(state: St<'_>, bvid: String) -> Result<Vec<String>, String> { state.bilibili.tags(&bvid).await.map_err(err) }
#[tauri::command]
async fn bili_dynamic(state: St<'_>) -> Result<Vec<MediaItem>, String> { state.bilibili.dynamic_feed().await.map_err(err) }
#[tauri::command]
async fn bili_video_shot(state: St<'_>, url: String) -> Result<String, String> {
    // Fetch a Bilibili snapshot image (with Referer) and return as data URI.
    use base64::Engine as _;
    let resp = state.http.get(&url).header("Referer", "https://www.bilibili.com/").header("User-Agent", "Mozilla/5.0").send().await.map_err(err)?;
    let bytes = resp.bytes().await.map_err(err)?;
    Ok(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

#[tauri::command]
async fn proxy_url(state: St<'_>, url: String, referer: Option<String>) -> Result<String, String> { Ok(state.proxy.register_with(&url, referer.as_deref().unwrap_or("https://www.bilibili.com/"), "")) }

#[tauri::command]
async fn fetch_cover(state: St<'_>, url: String, referer: Option<String>) -> Result<String, String> {
    use base64::Engine as _;
    if url.starts_with("data:") { return Ok(url); }
    let resp = state.http.get(&url).header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0 Safari/537.36").header("Referer", referer.as_deref().unwrap_or("https://music.163.com/")).send().await.map_err(err)?;
    let ct = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("image/jpeg").to_string();
    let bytes = resp.bytes().await.map_err(err)?;
    if bytes.len() > 6_000_000 { return Err("cover too large".into()); }
    Ok(format!("data:{};base64,{}", ct.split(';').next().unwrap_or("image/jpeg"), base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

#[tauri::command]
fn open_external(app: tauri::AppHandle, url: String) -> Result<(), String> { use tauri_plugin_opener::OpenerExt; app.opener().open_url(url, None::<&str>).map_err(err) }

// ── Native libmpv video engine ──────────────────────────────────────────
// All mpv calls run on blocking worker threads: libmpv with an embedded wid can synchronously
// wait for the window owner thread, so calling it from Tauri's main (GUI) thread can deadlock.
#[tauri::command]
fn mpv_available() -> bool { mpv::available() }
#[tauri::command]
async fn mpv_open(url: String, start_ms: Option<u64>, paused: Option<bool>, audio_only: Option<bool>, title: Option<String>) -> Result<mpv::MpvState, String> {
    tauri::async_runtime::spawn_blocking(move || mpv::open(&url, start_ms.unwrap_or(0), paused.unwrap_or(false), audio_only.unwrap_or(false), title.as_deref().unwrap_or(""))).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn mpv_state() -> mpv::MpvState { tauri::async_runtime::spawn_blocking(mpv::current_state).await.unwrap_or_else(|_| mpv::MpvState::empty(mpv::available())) }
#[tauri::command]
async fn mpv_set_pause(paused: bool) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::set_flag("pause", paused)).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_seek(ms: u64) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::command(&["seek", &format!("{:.3}", ms as f64 / 1000.0), "absolute+exact"])).await.map_err(|e| e.to_string())? }
#[tauri::command]
fn mpv_set_bounds(x: i32, y: i32, w: i32, h: i32, visible: bool) { mpv::set_bounds(x, y, w, h, visible) }
#[tauri::command]
async fn mpv_set_volume(volume: f64) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::set_double("volume", volume.clamp(0.0, 1.0) * 100.0)).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_set_rate(rate: f64) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::set_double("speed", rate.clamp(0.25, 4.0))).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_set_sub_visibility(on: bool) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::set_flag("sub-visibility", on)).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_load_danmaku(state: St<'_>, ass: String) -> Result<(), String> {
    // Danmaku are converted to an ASS subtitle script so libass (inside mpv's GPU renderer) draws them above the native video surface.
    let dir = state.data_dir.join("danmaku-cache");
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join("live.ass");
    std::fs::write(&path, ass.as_bytes()).map_err(err)?;
    let p = path.to_string_lossy().to_string();
    tauri::async_runtime::spawn_blocking(move || mpv::command(&["sub-add", &p, "select"])).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn mpv_add_subtitle(path: String) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::command(&["sub-add", &path, "select"])).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_audio_add(url: String) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::command(&["audio-add", &url, "select"])).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_set_option(name: String, value: String) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::set_string(&name, &value)).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_stop() { let _ = tauri::async_runtime::spawn_blocking(mpv::stop).await; }
fn main_window(app: &tauri::App) -> Option<tauri::WebviewWindow> { app.get_webview_window("main") }

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("wplayer"));
            let _ = std::fs::create_dir_all(&data_dir);
            let (state, _) = AppState::init(&data_dir);
            app.manage(Arc::new(state));
            // Tray + global media shortcuts (non-fatal on failure).
            if let Err(e) = extras::setup_tray(app) { eprintln!("[wplayer] tray unavailable: {e}"); }
            extras::setup_global_shortcuts(app);
            // Hide to tray on close instead of quitting.
            if let Some(win) = main_window(app) {
                let w = win.clone();
                win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        if !extras::EXITING.load(std::sync::atomic::Ordering::SeqCst) {
                            api.prevent_close();
                            let _ = w.hide();
                            let _ = w.app_handle().emit("tray://minimized", ());
                        }
                    }
                });
            }
            // Push audio status + spectrum to the UI at ~20 fps while the webview exists.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut last_state = String::new();
                let mut last_spectrum_version = u64::MAX;
                let mut ticker = tokio::time::interval(std::time::Duration::from_millis(50));
                loop {
                    ticker.tick().await;
                    let Some(st) = handle.try_state::<Arc<AppState>>() else { continue; };
                    let status = st.audio.status();
                    let s_json = serde_json::to_string(&status).unwrap_or_default();
                    if s_json != last_state {
                        let _ = handle.emit("audio://status", &status);
                        last_state = s_json;
                    }
                    // Only emit when the analyser produced a new frame; no busy IPC while paused/idle.
                    let version = st.audio.spectrum_version();
                    if version != last_spectrum_version {
                        last_spectrum_version = version;
                        if matches!(status.state, wplayer_core::AudioState::Playing | wplayer_core::AudioState::Paused) {
                            let _ = handle.emit("audio://spectrum", st.audio.spectrum());
                        }
                    }
                }
            });
            if let Some(win) = main_window(app) { let _ = win.show(); #[cfg(windows)] { use tauri::Manager as _; if let Ok(h) = win.hwnd() { mpv::set_parent(h.0 as isize); mpv::init_host(); } } }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ping, app_info, pick_folder, save_prefs, check_update,
            mpv_available, mpv_open, mpv_state, mpv_set_pause, mpv_seek, mpv_set_bounds, mpv_set_volume, mpv_set_rate, mpv_set_sub_visibility, mpv_add_subtitle, mpv_load_danmaku, mpv_audio_add, mpv_set_option, mpv_stop,
            lyrics_window_set, lyrics_window_state, lyrics_window_drag, lyrics_window_set_locked, lyrics_window_get_locked, lyrics_window_save_state, lyrics_window_read_state, lyrics_broadcast, lyrics_window_set_passthrough, lyrics_window_debug, tray_set_title,
            eq_get, eq_set,
            library_tracks, library_videos, library_albums, library_artists, library_scan, library_scan_configured, library_mark_played, library_set_video_duration,
            playlists, playlist_create, playlist_delete, playlist_items, playlist_add, playlist_remove,
            audio_load, audio_load_url, audio_cache_get_dir, audio_cache_set_dir, audio_cache_get, audio_cache_clear, audio_cache_ensure, audio_play, audio_pause, audio_toggle, audio_stop, audio_seek, audio_set_volume, audio_status, audio_spectrum,
            ne_search, ne_hot_search, ne_song_url, ne_lyric, ne_toplist, ne_playlist, ne_recommended, ne_recommend_songs, ne_account, ne_qr_key, ne_qr_check, ne_login_phone, ne_import_cookie, ne_logout, ne_like, ne_likelist, ne_comments, ne_comments_latest, ne_comments_page, ne_comment_like, ne_cloud_all, ne_cloud_drive, ne_user_playlists, ne_intelligence, ne_user_detail, ne_liked_songs, ne_download, ne_download_batch, ne_download_cancel, ne_download_dir_get, ne_download_dir_set, ne_download_pick_dir,
            bili_popular, bili_ranking, bili_search, bili_search_filtered, bili_follow, bili_coin, bili_user_videos, bili_view, bili_playurl, bili_playurl_capped, bili_qualities_full, bili_rcmd, bili_qualities, bili_danmaku, bili_subtitles, bili_subtitle, bili_nav, bili_qr_generate, bili_qr_poll, bili_logout,
            bili_related, bili_comments, bili_replies, bili_comment_action, bili_archive_favorite, bili_archive_like, bili_archive_like_set, bili_favorite_folder_create, bili_favorite_folder_delete, bili_favorite_folder_items, bili_folder_has_archive, bili_favorite_folders, bili_favorite_deal, bili_following, bili_history, bili_watch_later_toggle, bili_is_in_later, bili_later, bili_related_tags, bili_dynamic, bili_video_shot,
            proxy_url, fetch_cover, open_external
        ])
        .run(tauri::generate_context!())
        .expect("error while running WPlayer");
}
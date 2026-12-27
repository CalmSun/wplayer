//! WPlayer desktop host: wires the Rust providers to the Vue UI over Tauri IPC.

mod default_player;
mod downloads;
mod extras;
mod mpv;
mod state;
mod updater;

use state::AppState;
use std::sync::Arc;
use std::time::Instant;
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
fn default_player_status() -> default_player::DefaultPlayerStatus { default_player::build_status() }

#[tauri::command]
fn default_player_register() -> Result<default_player::DefaultPlayerStatus, String> { default_player::register_default_player() }

#[tauri::command]
fn default_player_unregister() -> Result<default_player::DefaultPlayerStatus, String> { default_player::unregister_default_player() }

#[tauri::command]
async fn default_player_set_default() -> Result<default_player::DefaultPlayerStatus, String> { tauri::async_runtime::spawn_blocking(default_player::set_default_player).await.map_err(|e| e.to_string())? }

#[tauri::command]
fn default_player_open_settings() -> Result<(), String> { default_player::launch_default_apps_settings() }

#[tauri::command]
fn default_player_take_open_files() -> Vec<String> { default_player::take_open_files() }

#[tauri::command]
async fn library_import_files(state: St<'_>, paths: Vec<String>) -> Result<wplayer_library::OpenedMedia, String> {
    let library = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || library.import_media_files(&paths)).await.map_err(|e| e.to_string())?.map_err(err)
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

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdaterDownloadArgs { url: String, asset_name: Option<String>, asset_size: Option<u64> }

#[tauri::command]
async fn updater_download_start(app: tauri::AppHandle, state: St<'_>, args: UpdaterDownloadArgs) -> Result<updater::DownloadStatus, String> {
    let state = state.inner().clone();
    updater::start_download(app, state, args.url, args.asset_name, args.asset_size).await
}
#[tauri::command]
fn updater_download_status(state: St<'_>) -> updater::DownloadStatus { updater::download_status(&state) }
#[tauri::command]
fn updater_download_cancel(state: St<'_>) { updater::cancel_download(&state); }
#[tauri::command]
fn updater_open_downloaded(state: St<'_>, reveal: Option<bool>) -> Result<(), String> { updater::open_downloaded(&state, reveal.unwrap_or(false)) }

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
        // Merge patches: the style panel and the window-position listener save independently.
        if let Some(st) = app.try_state::<Arc<AppState>>() {
        let mut cfg = st.config.lock().unwrap().clone();
        if let (Some(o), Some(patch)) = (cfg.as_object_mut(), state.as_object()) {
            if patch.contains_key("windowPosition") { o.insert("lyricsWindowPosition".into(), patch["windowPosition"].clone()); }
            let style_patch = patch.iter().filter(|(k, _)| k.as_str() != "windowPosition").map(|(k, v)| (k.clone(), v.clone())).collect::<serde_json::Map<String, serde_json::Value>>();
            if !style_patch.is_empty() {
                if !o.get("lyricsStyle").map(|v| v.is_object()).unwrap_or(false) { o.insert("lyricsStyle".into(), serde_json::json!({})); }
                if let Some(s) = o.get_mut("lyricsStyle").and_then(|v| v.as_object_mut()) { for (k, v) in style_patch { s.insert(k, v); } }
            }
        }
        st.save_config(cfg).map_err(err)?;
        }
        Ok(())
    }
#[tauri::command]
fn lyrics_window_read_state(app: tauri::AppHandle) -> serde_json::Value {
    let cfg = app.try_state::<Arc<AppState>>().map(|st| st.config.lock().unwrap().clone()).unwrap_or_else(|| serde_json::json!({}));
    let mut state = cfg.get("lyricsStyle").cloned().unwrap_or_else(|| serde_json::json!({}));
    if let (Some(o), Some(pos)) = (state.as_object_mut(), cfg.get("lyricsWindowPosition")) { o.insert("windowPosition".into(), pos.clone()); }
    state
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
/// Read embedded lyrics for a library track by its opaque library id. The path is resolved
/// inside the host from the scanned library, never taken from renderer-provided paths.
#[tauri::command]
async fn library_embedded_lyrics(state: St<'_>, id: String) -> Result<Option<wplayer_core::Lyrics>, String> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<wplayer_core::Lyrics>, String> {
        let Some(track) = lib.track(&id).map_err(err)? else { return Ok(None); };
        Ok(wplayer_library::read_embedded_lyrics(std::path::Path::new(&track.file_path)))
    }).await.map_err(err)?
}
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
async fn library_set_video_duration(state: St<'_>, id: String, duration_ms: u64) -> Result<(), String> {
    // Keep SQLite I/O off the UI thread; the history journal also locks this connection briefly.
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || lib.update_video_duration(&id, duration_ms)).await.map_err(err)?.map_err(err)
}

// ── User playlists (SQLite) ─────────────────────────────────────────────
// Each command offloads its blocking SQLite work from the UI event loop. The library's
// connection mutex plus explicit transactions keep concurrent requests consistent.
async fn playlist_db<T, F>(state: &AppState, work: F) -> Result<T, String>
where T: Send + 'static, F: FnOnce(&wplayer_library::Library) -> wplayer_core::Result<T> + Send + 'static {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || work(&lib)).await.map_err(err)?.map_err(err)
}
#[tauri::command]
async fn playlists(state: St<'_>) -> Result<Vec<wplayer_library::Playlist>, String> { playlist_db(&state, |lib| lib.playlists()).await }
#[tauri::command]
async fn playlist_create(state: St<'_>, name: String) -> Result<wplayer_library::Playlist, String> {
    let id = format!("pl:{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    playlist_db(&state, move |lib| lib.create_playlist(&id, &name)).await
}
#[tauri::command]
async fn playlist_delete(state: St<'_>, id: String) -> Result<(), String> { playlist_db(&state, move |lib| lib.delete_playlist(&id)).await }
#[tauri::command]
async fn playlist_items(state: St<'_>, id: String) -> Result<Vec<wplayer_library::PlayEntry>, String> { playlist_db(&state, move |lib| lib.playlist_items(&id)).await }
#[tauri::command]
async fn playlist_reorder(state: St<'_>, id: String, from: i64, to: i64) -> Result<(), String> { playlist_db(&state, move |lib| lib.reorder_playlist_item(&id, from, to)).await }
#[tauri::command]
async fn playlist_rename(state: St<'_>, id: String, name: String) -> Result<(), String> { playlist_db(&state, move |lib| lib.rename_playlist(&id, &name)).await }
#[tauri::command]
async fn playlist_add(state: St<'_>, id: String, item: MediaItem) -> Result<(), String> {
    let json = serde_json::to_string(&item).map_err(err)?;
    playlist_db(&state, move |lib| lib.add_playlist_item(&id, &item.id, &item.title, &json)).await
}
#[tauri::command]
async fn playlist_remove(state: St<'_>, id: String, position: i64) -> Result<(), String> { playlist_db(&state, move |lib| lib.remove_playlist_item(&id, position)).await }
// ── Rust audio engine ───────────────────────────────────────────────────
#[tauri::command]
fn audio_load(state: St<'_>, path: String, track_id: String, autoplay: bool, start_ms: u64, duration_ms: Option<u64>) -> Result<(), String> {
    // Loading is synchronous here, but reserving a generation also cancels an in-flight online load.
    let generation = state.audio.next_generation();
    reset_audio_session(&state);
    let mut req = wplayer_audio::AudioLoadRequest::new(path, track_id).autoplay(autoplay).start_ms(start_ms);
    if let Some(d) = duration_ms { req = req.duration_ms(d); }
    state.audio.load_if_current(req, generation);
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
/// FNV-1a digest used only to shorten a cache scope suffix to a fixed, filename-safe length.
fn cache_scope_suffix(cache_key: &str) -> String {
    match cache_key.split_once('@') {
        None => String::new(),
        Some((_, scope)) if scope.is_empty() => String::new(),
        Some((_, scope)) => {
            let mut hash: u64 = 0xcbf29ce484222325;
            for b in scope.bytes() { hash ^= u64::from(b); hash = hash.wrapping_mul(0x100000001b3); }
            format!("_{:016x}", hash)
        }
    }
}

fn audio_cache_path(state: &AppState, cache_key: &str, ext: &str) -> std::path::PathBuf {
    // Keep the human-readable track id, and append a digest only when a quality/account scope is present,
    // so the same song cached anonymously at 128 kbps cannot shadow a later lossless or signed-in stream.
    audio_cache_dir(state).join(cache_file_name(cache_key, ext))
}

/// Filename inside the cache directory for a track or scoped cache key and container extension.
fn cache_file_name(cache_key: &str, ext: &str) -> String {
    let base = cache_key.split_once('@').map(|(id, _)| id).unwrap_or(cache_key);
    // Non-ASCII ids would collapse to a run of underscores; keep a short stable digest of the raw id so two
    // different tracks can never share the same cache file.
    let ascii_only = base.is_ascii() && !base.chars().any(|c| c.is_ascii_control() || c == '/' || c == '\\');
    let id_part = if ascii_only {
        base.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>()
    } else {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in base.bytes() { h ^= u64::from(b); h = h.wrapping_mul(0x100000001b3); }
        format!("id_{:016x}", h)
    };
    let suffix = cache_scope_suffix(cache_key);
    let ext: String = ext.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    format!("{id_part}{suffix}.{}", if ext.is_empty() { "mp3".into() } else { ext })
}
#[tauri::command]
/// Return a cached audio file only when it is a real, decodable-sized file. When the caller does not
/// pin a single extension, prefer any already-cached container for this track (new downloads use the
/// detected container suffix so FLAC/OGG/M4A streams are labelled honestly for the decoder hint).
fn audio_cache_get(state: St<'_>, track_id: String, ext: Option<String>, cache_key: Option<String>) -> Option<String> {
    let key = cache_key.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(str::to_string).unwrap_or_else(|| track_id.clone());
    let big = |p: &std::path::Path| p.exists() && std::fs::metadata(p).map(|m| m.len() > 1024).unwrap_or(false);
    if let Some(ext) = ext.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
        let path = audio_cache_path(&state, &key, ext);
        return if big(&path) { Some(path.to_string_lossy().to_string()) } else { None };
    }
    // Legacy .mp3 entries remain readable; other known container suffixes are accepted too.
    for candidate in ["mp3", "flac", "ogg", "wav", "m4a"] {
        let path = audio_cache_path(&state, &key, candidate);
        if big(&path) { return Some(path.to_string_lossy().to_string()); }
    }
    None
}
#[tauri::command]
fn audio_cache_clear(state: St<'_>) -> Result<u64, String> {
    let dir = audio_cache_dir(&state);
    let mut freed = 0u64;
    if let Ok(rd) = std::fs::read_dir(&dir) { for e in rd.flatten() { if let Ok(m) = e.metadata() { if m.is_file() { freed += m.len(); let _ = std::fs::remove_file(e.path()); } } } }
    Ok(freed)
}
#[tauri::command]
async fn audio_load_url(state: St<'_>, url: String, track_id: String, autoplay: bool, start_ms: u64, duration_ms: Option<u64>, ext: Option<String>, cache_key: Option<String>) -> Result<String, String> {
    // Reserve this load before awaiting the network: a later next/stop must win over this response.
    let generation = state.audio.next_generation();
    let cache_dir = audio_cache_dir(&state);
    std::fs::create_dir_all(&cache_dir).map_err(err)?;
    // The requested suffix is only a hint; the stored name follows the actual container bytes.
    let _requested_ext = ext;
    // Reuse any already-cached real container for this cache identity so a replay never re-downloads.
    let scope_key = cache_key.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(str::to_string).unwrap_or_else(|| track_id.clone());
    let existing = audio_cache_get(state.clone(), track_id.clone(), None, cache_key.clone());
    let path = match existing {
        Some(found) => std::path::PathBuf::from(found),
        None => {
            let mut req = state.http.get(&url).header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36").header("Referer", "https://music.163.com/");
            if url.contains("bilibili") || url.contains("bilivideo") || url.contains("hdslb") { req = req.header("Referer", "https://www.bilibili.com/"); }
            let resp = req.send().await.map_err(err)?;
            if !resp.status().is_success() { return Err(format!("音频流请求失败: HTTP {}", resp.status())); }
            let bytes = resp.bytes().await.map_err(err)?;
            if bytes.len() < 1024 { return Err("音频流为空或不可用".into()); }
            // Name the file after the container the server actually delivered (NetEase may send FLAC/Ogg/M4A
            // even when an MP3 suffix was requested), so rodio's decoder hint and later lookups stay honest.
            let detected = wplayer_netease::official::audio_extension_from_bytes(&bytes);
            let path = audio_cache_path(&state, &scope_key, detected);
            let tmp = path.with_extension("part");
            std::fs::write(&tmp, &bytes).map_err(err)?;
            std::fs::rename(&tmp, &path).map_err(err)?;
            path
        }
    };
    // Do not clear a newer playback session if this stale request lost the generation race.
    if state.audio.generation() != generation { return Err("播放请求已被更新的操作取代".into()); }
    reset_audio_session(&state);
    let mut req = wplayer_audio::AudioLoadRequest::new(path.to_string_lossy().to_string(), track_id).autoplay(autoplay).start_ms(start_ms);
    if let Some(d) = duration_ms { req = req.duration_ms(d); }
    state.audio.load_if_current(req, generation);
    Ok(path.to_string_lossy().to_string())
}
/// Ensure an audio file is cached locally, downloading it only when missing. Returns its path.
#[tauri::command]
async fn audio_cache_ensure(state: St<'_>, url: String, track_id: String, ext: Option<String>, cache_key: Option<String>) -> Result<String, String> {
    let cache_dir = audio_cache_dir(&state);
    std::fs::create_dir_all(&cache_dir).map_err(err)?;
    // Reuse whatever container was cached for this track; the requested suffix is only a hint.
    let _requested_ext = ext;
    let scope_key = cache_key.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(str::to_string).unwrap_or_else(|| track_id.clone());
    if let Some(found) = audio_cache_get(state.clone(), track_id.clone(), None, cache_key.clone()) { return Ok(found); }
    let mut req = state.http.get(&url).header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36").header("Referer", "https://music.163.com/");
    if url.contains("bilibili") || url.contains("bilivideo") || url.contains("hdslb") { req = req.header("Referer", "https://www.bilibili.com/"); }
    let resp = req.send().await.map_err(err)?;
    if !resp.status().is_success() { return Err(format!("音频流请求失败: HTTP {}", resp.status())); }
    let bytes = resp.bytes().await.map_err(err)?;
    if bytes.len() < 1024 { return Err("音频流为空或不可用".into()); }
    let detected = wplayer_netease::official::audio_extension_from_bytes(&bytes);
    let path = audio_cache_path(&state, &scope_key, detected);
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(err)?;
    std::fs::rename(&tmp, &path).map_err(err)?;
    Ok(path.to_string_lossy().to_string())
}
/// Record which playable item an engine's status belongs to. Called by the player after it has
/// actually handed that item to an engine; unloaded queues or merely opened metadata never arrive here.
/// Polled on the host from real audio-worker snapshots. Metadata notes alone never count a play;
/// the meter must accumulate playing ticks for this exact track id. Persistence is checkpointed
/// after qualification and again when the track reaches its end, so pausing/restarting a session
/// keeps one qualified entry without inflating the counter.
fn record_audio_progress(st: &AppState, status: &wplayer_core::AudioStatus) {
    let Some(track_id) = status.track_id.as_deref() else { return; };
    // Every recorder mutation uses this same shared mutex (load reset, metadata note, writer).
    let mut rec = match st.listening_shared.try_lock() { Ok(guard) => guard, Err(_) => return };
    let Some(item) = rec.items.get("audio").cloned().filter(|it| it.id == track_id && it.kind == wplayer_core::MediaKind::Audio) else { return; };
    if rec.current.as_deref() != Some(track_id) {
        rec.current = Some(track_id.to_string());
        rec.meter.begin(Some(track_id.to_string()), status.duration_ms.max(item.duration_ms));
        rec.last_persist = None;
    }
    let playing = matches!(status.state, wplayer_core::AudioState::Playing);
    let ended = matches!(status.state, wplayer_core::AudioState::Ended);
    // A new load of the same id (replay, previous/next, restart) starts a new session; the engine
    // status resets to Loading/position 0 when that happens. Never carry qualification across it.
    let newly_qualified = rec.meter.observe(Instant::now(), status.position_ms, status.duration_ms.max(item.duration_ms), playing);
    let qualified = rec.meter.is_qualified();
    let should_persist = newly_qualified || (qualified && ended && rec.last_persist.is_none());
    if !should_persist { return; }
    // Qualification and the end-of-file update both happen inside one engine load. A later load
    // resets the meter through reset_audio_session before the new file can report progress.
    rec.last_persist = Some(Instant::now());
    let position = rec.meter.qualified_position(status.position_ms).unwrap_or(status.position_ms);
    let epoch = rec.audio_epoch;
    drop(rec);
    let lib = st.library.clone();
    let at = wplayer_library::unix_ms_now();
    let handle = st.app_handle.clone();
    let listening = st.listening_shared.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // The same recorder mutex is taken by reset_audio_session before a new load/stop. Holding
        // it across the quick SQLite transaction makes the epoch check + write atomic with that reset.
        let rec = match listening.lock() { Ok(g) => g, Err(_) => return };
        if rec.audio_epoch != epoch { return; }
        if lib.record_listening(&item, position, at, true).is_ok() { let _ = handle.emit("wplayer:history-changed", ()); }
    });
}
#[tauri::command]
fn history_note_playback(state: St<'_>, item: MediaItem) {
    let engine = if item.source == wplayer_core::Source::Local && item.kind == wplayer_core::MediaKind::Video { "video" } else { "audio" };
    let mut rec = state.listening_shared.lock().unwrap();
    // Small bounded map: drop metadata for previous sessions when it grows.
    if rec.items.len() > 128 { rec.items.clear(); }
    if engine == "video" { rec.video_recorded = false; rec.video_load_seq = mpv::current_load_seq(); rec.video_meter.begin(Some(item.id.clone()), item.duration_ms); }
    if engine == "audio" { rec.audio_epoch = rec.audio_epoch.wrapping_add(1); rec.meter.begin(None, 0); rec.current = None; rec.last_persist = None; }
    rec.items.insert(engine.to_string(), item);
}
#[tauri::command]
async fn listening_history(state: St<'_>, limit: Option<u32>) -> Result<Vec<wplayer_library::ListeningEntry>, String> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || lib.listening_history(limit.unwrap_or(200))).await.map_err(err)?.map_err(err)
}
#[tauri::command]
async fn listening_clear(state: St<'_>) -> Result<u32, String> {
    let lib = state.library.clone();
    tauri::async_runtime::spawn_blocking(move || lib.clear_listening_history()).await.map_err(err)?.map_err(err)
}
/// Observe native local-video progress from the UI's mpv polling. Frame dimensions, duration,
/// position, pause and end are read from the engine here, never trusted from renderer payload.
/// The video meter must accumulate real playing wall time before writing one entry per load.
#[tauri::command]
async fn history_note_video(state: St<'_>, id: String, load_seq: u64) -> Result<bool, String> {
    let item = state.listening_shared.lock().unwrap().items.get("video").cloned();
    let Some(item) = item.filter(|it| it.id == id && it.source == wplayer_core::Source::Local && it.kind == wplayer_core::MediaKind::Video) else { return Ok(false); };
    if load_seq == 0 || mpv::current_load_seq() != load_seq { return Ok(false); }
    // Sample the real native state. An unavailable/failed/stalled or zero-frame open never counts.
    let snapshot = match tauri::async_runtime::spawn_blocking(mpv::current_state).await { Ok(s) => s, Err(_) => return Ok(false) };
    if !snapshot.active || snapshot.load_seq != load_seq || snapshot.video_w == 0 || snapshot.video_h == 0 { return Ok(false); }
    if snapshot.position_ms == 0 || snapshot.duration_ms == 0 { return Ok(false); }
    let playing = !snapshot.paused && !snapshot.ended;
    let pos = snapshot.position_ms.min(snapshot.duration_ms);
    let mut snapshot_item = item; snapshot_item.duration_ms = snapshot.duration_ms;
    let lib = state.library.clone();
    let listening = state.listening_shared.clone();
    let written = tauri::async_runtime::spawn_blocking(move || -> Result<i64, String> {
        let mut rec = listening.lock().unwrap();
        if rec.video_recorded || rec.video_load_seq != load_seq || mpv::current_load_seq() != load_seq { return Ok(0); }
        // Quick threshold check avoids spawning one SQLite write per 200ms poll after the file is seen.
        // A real end of file also counts once; otherwise require accumulated playing time (or
        // native position progress at/above the qualification policy for short clips).
        let _ = rec.video_meter.observe(Instant::now(), pos, snapshot.duration_ms, playing);
        let elapsed = rec.video_meter.is_qualified();
        if !elapsed && !(snapshot.ended && pos > 0) { return Ok(0); }
        let at = wplayer_library::unix_ms_now();
        let id = lib.record_listening(&snapshot_item, pos, at, true).map_err(|e| e.to_string())?;
        rec.video_recorded = true;
        Ok(id)
    }).await.map_err(err)?.map_err(err)?;
    if written > 0 { let _ = state.app_handle.emit("wplayer:history-changed", ()); }
    Ok(written > 0)
}
/// A real engine load always opens a fresh listening session, including replaying the same id.
fn reset_audio_session(st: &AppState) {
    let mut rec = st.listening_shared.lock().unwrap();
    rec.audio_epoch = rec.audio_epoch.wrapping_add(1);
    rec.meter.begin(None, 0);
    rec.current = None; rec.last_persist = None;
}
#[tauri::command]
fn audio_play(state: St<'_>) { state.audio.play(); }
#[tauri::command]
fn audio_pause(state: St<'_>) { state.audio.pause(); }
#[tauri::command]
fn audio_toggle(state: St<'_>) { state.audio.toggle(); }
#[tauri::command]
fn audio_stop(state: St<'_>) { reset_audio_session(&state); state.audio.stop_and_invalidate(); }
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
async fn ne_similar_songs(state: St<'_>, id: i64, limit: Option<u32>, offset: Option<u32>) -> Result<Vec<MediaItem>, String> { state.netease.similar_songs(id, limit.unwrap_or(10), offset.unwrap_or(0)).await.map_err(err) }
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
async fn ne_comments_latest(state: St<'_>, id: i64, limit: Option<u32>, offset: Option<u32>) -> Result<wplayer_netease::CommentPage, String> { state.netease.comments_sorted(id, limit.unwrap_or(20), offset.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn ne_comment_like(state: St<'_>, song_id: i64, comment_id: String, like: bool) -> Result<(), String> { state.netease.like_comment(song_id, &comment_id, like).await.map_err(err) }
#[tauri::command]
async fn ne_intelligence(state: St<'_>, song_id: i64, playlist_id: Option<i64>) -> Result<Vec<MediaItem>, String> { state.netease.intelligence_list(song_id, playlist_id.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn ne_user_detail(state: St<'_>, uid: i64) -> Result<serde_json::Value, String> { state.netease.user_detail(uid).await.map_err(err) }
#[tauri::command]
async fn ne_liked_songs(state: St<'_>, uid: i64) -> Result<Vec<MediaItem>, String> { state.netease.liked_songs(uid).await.map_err(err) }
fn download_dir(state: &AppState) -> std::path::PathBuf {
    let cfg = state.config.lock().unwrap();
    cfg.get("downloadDir").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| state.data_dir.join("downloads").join("netease"))
}
/// Download into an isolated host directory, then publish atomically under a fresh name. The
/// destination is read from config; all blocking filesystem operations run off the async loop.
async fn fetch_to_staging(netease: &wplayer_netease::NeteaseClient, staging_root: &std::path::Path, song_id: i64, quality: wplayer_netease::Quality) -> Result<std::path::PathBuf, String> {
    let stage = downloads::new_stage_dir(staging_root, song_id);
    // Covers failures inside the downloader and cancellation while the request is in flight.
    let mut cleanup = StageCleanup::for_stage(&stage);
    let stem = stage.join("audio");
    netease.download_song(song_id, quality, &stem).await.map_err(err)?;
    // Resolve the completed audio from this operation's own staging folder (the downloader
    // appends the real container extension to the reserved stem); never guess a global path.
    let staged = downloads::staged_files(&stage);
    if staged.len() != 1 { return Err(if staged.is_empty() { "下载完成但未找到有效的暂存音频".to_string() } else { "下载暂存目录存在多个音频，无法确认目标文件".to_string() }); }
    let path = staged.into_iter().next().unwrap();
    cleanup.disarm();
    Ok(path)
}
/// Clean an unpublished staging folder on every early exit (failure or cancellation). Once audio
/// is published, cleanup is best-effort and the user-visible result never depends on it.
struct StageCleanup { dir: Option<std::path::PathBuf> }
impl StageCleanup {
    fn for_stage(stage: &std::path::Path) -> Self { Self { dir: Some(stage.to_path_buf()) } }
    fn new(staged: &std::path::Path) -> Self { Self { dir: staged.parent().map(|p| p.to_path_buf()) } }
    fn disarm(&mut self) { self.dir = None; }
}
impl Drop for StageCleanup {
    fn drop(&mut self) { if let Some(dir) = self.dir.take() { let _ = std::fs::remove_dir_all(dir); } }
}
#[tauri::command]
async fn ne_download(state: St<'_>, song_id: i64, quality: Option<String>, name: Option<String>) -> Result<downloads::SavedDownload, String> {
    if song_id <= 0 { return Err("无效的歌曲 ID".into()); }
    let _permit = state.downloads.try_acquire()?;
    let staging = state.netease.download_staging().ok_or_else(|| "下载暂存目录不可用".to_string())?;
    let title = name.unwrap_or_else(|| format!("song-{song_id}"));
    let q = wplayer_netease::Quality::from_str_loose(quality.as_deref().unwrap_or("exhigh"));
    let staged = fetch_to_staging(&state.netease, &staging, song_id, q).await?;
    let mut cleanup = StageCleanup::new(&staged);
    let ext = staged.extension().and_then(|x| x.to_str()).unwrap_or("mp3").to_string();
    let lyrics = state.netease.lyric(song_id).await.map_err(err);
    let dir = download_dir(&state);
    let result = tauri::async_runtime::spawn_blocking(move || downloads::publish_staged(&staged, &dir, &title, &ext, lyrics)).await.map_err(err)??;
    cleanup.disarm();
    Ok(result)
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NeDownloadItem { song_id: i64, name: Option<String> }
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DownloadRequest { items: Vec<NeDownloadItem>, quality: Option<String>, run_id: Option<u64> }
#[tauri::command]
async fn ne_download_batch(app: tauri::AppHandle, state: St<'_>, request: DownloadRequest) -> Result<serde_json::Value, String> {
    let DownloadRequest { items, quality, run_id } = request;
    if items.is_empty() { return Ok(serde_json::json!({"ok": 0, "failed": [], "paths": [], "cancelled": false, "total": 0, "processed": 0, "lyricsSaved": 0, "lyricsNone": 0, "lyricsFailed": 0, "lyricsWarnings": []})); }
    let staging = state.netease.download_staging().ok_or_else(|| "下载暂存目录不可用".to_string())?;
    // The permit is owned and can be held across awaits. Keep the std mutex guard local to this
    // setup scope so the async command remains Send; it is never held during network or file I/O.
    let permit = state.downloads.try_acquire()?;
    let cancel_id = state.downloads.begin_batch_id();
    // If the command future is dropped (e.g. window teardown), clear only this batch's token.
    let _finish = downloads::BatchFinish { coordinator: state.downloads.clone(), id: cancel_id, _permit: permit };
    let q = wplayer_netease::Quality::from_str_loose(quality.as_deref().unwrap_or("exhigh"));
    let total = items.len();
    let mut ok = 0usize; let mut paths: Vec<String> = Vec::new(); let mut failed: Vec<serde_json::Value> = Vec::new(); let mut cancelled = false;
    let mut lyrics_saved = 0usize; let mut lyrics_none = 0usize; let mut lyrics_failed = 0usize; let mut lyrics_warnings: Vec<serde_json::Value> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if state.downloads.batch_cancelled(cancel_id) { cancelled = true; break; }
        let title = item.name.clone().unwrap_or_else(|| format!("song-{}", item.song_id));
        let _ = app.emit("ne-download-progress", serde_json::json!({"done": i, "total": total, "name": title, "status": "downloading", "runId": run_id}));
        let staged = match fetch_to_staging(&state.netease, &staging, item.song_id, q).await {
            Ok(path) => path,
            Err(e) => {
                failed.push(serde_json::json!({"songId": item.song_id, "name": title, "error": e}));
                let _ = app.emit("ne-download-progress", serde_json::json!({"done": i + 1, "total": total, "name": title, "status": "failed", "runId": run_id}));
                continue;
            }
        };
        let mut cleanup = StageCleanup::new(&staged);
        let ext = staged.extension().and_then(|x| x.to_str()).unwrap_or("mp3").to_string();
        let lyrics = state.netease.lyric(item.song_id).await.map_err(err);
        let dir = download_dir(&state);
        let publish_title = title.clone();
        let outcome = tauri::async_runtime::spawn_blocking(move || downloads::publish_staged(&staged, &dir, &publish_title, &ext, lyrics)).await.map_err(err);
        match outcome {
            Ok(Ok(saved)) => {
                cleanup.disarm();
                ok += 1; paths.push(saved.path.clone());
                match saved.lyrics_status {
                    "saved" => lyrics_saved += 1,
                    "none" => lyrics_none += 1,
                    _ => {
                        lyrics_failed += 1;
                        let warning = saved.lyrics_warning.clone().unwrap_or_else(|| "歌词保存失败".into());
                        lyrics_warnings.push(serde_json::json!({"name": title, "error": warning}));
                    }
                }
                let _ = app.emit("ne-download-progress", serde_json::json!({"done": i + 1, "total": total, "name": title, "status": "ok", "lyricsStatus": saved.lyrics_status, "lyricsWarning": saved.lyrics_warning, "runId": run_id}));
            }
            Ok(Err(e)) => {
                drop(cleanup);
                failed.push(serde_json::json!({"songId": item.song_id, "name": title, "error": e}));
                let _ = app.emit("ne-download-progress", serde_json::json!({"done": i + 1, "total": total, "name": title, "status": "failed", "runId": run_id}));
            }
            Err(e) => {
                drop(cleanup);
                return Err(e.to_string());
            }
        }
    }
    Ok(serde_json::json!({"ok": ok, "failed": failed, "paths": paths, "cancelled": cancelled, "total": total, "processed": ok + failed.len(), "lyricsSaved": lyrics_saved, "lyricsNone": lyrics_none, "lyricsFailed": lyrics_failed, "lyricsWarnings": lyrics_warnings}))
}
#[tauri::command]
fn ne_download_cancel(state: St<'_>) { state.downloads.cancel_batch(); }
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
async fn bili_popular_page(state: St<'_>, page: Option<u32>, limit: Option<u32>) -> Result<wplayer_bilibili::PopularPage, String> { state.bilibili.popular_page(page.unwrap_or(1), limit.unwrap_or(24)).await.map_err(err) }
#[tauri::command]
async fn bili_ranking(state: St<'_>, limit: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.ranking(limit.unwrap_or(24)).await.map_err(err) }
#[tauri::command]
async fn bili_ranking_for(state: St<'_>, rid: Option<i64>, limit: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.ranking_for(rid.unwrap_or(0), limit.unwrap_or(24)).await.map_err(err) }
#[tauri::command]
async fn bili_search_filtered(state: St<'_>, keyword: String, limit: Option<u32>, page: Option<u32>, order: Option<String>, duration: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.search_filtered(&keyword, limit.unwrap_or(24), page.unwrap_or(1), order.as_deref(), duration).await.map_err(err) }
#[tauri::command]
async fn bili_search_page(state: St<'_>, keyword: String, limit: Option<u32>, page: Option<u32>, order: Option<String>, duration: Option<u32>) -> Result<wplayer_bilibili::SearchPage, String> { state.bilibili.search_page(&keyword, limit.unwrap_or(24), page.unwrap_or(1), order.as_deref(), duration).await.map_err(err) }
#[tauri::command]
async fn bili_follow(state: St<'_>, mid: i64, follow: bool) -> Result<(), String> { state.bilibili.follow_user(mid, follow).await.map_err(err) }
#[tauri::command]
async fn bili_coin(state: St<'_>, aid: i64, multiply: Option<u32>, also_like: Option<bool>) -> Result<(), String> { state.bilibili.coin_video(aid, multiply.unwrap_or(1), also_like.unwrap_or(false)).await.map_err(err) }
#[tauri::command]
async fn bili_user_videos(state: St<'_>, mid: i64, page: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.user_videos(mid, page.unwrap_or(1)).await.map_err(err) }
#[tauri::command]
async fn bili_user_videos_page(state: St<'_>, mid: i64, page: Option<u32>) -> Result<wplayer_bilibili::UserVideosPage, String> { state.bilibili.user_videos_page(mid, page.unwrap_or(1)).await.map_err(err) }
#[tauri::command]
async fn bili_search(state: St<'_>, keyword: String, limit: Option<u32>, page: Option<u32>) -> Result<Vec<MediaItem>, String> { state.bilibili.search(&keyword, limit.unwrap_or(24), page.unwrap_or(1)).await.map_err(err) }
#[tauri::command]
async fn bili_bangumi_timeline(state: St<'_>) -> Result<Vec<wplayer_bilibili::BangumiDay>, String> { state.bilibili.bangumi_timeline().await.map_err(err) }
#[tauri::command]
async fn bili_bangumi_index(state: St<'_>, season_type: u32, page: u32, pagesize: u32, order: u32) -> Result<wplayer_bilibili::BangumiIndexPage, String> { state.bilibili.bangumi_index(season_type, page, pagesize, order).await.map_err(err) }
#[tauri::command]
async fn bili_bangumi_detail(state: St<'_>, season_id: i64) -> Result<wplayer_bilibili::BangumiDetail, String> { state.bilibili.bangumi_detail(season_id).await.map_err(err) }
#[tauri::command]
async fn bili_bangumi_playurl(state: St<'_>, ep_id: i64, qn: Option<u32>, cap: Option<u32>) -> Result<wplayer_bilibili::PlayInfo, String> { state.bilibili.bangumi_playurl(ep_id, qn.unwrap_or(80), cap.unwrap_or(0)).await.map_err(err) }
#[tauri::command]
async fn bili_bangumi_qualities(state: St<'_>, ep_id: i64, preferred: Option<u32>) -> Result<Vec<wplayer_bilibili::QualityOption>, String> { state.bilibili.bangumi_qualities(ep_id, preferred.unwrap_or(80)).await.map_err(err) }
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
async fn bili_view_points(state: St<'_>, bvid: String, cid: i64, aid: i64) -> Result<Vec<wplayer_bilibili::ViewPoint>, String> { state.bilibili.player_view_points(&bvid, cid, aid).await.map_err(err) }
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
async fn bili_favorite_folder_items_page(state: St<'_>, folder_id: i64, page: Option<u32>, limit: Option<u32>) -> Result<wplayer_bilibili::FavoriteItemsPage, String> { state.bilibili.folder_items_page(folder_id, page.unwrap_or(1), limit.unwrap_or(20)).await.map_err(err) }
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
async fn proxy_url(state: St<'_>, url: String, referer: Option<String>, backups: Option<Vec<String>>) -> Result<String, String> {
    let referer = referer.as_deref().unwrap_or("https://www.bilibili.com/");
    Ok(match backups {
        Some(mirrors) if !mirrors.is_empty() => state.proxy.register_failover(&url, &mirrors, referer, ""),
        _ => state.proxy.register_with(&url, referer, ""),
    })
}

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
async fn mpv_load_danmaku(state: St<'_>, ass: String, seq: Option<u64>) -> Result<(), String> {
    let dir = state.data_dir.join("danmaku-cache");
    tauri::async_runtime::spawn_blocking(move || mpv::load_danmaku(&dir, &ass, seq)).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn mpv_load_subtitle(state: St<'_>, ass: Option<String>) -> Result<(), String> {
    let dir = state.data_dir.join("subtitle-cache");
    tauri::async_runtime::spawn_blocking(move || mpv::load_subtitle(&dir, ass.as_deref())).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn mpv_snapshot(state: St<'_>) -> Result<String, String> {
    let dir = state.data_dir.join("snapshots");
    tauri::async_runtime::spawn_blocking(move || mpv::snapshot_data_url(&dir)).await.map_err(|e| e.to_string())?
}
#[tauri::command]
async fn mpv_add_subtitle(path: String) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::command(&["sub-add", &path, "select"])).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_audio_add(url: String) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::command(&["audio-add", &url, "select"])).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_set_option(name: String, value: String) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::set_string(&name, &value)).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_set_hwdec(mode: String) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::set_hwdec_mode(&mode)).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_get_hwdec() -> String { mpv::get_string_prop("hwdec") }
#[tauri::command]
async fn mpv_set_video_sync(mode: String) -> Result<(), String> { tauri::async_runtime::spawn_blocking(move || mpv::set_video_sync(&mode)).await.map_err(|e| e.to_string())? }
#[tauri::command]
async fn mpv_get_video_sync() -> String { mpv::get_string_prop("video-sync") }
#[tauri::command]
async fn mpv_diag() -> mpv::MpvDiag { tauri::async_runtime::spawn_blocking(mpv::diag_snapshot).await.unwrap_or_else(|_| mpv::MpvDiag { lines: vec![], hwdec: String::new(), video_sync: String::new(), hwdec_current: String::new(), vo: String::new(), display_sync: false, video_w: 0, video_h: 0, fps: 0.0, decoder_drops: 0, vo_drops: 0, active: false }) }
#[tauri::command]
async fn mpv_stop() { let _ = tauri::async_runtime::spawn_blocking(|| { let _ = mpv::idle(); mpv::stop(); }).await; }
/// Build the main window programmatically so a portable/QA profile can keep its WebView2 data
/// (localStorage, GPU shader cache, cookies for tauri://localhost) inside its own directory.
/// Without this, every WPLAYER_DATA_DIR run shared %LOCALAPPDATA%\app.wplayer.desktop\EBWebView,
/// leaking UI preferences between test profiles and the real user profile. The normal profile still
/// uses app_local_data_dir (Tauri's default), so existing users keep their storage untouched.
fn create_main_window(app: &tauri::App, isolated_data_dir: Option<std::path::PathBuf>) -> Result<tauri::WebviewWindow, String> {
    #[cfg(debug_assertions)]
    let url = tauri::WebviewUrl::External("http://localhost:1420/index.html".parse().unwrap());
    #[cfg(not(debug_assertions))]
    let url = tauri::WebviewUrl::App("index.html".into());
    let mut builder = tauri::WebviewWindowBuilder::new(app, "main", url)
        .title("WPlayer").inner_size(1480.0, 920.0).min_inner_size(1120.0, 700.0).center()
        .decorations(false).shadow(true).resizable(true).visible(true);
    // Windows: a transparent WebView without a redirection bitmap lets DOM bars float over the picture. The
    // mpv host is a separate top-level window kept directly behind the main window (see mpv.rs), so the native
    // picture is composited by DWM normally and shows through the transparent WebView pixels. A WS_CHILD mpv
    // host under this window would not be composited at all (the v0.2.1 picture-loss bug).
    #[cfg(windows)]
    { builder = builder.transparent(true).no_redirection_bitmap(true); }
    #[cfg(not(windows))]
    { builder = builder.transparent(false); }
    builder = builder;
    if let Some(dir) = isolated_data_dir {
        let _ = std::fs::create_dir_all(&dir);
        builder = builder.data_directory(dir);
    }
    builder.build().map_err(|e| e.to_string())
}


fn main_window(app: &tauri::App) -> Option<tauri::WebviewWindow> { app.get_webview_window("main") }

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let isolated_profile_start = std::env::var_os("WPLAYER_DATA_DIR").map(std::path::PathBuf::from).filter(|p| p.is_absolute()).is_some();
    let mut builder = tauri::Builder::default();
    // Isolated QA profiles must not steal files from the normal user instance (the plugin mutex id is app-wide).
    // WPLAYER_SINGLE_INSTANCE_TEST lets an isolated QA profile opt into the lock to verify forwarding without touching real user data.
    if !isolated_profile_start || std::env::var_os("WPLAYER_SINGLE_INSTANCE_TEST").is_some() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let files = default_player::media_args(args, Some(std::path::Path::new(&cwd)));
            if !files.is_empty() { default_player::push_open_files(files.clone()); }
            if let Some(win) = app.get_webview_window("main") { let _ = win.show(); let _ = win.unminimize(); let _ = win.set_focus(); }
            if !files.is_empty() { let _ = app.emit("wplayer://open-files", files); }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let default_data_dir = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("wplayer"));
            // Optional explicit profile directory for isolated portable/QA runs; never changes the default.
            // Only an absolute path is accepted, and the UI is told about it via app_info.dataDir.
            let explicit_profile = std::env::var_os("WPLAYER_DATA_DIR").map(std::path::PathBuf::from).filter(|p| p.is_absolute());
            let isolated_webview_dir = explicit_profile.as_ref().map(|d| d.join("webview2"));
            let data_dir = explicit_profile.unwrap_or(default_data_dir);
            let _ = std::fs::create_dir_all(&data_dir);
            // Config no longer lists the main window: it is built here for every platform so Windows can
            // pass an isolated WebView2 data directory for explicit profiles while normal runs use Tauri's default.
            if app.get_webview_window("main").is_none() {
                if let Err(e) = create_main_window(app, isolated_webview_dir) { eprintln!("[wplayer] main window creation failed: {e}"); }
            }
            let (state, _) = AppState::init(&data_dir, app.handle().clone());
            app.manage(Arc::new(state));
            // Files passed by Explorer/Open With or a second launch. Isolated QA profiles accept CLI files but
            // never register as the default or receive WM_COPYDATA from the normal instance.
            default_player::push_open_files(default_player::media_args(std::env::args(), std::env::current_dir().ok().as_deref()));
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
                    record_audio_progress(&st, &status);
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
            ping, app_info, pick_folder, save_prefs, check_update, updater_download_start, updater_download_status, updater_download_cancel, updater_open_downloaded, default_player_status, default_player_register, default_player_unregister, default_player_set_default, default_player_open_settings, default_player_take_open_files, library_import_files,
            mpv_available, mpv_open, mpv_state, mpv_set_pause, mpv_seek, mpv_set_bounds, mpv_set_volume, mpv_set_rate, mpv_set_sub_visibility, mpv_add_subtitle, mpv_load_danmaku, mpv_load_subtitle, mpv_snapshot, mpv_audio_add, mpv_set_option, mpv_set_hwdec, mpv_get_hwdec, mpv_set_video_sync, mpv_get_video_sync, mpv_diag, mpv_stop,
            lyrics_window_set, lyrics_window_state, lyrics_window_drag, lyrics_window_set_locked, lyrics_window_get_locked, lyrics_window_save_state, lyrics_window_read_state, lyrics_broadcast, lyrics_window_set_passthrough, lyrics_window_debug, tray_set_title,
            eq_get, eq_set,
            library_tracks, library_embedded_lyrics, library_videos, library_albums, library_artists, library_scan, library_scan_configured, library_mark_played, library_set_video_duration, history_note_playback, history_note_video, listening_history, listening_clear,
            playlists, playlist_create, playlist_delete, playlist_items, playlist_add, playlist_remove, playlist_reorder, playlist_rename,
            audio_load, audio_load_url, audio_cache_get_dir, audio_cache_set_dir, audio_cache_get, audio_cache_clear, audio_cache_ensure, audio_play, audio_pause, audio_toggle, audio_stop, audio_seek, audio_set_volume, audio_status, audio_spectrum,
            ne_search, ne_hot_search, ne_similar_songs, ne_song_url, ne_lyric, ne_toplist, ne_playlist, ne_recommended, ne_recommend_songs, ne_account, ne_qr_key, ne_qr_check, ne_login_phone, ne_import_cookie, ne_logout, ne_like, ne_likelist, ne_comments, ne_comments_latest, ne_comments_page, ne_comment_like, ne_cloud_all, ne_cloud_drive, ne_user_playlists, ne_intelligence, ne_user_detail, ne_liked_songs, ne_download, ne_download_batch, ne_download_cancel, ne_download_dir_get, ne_download_dir_set, ne_download_pick_dir,
            bili_popular, bili_popular_page, bili_ranking, bili_ranking_for, bili_search, bili_search_filtered, bili_search_page, bili_follow, bili_coin, bili_user_videos, bili_user_videos_page, bili_view, bili_playurl, bili_bangumi_timeline, bili_bangumi_index, bili_bangumi_detail, bili_bangumi_playurl, bili_bangumi_qualities, bili_playurl_capped, bili_qualities_full, bili_rcmd, bili_qualities, bili_danmaku, bili_subtitles, bili_subtitle, bili_view_points, bili_nav, bili_qr_generate, bili_qr_poll, bili_logout,
            bili_related, bili_comments, bili_replies, bili_comment_action, bili_archive_favorite, bili_archive_like, bili_archive_like_set, bili_favorite_folder_create, bili_favorite_folder_delete, bili_favorite_folder_items, bili_favorite_folder_items_page, bili_folder_has_archive, bili_favorite_folders, bili_favorite_deal, bili_following, bili_history, bili_watch_later_toggle, bili_is_in_later, bili_later, bili_related_tags, bili_dynamic, bili_video_shot,
            proxy_url, fetch_cover, open_external
        ])
        .run(tauri::generate_context!())
        .expect("error while running WPlayer");
}

#[cfg(test)]
mod audio_cache_tests {
    use super::*;
    #[test]
    fn cache_scope_separates_quality_and_account() {
        let anonymous_exhigh = cache_file_name("ne:5247627@exhigh@u0", "mp3");
        let anonymous_lossless = cache_file_name("ne:5247627@lossless@u0", "mp3");
        let member_lossless = cache_file_name("ne:5247627@lossless@u42", "mp3");
        assert!(anonymous_exhigh.starts_with("ne_5247627_"));
        assert!(anonymous_exhigh.ends_with(".mp3"));
        assert_eq!(cache_file_name("ne:5247627", "mp3"), "ne_5247627.mp3");
        let cjk_a = cache_file_name("本地:歌曲一", "flac");
        let cjk_b = cache_file_name("本地:歌曲二", "flac");
        assert_ne!(cjk_a, cjk_b, "non-ASCII ids must not collapse to the same underscore filename");
        assert!(cjk_a.starts_with("id_") && cjk_a.ends_with(".flac"));
        assert_ne!(anonymous_lossless, anonymous_exhigh);
        assert_ne!(member_lossless, anonymous_lossless);
        assert!(anonymous_lossless.starts_with("ne_5247627_"));
        assert_eq!(cache_file_name("ne:5247627@exhigh@u0", "flac"), anonymous_exhigh.replace(".mp3", ".flac"));
        assert_eq!(cache_file_name("ne:5247627", "mp3"), "ne_5247627.mp3");
        assert_eq!(cache_file_name("ne:5247627", ""), "ne_5247627.mp3");
        assert_eq!(cache_file_name("ne:5247627", "f/l\\ac"), "ne_5247627.flac");
    }
}

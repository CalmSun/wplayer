//! Desktop extras: tray icon, global media keys, updater check and IPC helpers.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use wplayer_core::AudioState;

use crate::state::AppState;

/// Emit a global media-key action to the frontend (play_pause / next / prev / stop).
pub fn emit_media_key(app: &AppHandle, action: &str) { let _ = app.emit("media://key", action); }

/// Build the system tray with a compact menu and media controls.
pub fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let show = MenuItemBuilder::with_id("show", "显示 / 隐藏 WPlayer").build(app)?;
    let play = MenuItemBuilder::with_id("play_pause", "播放 / 暂停").build(app)?;
    let next = MenuItemBuilder::with_id("next", "下一首").build(app)?;
    let prev = MenuItemBuilder::with_id("prev", "上一首").build(app)?;
    let lyrics = MenuItemBuilder::with_id("desktop_lyrics", "桌面歌词 开 / 关").build(app)?;
    let lyrics_lock = MenuItemBuilder::with_id("lyrics_lock", "解锁 / 锁定桌面歌词").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "退出 WPlayer").build(app)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = MenuBuilder::new(app).item(&show).item(&sep1).item(&play).item(&prev).item(&next).item(&sep2).item(&lyrics).item(&lyrics_lock).item(&quit).build()?;
    let icon = app.default_window_icon().cloned();
    let mut builder = TrayIconBuilder::with_id("wplayer-tray").tooltip("WPlayer · 极光声场").menu(&menu).show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            match event.id().as_ref() {
                "show" => toggle_main_window(app),
                "play_pause" => emit_media_key(app, "play_pause"),
                "next" => emit_media_key(app, "next"),
                "prev" => emit_media_key(app, "prev"),
                "desktop_lyrics" => { let _ = app.emit("lyrics://toggle", ()); }
                "lyrics_lock" => { let _ = app.emit("lyrics://lock-toggle", ()); }
                "quit" => { app.exit(0); }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event { toggle_main_window(tray.app_handle()); }
        });
    if let Some(icon) = icon { builder = builder.icon(icon); }
    builder.build(app)?;
    Ok(())
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let visible = win.is_visible().unwrap_or(true);
        let minimized = win.is_minimized().unwrap_or(false);
        if visible && !minimized { let _ = win.hide(); } else { let _ = win.show(); let _ = win.unminimize(); let _ = win.set_focus(); }
    }
}

/// Register global media shortcuts. Conflicts with other applications are reported as warnings, never fatal.
pub fn setup_global_shortcuts(app: &tauri::App) {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
    let handle = app.handle().clone();
    let combos: [(&str, Modifiers, Code); 6] = [
        ("play_pause", Modifiers::ALT, Code::Space),
        ("next", Modifiers::ALT | Modifiers::SHIFT, Code::ArrowRight),
        ("prev", Modifiers::ALT | Modifiers::SHIFT, Code::ArrowLeft),
        ("stop", Modifiers::ALT | Modifiers::SHIFT, Code::Space),
        ("desktop_lyrics", Modifiers::ALT | Modifiers::SHIFT, Code::KeyL),
        ("lyrics_lock", Modifiers::ALT | Modifiers::SHIFT, Code::KeyU),
    ];
    for (action, m, code) in combos {
        let sc = Shortcut::new(Some(m), code);
        let h = handle.clone();
        let act = action.to_string();
        if let Err(e) = app.global_shortcut().on_shortcut(sc, move |_app, _sc, event| {
            if event.state() == ShortcutState::Pressed { emit_media_key(&h, &act); }
        }) { eprintln!("[wplayer] global shortcut {action} unavailable: {e}"); }
    }
}

/// Check GitHub Releases for a newer version. Returns { current, latest, hasUpdate, url, notes, publishedAt, error? }.
pub async fn check_update(state: &AppState, current: &str) -> serde_json::Value {
    let req = state.http.get("https://api.github.com/repos/CalmSun/wplayer/releases/latest")
        .header("User-Agent", "WPlayer-Updater").header("Accept", "application/vnd.github+json");
    match req.send().await {
        Ok(resp) if resp.status().is_success() => match resp.json::<serde_json::Value>().await {
            Ok(v) => {
                let latest = v.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").trim_start_matches('v').to_string();
                let has_update = !latest.is_empty() && version_gt(&latest, current);
                let asset_url = v.get("assets").and_then(|a| a.as_array()).and_then(|arr| arr.iter().find(|a| a.get("name").and_then(|n| n.as_str()).map(|n| n.ends_with("-setup.exe")).unwrap_or(false))).and_then(|a| a.get("browser_download_url")).and_then(|u| u.as_str()).unwrap_or("").to_string();
                serde_json::json!({ "current": current, "latest": latest, "hasUpdate": has_update, "url": v.get("html_url").and_then(|u| u.as_str()).unwrap_or("https://github.com/CalmSun/wplayer/releases"), "assetUrl": asset_url, "notes": v.get("body").and_then(|b| b.as_str()).unwrap_or("").chars().take(1200).collect::<String>(), "publishedAt": v.get("published_at").and_then(|p| p.as_str()).unwrap_or("") })
            }
            Err(e) => serde_json::json!({ "current": current, "error": format!("更新信息解析失败: {e}") }),
        },
        Ok(resp) => serde_json::json!({ "current": current, "error": format!("GitHub 返回 HTTP {}", resp.status()) }),
        Err(e) => serde_json::json!({ "current": current, "error": format!("检查更新失败: {e}") }),
    }
}

fn parse_ver(s: &str) -> Vec<u64> { s.split(['.', '-', '+']).take(3).map(|p| p.parse::<u64>().unwrap_or(0)).collect() }
fn version_gt(a: &str, b: &str) -> bool { let (va, vb) = (parse_ver(a), parse_ver(b)); for i in 0..3 { let x = va.get(i).copied().unwrap_or(0); let y = vb.get(i).copied().unwrap_or(0); if x != y { return x > y; } } false }

/// Shared singleton for the desktop-lyrics window.
static LYRICS_OPEN: AtomicBool = AtomicBool::new(false);

/// When running with an explicit portable/QA profile (absolute WPLAYER_DATA_DIR), keep every WebView2
/// instance (main window + desktop lyrics) inside that profile so browser storage never leaks into the
/// real user's %LOCALAPPDATA% WebView data. Normal runs return None and keep Tauri's default directory.
pub fn isolated_webview_data_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("WPLAYER_DATA_DIR").map(std::path::PathBuf::from).filter(|p| p.is_absolute()).map(|d| d.join("webview2"))
}

/// Create (or show) the borderless, transparent, always-on-top desktop lyrics window.
pub fn open_lyrics_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("lyrics") { let _ = win.show(); let _ = win.set_focus(); return Ok(()); }
    #[cfg(debug_assertions)]
    let lyrics_url = tauri::WebviewUrl::External("http://localhost:1420/index.html?lyrics=1".parse().unwrap());
    #[cfg(not(debug_assertions))]
    let lyrics_url = tauri::WebviewUrl::App("index.html?lyrics=1".into());
    let mut builder = tauri::WebviewWindowBuilder::new(app, "lyrics", lyrics_url)
        .title("WPlayer 桌面歌词").inner_size(920.0, 170.0).min_inner_size(420.0, 110.0)
        .decorations(false).transparent(true).shadow(false).always_on_top(true).skip_taskbar(true).resizable(true).focused(false).visible(true)
        // WebView2 defaults to an opaque white surface even when the HTML/body are transparent.
        // Paint both the native window and its webview with a transparent color so light lyrics stay readable.
        .background_color(tauri::window::Color(0, 0, 0, 0));
    if let Some(dir) = isolated_webview_data_dir() { let _ = std::fs::create_dir_all(&dir); builder = builder.data_directory(dir); }
    let win = builder.build().map_err(|e| e.to_string())?;
    // Also update WebView2's controller background (builder color is not enough after first navigation on every system).
    let _ = win.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
    LYRICS_OPEN.store(true, Ordering::SeqCst);
    let _ = win.show();
    Ok(())
}
pub fn close_lyrics_window(app: &AppHandle) { if let Some(win) = app.get_webview_window("lyrics") { let _ = win.close(); } LYRICS_OPEN.store(false, Ordering::SeqCst); }
pub fn lyrics_window_open() -> bool { LYRICS_OPEN.load(Ordering::SeqCst) }
static LYRICS_LOCKED: AtomicBool = AtomicBool::new(false);
pub fn lyrics_locked() -> bool { LYRICS_LOCKED.load(Ordering::SeqCst) }
pub fn set_lyrics_locked(v: bool) { LYRICS_LOCKED.store(v, Ordering::SeqCst); }

/// Register the window-close behaviour: hide to tray instead of quitting unless explicitly exiting.
pub static EXITING: AtomicBool = AtomicBool::new(false);

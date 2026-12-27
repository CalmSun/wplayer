//! Default music/video player registration for the current user (HKCU only).
//!
//! Windows protects the per-user \`UserChoice\` hash. This module registers WPlayer with the
//! Default Programs capability store and the two ProgIds used by the installer
//! (\`WPlayer 音频文件\` / \`WPlayer 视频文件\`). On systems where the legacy
//! \`IApplicationAssociationRegistration\` API is still honoured it also asks Windows to make
//! WPlayer the default; on Windows 11 the system requires user confirmation, so the app opens
//! the WPlayer-specific Default Apps settings page instead of tampering with protected hashes.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Legacy combined ProgId from 0.2.0; kept only so stale registration values can be cleaned up.
pub const LEGACY_PROGID: &str = "WPlayer.MediaFile";
pub const AUDIO_PROGID: &str = "WPlayer 音频文件";
pub const VIDEO_PROGID: &str = "WPlayer 视频文件";
pub const PROGID: &str = LEGACY_PROGID;
pub const CAPABILITIES_KEY: &str = r"Software\WPlayer\Capabilities";
pub const REGISTERED_APPS_KEY: &str = r"Software\RegisteredApplications";
pub const AUDIO_EXTS: &[&str] = &["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "wma", "aiff", "aif", "ape", "dsf"];
pub const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "webm", "mov", "m4v", "avi", "flv", "ts", "wmv", "rmvb"];

static PENDING_OPEN_FILES: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn push_open_files(paths: Vec<String>) {
    if paths.is_empty() { return; }
    if let Ok(mut q) = PENDING_OPEN_FILES.lock() {
        for p in paths { if !q.iter().any(|x| x.eq_ignore_ascii_case(&p)) { q.push(p); } }
    }
}

pub fn take_open_files() -> Vec<String> {
    PENDING_OPEN_FILES.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
}

/// Test-only throwaway HKCU root; real registration never uses this override.
fn test_root() -> Option<String> {
    std::env::var("WPLAYER_ASSOC_TEST_ROOT").ok().filter(|s| s.starts_with("Software\\WPlayerTest"))
}
fn classes_prefix() -> String { test_root().map(|r| format!(r"{r}\Classes")).unwrap_or_else(|| r"Software\Classes".to_string()) }
fn progid_key_for(progid: &str) -> String { format!(r"{}\{}", classes_prefix(), progid) }
fn progid_key() -> String { progid_key_for(VIDEO_PROGID) }
fn capabilities_key() -> String { test_root().map(|r| format!(r"{r}\Capabilities")).unwrap_or_else(|| CAPABILITIES_KEY.to_string()) }
fn registered_apps_key() -> String { test_root().map(|r| format!(r"{r}\RegisteredApplications")).unwrap_or_else(|| REGISTERED_APPS_KEY.to_string()) }
fn applications_key() -> String { format!(r"{}\Applications\wplayer.exe", classes_prefix()) }

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultPlayerStatus {
    pub supported: bool,
    pub platform: String,
    pub exe: String,
    pub registered: bool,
    /// True when the registered WPlayer ProgId command points at this executable.
    pub points_to_current: bool,
    pub audio_exts: Vec<String>,
    pub video_exts: Vec<String>,
    pub audio_total: usize,
    pub video_total: usize,
    pub default_audio_count: usize,
    pub default_video_count: usize,
    pub registered_apps: bool,
    /// True when the last set-default action opened Windows Settings for user confirmation.
    pub needs_user_confirm: bool,
    /// True when Windows still requires the user to confirm in Default Apps (not all extensions are WPlayer).
    pub pending_confirm: bool,
    /// Extensions that are still not handled by this WPlayer executable (shown in the Settings card).
    pub pending_audio_exts: Vec<String>,
    pub pending_video_exts: Vec<String>,
    /// True only when every supported audio and video extension resolves to this WPlayer executable.
    pub all_default: bool,
    pub message: String,
}

/// Extract existing local media files from command-line args (the first arg is the executable).
pub fn media_args<I: IntoIterator<Item = String>>(args: I, cwd: Option<&Path>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (i, raw) in args.into_iter().enumerate() {
        if i == 0 { continue; }
        let a = raw.trim().trim_matches('"').trim();
        if a.is_empty() || a.starts_with('-') { continue; }
        let Some(ext) = Path::new(a).extension().and_then(|e| e.to_str()) else { continue; };
        let ext = ext.to_ascii_lowercase();
        if !is_media_ext(&ext) { continue; }
        let p = Path::new(a);
        let abs = if p.is_absolute() { p.to_path_buf() } else { cwd.map(|c| c.join(p)).unwrap_or_else(|| p.to_path_buf()) };
        if !abs.is_file() { continue; }
        let key = abs.to_string_lossy().to_string();
        if seen.insert(key.to_ascii_lowercase()) { out.push(key); }
    }
    out
}

pub fn is_media_ext(ext: &str) -> bool { let e = ext.to_ascii_lowercase(); AUDIO_EXTS.contains(&e.as_str()) || VIDEO_EXTS.contains(&e.as_str()) }
#[allow(dead_code)]
pub fn is_video_ext(ext: &str) -> bool { let e = ext.to_ascii_lowercase(); VIDEO_EXTS.contains(&e.as_str()) }

fn current_exe() -> PathBuf { std::env::current_exe().unwrap_or_else(|_| PathBuf::from("wplayer.exe")) }

fn progid_for_ext(ext: &str) -> &'static str {
    if AUDIO_EXTS.contains(&ext) { AUDIO_PROGID } else { VIDEO_PROGID }
}

#[cfg(windows)]
fn read_hkcu(subkey: &str, name: &str) -> Option<String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(subkey, KEY_READ).ok()?
        .get_value::<String, _>(name).ok()
}

#[cfg(windows)]
fn user_choice_for(ext: &str) -> Option<String> {
    let path = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}\UserChoice");
    read_hkcu(&path, "ProgId").or_else(|| read_hkcu(&path, "Progid"))
}

#[cfg(windows)]
fn user_choice_latest_for(ext: &str) -> Option<String> {
    // Windows 11 24H2+ can store the active choice under UserChoiceLatest (with its own protected hash).
    let path = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}\UserChoiceLatest");
    read_hkcu(&path, "ProgId").or_else(|| read_hkcu(&path, "Progid"))
}

/// True when the open command of a WPlayer ProgId points at this running executable.
#[cfg(windows)]
fn progid_points_to_current(progid: &str) -> bool {
    let exe = current_exe().to_string_lossy().to_ascii_lowercase();
    read_hkcu(&format!(r"{}\shell\open\command", progid_key_for(progid)), "")
        .map(|cmd| cmd.to_ascii_lowercase().contains(&exe))
        .unwrap_or(false)
}

#[cfg(windows)]
fn progid_is_ours(progid: &str, ext: &str) -> bool {
    let p = progid.to_ascii_lowercase();
    let expected = progid_for_ext(ext).to_ascii_lowercase();
    let legacy = LEGACY_PROGID.to_ascii_lowercase();
    (p == expected || p == legacy || p.starts_with("wplayer")) && progid_points_to_current(progid)
}

#[cfg(windows)]
fn is_default(ext: &str) -> bool {
    // Windows 11 stores UserChoice (and 24H2+ may mirror it in UserChoiceLatest); only count a choice when
    // the chosen ProgId is a WPlayer ProgId whose open command points at this executable. A stale
    // "WPlayer ..." ProgId left by an older install must not be reported as an active default.
    if let Some(p) = user_choice_latest_for(ext) {
        if progid_is_ours(&p, ext) { return true; }
    }
    if let Some(p) = user_choice_for(ext) {
        return progid_is_ours(&p, ext);
    }
    // Classic fallback where UserChoice is absent.
    use winreg::enums::{HKEY_CLASSES_ROOT, KEY_READ};
    use winreg::RegKey;
    RegKey::predef(HKEY_CLASSES_ROOT).open_subkey_with_flags(format!(".{ext}"), KEY_READ)
        .ok().and_then(|k| k.get_value::<String, _>("").ok())
        .is_some_and(|v| progid_is_ours(&v, ext))
}

#[cfg(not(windows))]
fn is_default(_ext: &str) -> bool { false }

fn quote_exe(path: &Path) -> String { format!("\"{}\" \"%1\"", path.to_string_lossy()) }

fn read_command_for(progid: &str) -> Option<String> {
    #[cfg(windows)] {
        read_hkcu(&format!(r"{}\shell\open\command", progid_key_for(progid)), "")
    }
    #[cfg(not(windows))] { let _ = progid; None }
}

fn read_command() -> Option<String> {
    read_command_for(VIDEO_PROGID)
        .or_else(|| read_command_for(AUDIO_PROGID))
        .or_else(|| read_command_for(LEGACY_PROGID))
}

pub fn build_status() -> DefaultPlayerStatus {
    let exe = current_exe();
    let exe_str = exe.to_string_lossy().to_string();
    let cmd = read_command().unwrap_or_default();
    let registered = !cmd.is_empty();
    let video_cmd = read_command_for(VIDEO_PROGID).unwrap_or_default();
    let audio_cmd = read_command_for(AUDIO_PROGID).unwrap_or_default();
    let points = registered
        && video_cmd.to_ascii_lowercase().contains(&exe_str.to_ascii_lowercase())
        && audio_cmd.to_ascii_lowercase().contains(&exe_str.to_ascii_lowercase());
    let regapps = {
        #[cfg(windows)] { read_hkcu(&registered_apps_key(), "WPlayer").is_some() }
        #[cfg(not(windows))] { false }
    };
    let audio_defaults = AUDIO_EXTS.iter().filter(|e| is_default(e)).count();
    let video_defaults = VIDEO_EXTS.iter().filter(|e| is_default(e)).count();
    let pending_audio_exts: Vec<String> = AUDIO_EXTS.iter().filter(|e| !is_default(e)).map(|e| format!(".{e}")).collect();
    let pending_video_exts: Vec<String> = VIDEO_EXTS.iter().filter(|e| !is_default(e)).map(|e| format!(".{e}")).collect();
    let total = AUDIO_EXTS.len() + VIDEO_EXTS.len();
    let all_default = pending_audio_exts.is_empty() && pending_video_exts.is_empty();
    let supported = cfg!(target_os = "windows");
    let message = if !supported { "默认播放器注册目前仅支持 Windows。".to_string() }
        else if !registered { "尚未注册为默认播放器。点击「一键设为默认播放器」，WPlayer 会完成注册并打开系统确认页面。".to_string() }
        else if !points { format!("WPlayer 的打开命令缺失或未指向当前程序（{exe_str}），请点击「重新注册 / 更新命令」修正。") }
        else if all_default { format!("WPlayer 已是 {audio_defaults} 种音频与 {video_defaults} 种视频扩展的默认打开方式。") }
        else if audio_defaults + video_defaults > 0 { format!("当前已有 {audio_defaults} 种音频与 {video_defaults} 种视频扩展由 WPlayer 默认打开；点击「一键设为默认播放器」可设置其余格式。") }
        else { "WPlayer 已完成默认应用注册；点击「一键设为默认播放器」尝试设置，若系统需要确认会自动打开 Windows 默认应用页面。".to_string() };
    DefaultPlayerStatus {
        supported, platform: std::env::consts::OS.to_string(), exe: exe_str, registered, points_to_current: points,
        audio_exts: AUDIO_EXTS.iter().map(|s| s.to_string()).collect(),
        video_exts: VIDEO_EXTS.iter().map(|s| s.to_string()).collect(),
        audio_total: AUDIO_EXTS.len(), video_total: VIDEO_EXTS.len(),
        default_audio_count: audio_defaults, default_video_count: video_defaults,
        registered_apps: regapps, needs_user_confirm: false, message,
        pending_confirm: !all_default, pending_audio_exts, pending_video_exts, all_default,
    }
}

/// Register WPlayer as an optional default audio/video player under HKCU.
/// Never writes \`UserChoice\`; Windows Settings remains the authority for the final default.
pub fn register_default_player() -> Result<DefaultPlayerStatus, String> {
    #[cfg(windows)] {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
        use winreg::RegKey;
        let exe = current_exe();
        if !exe.is_file() { return Err(format!("找不到当前 WPlayer 可执行文件：{}", exe.display())); }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let classes = classes_prefix();
        let exe_str = exe.to_string_lossy().to_string();
        let cmd_value = quote_exe(&exe);
        let icon_value = format!("\"{exe_str}\",0");
        // Two typed ProgIds match the installer's file associations and the Windows Default Apps UI.
        for (progid, description, open_text) in [(VIDEO_PROGID, "WPlayer 视频文件", "Open with WPlayer"), (AUDIO_PROGID, "WPlayer 音频文件", "Open with WPlayer")] {
            let key_path = progid_key_for(progid);
            let (prog, _) = hkcu.create_subkey(&key_path).map_err(|e| format!("写入 ProgId 失败：{e}"))?;
            prog.set_value("", &description).map_err(|e| e.to_string())?;
            prog.set_value("FriendlyTypeName", &description).map_err(|e| e.to_string())?;
            let (icon, _) = prog.create_subkey("DefaultIcon").map_err(|e| e.to_string())?;
            icon.set_value("", &icon_value).map_err(|e| e.to_string())?;
            let (shell, _) = prog.create_subkey(r"shell\open").map_err(|e| e.to_string())?;
            shell.set_value("", &open_text).ok();
            let (cmd, _) = shell.create_subkey("command").map_err(|e| e.to_string())?;
            cmd.set_value("", &cmd_value).map_err(|e| e.to_string())?;
        }
        // Legacy combined ProgId from 0.2.0: keep its command pointing at this executable if it exists.
        let legacy_path = progid_key_for(LEGACY_PROGID);
        if let Ok(legacy) = hkcu.open_subkey_with_flags(&legacy_path, KEY_WRITE) {
            if let Ok((cmd, _)) = legacy.create_subkey(r"shell\open\command") {
                let _ = cmd.set_value("", &cmd_value);
            }
        }
        for ext in AUDIO_EXTS.iter().chain(VIDEO_EXTS.iter()) {
            let progid = progid_for_ext(ext);
            let (k, _) = hkcu.create_subkey(format!(r"{classes}\.{ext}\OpenWithProgids")).map_err(|e| e.to_string())?;
            k.set_value(progid, &"").map_err(|e| e.to_string())?;
            // Remove the broken 0.2.0 value name that contained a full registry path.
            let _ = k.delete_value(r"Software\Classes\WPlayer.MediaFile");
            if progid != LEGACY_PROGID { let _ = k.delete_value(LEGACY_PROGID); }
        }
        let cap_path = capabilities_key();
        let (cap, _) = hkcu.create_subkey(&cap_path).map_err(|e| e.to_string())?;
        cap.set_value("ApplicationName", &"WPlayer").map_err(|e| e.to_string())?;
        cap.set_value("ApplicationDescription", &"WPlayer 极光声场：本地音乐、视频与在线媒体播放器").map_err(|e| e.to_string())?;
        cap.set_value("ApplicationIcon", &icon_value).map_err(|e| e.to_string())?;
        let (fa, _) = cap.create_subkey("FileAssociations").map_err(|e| e.to_string())?;
        for ext in AUDIO_EXTS.iter().chain(VIDEO_EXTS.iter()) {
            fa.set_value(format!(".{ext}"), &progid_for_ext(ext)).map_err(|e| e.to_string())?;
        }
        // Register under Applications so Explorer / Open With can list WPlayer as an app.
        let (app, _) = hkcu.create_subkey(applications_key()).map_err(|e| e.to_string())?;
        app.set_value("FriendlyAppName", &"WPlayer").ok();
        let (app_shell, _) = app.create_subkey(r"shell\open").map_err(|e| e.to_string())?;
        app_shell.set_value("", &"Open with WPlayer").ok();
        let (app_cmd, _) = app_shell.create_subkey("command").map_err(|e| e.to_string())?;
        app_cmd.set_value("", &cmd_value).map_err(|e| e.to_string())?;
        let (regapps, _) = hkcu.create_subkey(registered_apps_key()).map_err(|e| e.to_string())?;
        regapps.set_value("WPlayer", &cap_path).map_err(|e| e.to_string())?;
        // Make sure Explorer's "Open with" lists also offer WPlayer for each extension. OpenWithList entries
        // are plain executable names; add wplayer.exe once without disturbing the existing MRU order.
        for ext in AUDIO_EXTS.iter().chain(VIDEO_EXTS.iter()) {
            if let Ok((owl, _)) = hkcu.create_subkey(format!(r"{classes}\.{ext}\OpenWithList")) {
                let entries: Vec<(String, String)> = owl.enum_values().filter_map(|v| v.ok()).map(|(n, v)| (n, v.to_string())).collect();
                let existing: Vec<String> = entries.iter().map(|(n, _)| n.clone()).collect();
                if !entries.iter().any(|(_, data)| data.eq_ignore_ascii_case("wplayer.exe")) {
                    let next = (b'a'..=b'z').map(|c| (c as char).to_string()).find(|k| !existing.iter().any(|n| n == k));
                    if let Some(slot) = next {
                        let _ = owl.set_value(&slot, &"wplayer.exe");
                        if let Ok(mru) = owl.get_value::<String, _>("MRUList") {
                            let mut order: Vec<char> = mru.chars().collect();
                            let ch = slot.chars().next().unwrap_or('a');
                            order.retain(|c| *c != ch);
                            order.insert(0, ch);
                            let _ = owl.set_value("MRUList", &order.into_iter().collect::<String>());
                        } else {
                            let _ = owl.set_value("MRUList", &slot);
                        }
                    }
                }
            }
        }
        if test_root().is_none() { notify_shell_association_changed(); }
        return Ok(build_status());
    }
    #[cfg(not(windows))] { Err("默认播放器注册目前仅支持 Windows".into()) }
}

/// Best-effort legacy Windows API calls. On Windows 10/11 the user must confirm in Settings;
/// failures are intentionally ignored so the caller can fall back to the system UI.
#[cfg(windows)]
fn try_set_os_defaults() -> (usize, bool) {
    use windows::core::PCWSTR;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, COINIT_APARTMENTTHREADED, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{ApplicationAssociationRegistration, IApplicationAssociationRegistration, AT_FILEEXTENSION};
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let mut applied = 0usize;
    let mut all_ok = false;
    unsafe {
        if let Ok(reg) = CoCreateInstance::<_, IApplicationAssociationRegistration>(&ApplicationAssociationRegistration, None, CLSCTX_INPROC_SERVER) {
            let app_w: Vec<u16> = "WPlayer".encode_utf16().chain(std::iter::once(0)).collect();
            // Try the single all-formats request first (one prompt instead of one per extension on older Windows).
            if reg.SetAppAsDefaultAll(PCWSTR(app_w.as_ptr())).is_ok() { all_ok = true; }
            for ext in AUDIO_EXTS.iter().chain(VIDEO_EXTS.iter()) {
                let ext_w: Vec<u16> = format!(".{ext}").encode_utf16().chain(std::iter::once(0)).collect();
                if reg.SetAppAsDefault(PCWSTR(app_w.as_ptr()), PCWSTR(ext_w.as_ptr()), AT_FILEEXTENSION).is_ok() { applied += 1; }
            }
        }
    }
    if initialized { unsafe { windows::Win32::System::Com::CoUninitialize(); } }
    (applied, all_ok)
}

/// One-click action: register WPlayer, try the legacy association API where available, and if
/// Windows still requires confirmation open WPlayer's own Default Apps settings page. Only the
/// extensions that still need confirmation are reported; no protected UserChoice hash is modified.
pub fn set_default_player() -> Result<DefaultPlayerStatus, String> {
    let mut status = register_default_player()?;
    #[cfg(windows)]
    {
        if test_root().is_none() {
            // Re-registering already pointed every ProgId at this executable. Ask Windows for each extension
            // only while it is not already WPlayer's default, so the one-click action is quick and quiet.
            let before = status.default_audio_count + status.default_video_count;
            let total = status.audio_total + status.video_total;
            if before < total {
                let _ = try_set_os_defaults();
            }
            status = build_status();
            let done = status.default_audio_count + status.default_video_count;
            if !status.all_default {
                // Open WPlayer's own Default Apps page. If launching Settings fails, surface the real error
                // but keep the completed registration and the pending list in the status so the user can retry.
                match launch_default_apps_settings() {
                    Ok(()) => {
                        status.needs_user_confirm = true;
                        status.message = format!(
                            "已完成 WPlayer 默认播放器注册，已有 {done}/{total} 个格式由 WPlayer 默认打开；其余格式已打开 Windows 默认应用页面，请点击「设为默认」确认（Windows 11 不允许应用绕过用户确认）。"
                        );
                    }
                    Err(e) => {
                        status.message = format!(
                            "WPlayer 默认播放器注册已完成（{done}/{total} 个格式已默认），但无法自动打开 Windows 默认应用页面：{e}。请点击「打开 Windows 默认应用设置」手动选择 WPlayer。"
                        );
                    }
                }
            } else {
                status.message = format!("已将 WPlayer 设为 {} 种音频与 {} 种视频扩展的默认打开方式。", status.default_audio_count, status.default_video_count);
            }
        }
    }
    Ok(status)
}

/// Remove only the WPlayer-owned registration keys from HKCU. UserChoice and system defaults untouched.
pub fn unregister_default_player() -> Result<DefaultPlayerStatus, String> {
    #[cfg(windows)] {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let classes = classes_prefix();
        for progid in [VIDEO_PROGID, AUDIO_PROGID, LEGACY_PROGID] { let _ = hkcu.delete_subkey_all(progid_key_for(progid)); }
        for ext in AUDIO_EXTS.iter().chain(VIDEO_EXTS.iter()) {
            if let Ok(k) = hkcu.open_subkey_with_flags(format!(r"{classes}\.{ext}\OpenWithProgids"), KEY_WRITE) {
                for name in [VIDEO_PROGID, AUDIO_PROGID, LEGACY_PROGID, r"Software\Classes\WPlayer.MediaFile"] { let _ = k.delete_value(name); }
            }
            // Remove only the wplayer.exe entry this app added to OpenWithList; leave other apps and MRU order intact.
            // Open with read+write: winreg's enum_values() keeps iterating on access-denied errors from a write-only handle.
            if let Ok(owl) = hkcu.open_subkey_with_flags(format!(r"{classes}\.{ext}\OpenWithList"), KEY_READ | KEY_WRITE) {
                let ours: Vec<String> = owl.enum_values().filter_map(|v| v.ok()).filter(|(n, v)| n != "MRUList" && v.to_string().eq_ignore_ascii_case("wplayer.exe")).map(|(n, _)| n).collect();
                if !ours.is_empty() {
                    for n in &ours { let _ = owl.delete_value(n); }
                    if let Ok(mru) = owl.get_value::<String, _>("MRUList") {
                        let order: String = mru.chars().filter(|c| !ours.iter().any(|n| n == &c.to_string())).collect();
                        let _ = owl.set_value("MRUList", &order);
                    }
                }
            }
        }
        let _ = hkcu.delete_subkey_all(applications_key());
        let _ = hkcu.delete_subkey_all(capabilities_key());
        if let Ok(k) = hkcu.open_subkey_with_flags(registered_apps_key(), KEY_WRITE) { let _ = k.delete_value("WPlayer"); }
        if test_root().is_none() { notify_shell_association_changed(); }
        return Ok(build_status());
    }
    #[cfg(not(windows))] { Err("默认播放器注册目前仅支持 Windows".into()) }
}

#[cfg(windows)]
fn notify_shell_association_changed() {
    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(EventId: i32, uFlags: u32, dwItem1: *const std::ffi::c_void, dwItem2: *const std::ffi::c_void);
    }
    const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
    const SHCNF_IDLIST: u32 = 0x0000;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()); }
}

#[cfg(windows)]
fn windows_build_number() -> u32 {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", KEY_READ).ok()
        .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber").ok())
        .and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(0)
}

pub fn launch_default_apps_settings() -> Result<(), String> {
    #[cfg(windows)] {
        // Windows 11 21H2+ supports opening the per-application Default Apps page directly.
        let uri = if windows_build_number() >= 22000 { "ms-settings:defaultapps?registeredAppUser=WPlayer" } else { "ms-settings:defaultapps" };
        // Avoid a console window and cmd.exe quoting: ShellExecuteW opens the ms-settings URI in the Settings app.
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = uri.encode_utf16().chain(std::iter::once(0)).collect();
        let r = unsafe { ShellExecuteW(None, PCWSTR(op.as_ptr()), PCWSTR(target.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if r.0 as isize <= 32 {
            return Err("无法打开 Windows 默认应用设置，请在 Windows 设置 → 应用 → 默认应用中手动选择 WPlayer。".into());
        }
        Ok(())
    }
    #[cfg(not(windows))] { Err("仅支持 Windows".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn media_args_only_accept_existing_known_files_and_skip_flags() {
        let dir = std::env::temp_dir().join(format!("wplayer-open-args-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("a.MP3"); let video = dir.join("b.mkv"); let txt = dir.join("c.txt");
        std::fs::write(&audio, b"x").unwrap(); std::fs::write(&video, b"x").unwrap(); std::fs::write(&txt, b"x").unwrap();
        let out = media_args(vec!["wplayer.exe".into(), "--flag".into(), audio.to_string_lossy().to_string(), video.to_string_lossy().to_string(), txt.to_string_lossy().to_string(), dir.join("missing.mp4").to_string_lossy().to_string(), audio.to_string_lossy().to_string()], None);
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(out[0].to_ascii_lowercase().ends_with("a.mp3"));
        assert!(out[1].to_ascii_lowercase().ends_with("b.mkv"));
        assert!(is_media_ext("mp4") && is_video_ext("MP4") && !is_media_ext("txt"));
        let rel = media_args(vec!["wplayer.exe".into(), "b.mkv".into()], Some(&dir));
        assert_eq!(rel.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[cfg(windows)]
    #[test]
    fn registry_roundtrip_stays_in_throwaway_test_root() {
        // WPLAYER_ASSOC_TEST_ROOT isolates writes under HKCU\Software\WPlayerTest\... This test never
        // touches real RegisteredApplications, Capabilities, ProgIds or UserChoice.
        let root = format!("Software\\WPlayerTest\\dp-test-{}", std::process::id());
        std::env::set_var("WPLAYER_ASSOC_TEST_ROOT", &root);
        let before = build_status();
        assert!(!before.registered); assert!(!before.registered_apps); assert!(before.pending_confirm); assert!(!before.all_default);
        assert_eq!(before.pending_audio_exts.len() + before.pending_video_exts.len(), before.audio_total + before.video_total);
        assert!(before.pending_audio_exts.iter().all(|e| e.starts_with('.')) && before.pending_video_exts.contains(&".mp4".to_string()));
        let reg = register_default_player().expect("register in test root");
        assert!(reg.registered); assert!(reg.points_to_current, "command should point to test exe: {}", reg.exe); assert!(reg.registered_apps);
        assert_eq!(reg.audio_total, AUDIO_EXTS.len()); assert_eq!(reg.video_total, VIDEO_EXTS.len());
        assert!(read_command().unwrap_or_default().contains("wplayer"));
        // Capabilities must contain bare ProgIds, not the broken 0.2.0 full-path values.
        assert_eq!(read_hkcu(&format!("{root}\\Capabilities\\FileAssociations"), ".mp4").as_deref(), Some(VIDEO_PROGID));
        assert_eq!(read_hkcu(&format!("{root}\\Capabilities\\FileAssociations"), ".mp3").as_deref(), Some(AUDIO_PROGID));
        assert!(read_hkcu(&format!("{root}\\Classes\\.mkv\\OpenWithProgids"), VIDEO_PROGID).is_some());
        assert!(read_hkcu(&format!("{root}\\Classes\\.flac\\OpenWithProgids"), AUDIO_PROGID).is_some());
        assert_eq!(read_hkcu(&registered_apps_key(), "WPlayer").as_deref(), Some(capabilities_key().as_str()));
        // Explorer "Open with" list gets wplayer.exe once with a valid MRUList, and a second register is idempotent.
        let owl = format!(r"{root}\\Classes\\.mp4\\OpenWithList");
        assert_eq!(read_hkcu(&owl, "a").as_deref(), Some("wplayer.exe"));
        assert_eq!(read_hkcu(&owl, "MRUList").as_deref(), Some("a"));
        let _ = register_default_player().expect("second register");
        let names: Vec<String> = {
            use winreg::enums::{HKEY_CURRENT_USER, KEY_READ}; use winreg::RegKey;
            RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(&owl, KEY_READ).unwrap().enum_values().filter_map(|v| v.ok()).filter(|(n, v)| n != "MRUList" && v.to_string().eq_ignore_ascii_case("wplayer.exe")).map(|(n, _)| n).collect()
        };
        assert_eq!(names, vec!["a".to_string()], "wplayer.exe must be listed exactly once");
        // One-click in the isolated test root registers only and never opens Settings or touches real defaults.
        let one = set_default_player().expect("one-click in test root");
        assert!(one.registered); assert!(!one.needs_user_confirm); assert!(!one.pending_confirm || one.points_to_current);
        assert_eq!(one.all_default, !one.pending_confirm);
        assert_eq!(one.pending_audio_exts.len() + one.pending_video_exts.len(), one.audio_total + one.video_total - one.default_audio_count - one.default_video_count);
        let un = unregister_default_player().expect("unregister in test root");
        assert!(!un.registered); assert!(!un.registered_apps);
        assert!(read_command().is_none());
        assert!(read_hkcu(&format!("{root}\\Classes\\.mp4\\OpenWithProgids"), VIDEO_PROGID).is_none());
        // The app-owned OpenWithList value is removed again while the key itself stays intact.
        assert!(read_hkcu(&owl, "a").is_none());
        // Clean up the temporary test root itself.
        use winreg::enums::HKEY_CURRENT_USER; use winreg::RegKey;
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(root);
        // delete_subkey_all removes the subkey tree but may leave the empty parent key behind.
        if let Ok(parent) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(r"Software\WPlayerTest", winreg::enums::KEY_READ) {
            if parent.enum_keys().next().is_none() { let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey(r"Software\WPlayerTest"); }
        }
        std::env::remove_var("WPLAYER_ASSOC_TEST_ROOT");
    }
    #[test]
    fn exts_cover_audio_and_video_and_quote_command() {
        assert!(AUDIO_EXTS.contains(&"mp3") && AUDIO_EXTS.contains(&"flac"));
        assert!(VIDEO_EXTS.contains(&"mp4") && VIDEO_EXTS.contains(&"mkv"));
        assert_eq!(quote_exe(Path::new(r"C:\Program Files\WPlayer\wplayer.exe")), "\"C:\\Program Files\\WPlayer\\wplayer.exe\" \"%1\"");
        let dir = std::env::temp_dir().join(format!("wplayer-open-queue-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("queue.mp4"); std::fs::write(&f, b"x").unwrap();
        let p = f.to_string_lossy().to_string();
        push_open_files(vec![p.clone(), p.clone()]); push_open_files(vec![p.clone()]);
        assert_eq!(take_open_files(), vec![p]);
        assert!(take_open_files().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

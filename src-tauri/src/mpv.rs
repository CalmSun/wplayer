//! Native video playback engine backed by libmpv (GPU decoding + libass subtitle rendering).
//!
//! Design: a hidden-free native child window (STATIC, mouse-transparent) is created inside the
//! Tauri main window. mpv is initialized with "wid" pointing at that child and renders video with
//! its own D3D11 GPU renderer while decoding with hardware decoders (d3d11va / dxva2 / nvdec,
//! automatic software fallback). The frontend reports the placeholder rectangle in physical
//! pixels; the child window is moved over it and shown only while the video stage is visible.
//! Because the child is mouse-transparent, all WPlayer overlays (controls, danmaku, comments)
//! keep receiving input.
//!
//! libmpv is loaded dynamically (libmpv-2.dll next to the exe or in target/mpvdev during dev),
//! so the app still starts when the DLL is missing and simply reports "mpv unavailable".

#![allow(non_snake_case, dead_code)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use libloading::Library;
use serde::Serialize;

type MpvHandle = *mut c_void;
type MpvFormat = c_int;
const MPV_FORMAT_STRING: MpvFormat = 1;
const MPV_FORMAT_FLAG: MpvFormat = 3;
const MPV_FORMAT_INT64: MpvFormat = 4;
const MPV_FORMAT_DOUBLE: MpvFormat = 5;

const MPV_EVENT_NONE: c_int = 0;
const MPV_EVENT_SHUTDOWN: c_int = 1;
const MPV_EVENT_LOG_MESSAGE: c_int = 2;
const MPV_EVENT_END_FILE: c_int = 7;
const MPV_EVENT_FILE_LOADED: c_int = 8;
const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;

#[repr(C)]
struct MpvEvent { event_id: c_int, error: c_int, reply_userdata: u64, data: *mut c_void }
#[repr(C)]
struct MpvEventLogMessage { prefix: *const c_char, level: *const c_char, text: *const c_char, log_level: c_int }
#[repr(C)]
struct MpvEventEndFile { reason: c_int, error: c_int, playlist_entry_id: i64, playlist_insert_id: i64, playlist_insert_num_entries: c_int }

struct MpvApi {
    create: unsafe extern "C" fn() -> MpvHandle,
    initialize: unsafe extern "C" fn(MpvHandle) -> c_int,
    terminate_destroy: unsafe extern "C" fn(MpvHandle),
    set_option_string: unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int,
    set_property: unsafe extern "C" fn(MpvHandle, *const c_char, MpvFormat, *mut c_void) -> c_int,
    get_property: unsafe extern "C" fn(MpvHandle, *const c_char, MpvFormat, *mut c_void) -> c_int,
    command: unsafe extern "C" fn(MpvHandle, *const *const c_char) -> c_int,
    wait_event: unsafe extern "C" fn(MpvHandle, f64) -> *mut MpvEvent,
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    free: unsafe extern "C" fn(*mut c_void),
    request_log_messages: unsafe extern "C" fn(MpvHandle, *const c_char) -> c_int,
    _lib: Library,
}
unsafe impl Send for MpvApi {}
unsafe impl Sync for MpvApi {}

static API: OnceLock<Option<MpvApi>> = OnceLock::new();
fn api() -> Option<&'static MpvApi> { API.get_or_init(load_api).as_ref() }

fn load_api() -> Option<MpvApi> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() { candidates.push(dir.join("libmpv-2.dll")); candidates.push(dir.join("resources").join("libmpv-2.dll")); candidates.push(dir.join("resources").join("mpv").join("libmpv-2.dll")); candidates.push(dir.join("mpv").join("libmpv-2.dll")); }
    }
    if let Ok(cwd) = std::env::current_dir() { candidates.push(cwd.join("target").join("mpvdev").join("libmpv-2.dll")); }
    #[cfg(debug_assertions)] candidates.push(PathBuf::from(r"C:\wplayer\target\mpvdev\libmpv-2.dll"));
    for c in &candidates {
        if !c.exists() { continue; }
        let Ok(lib) = (unsafe { Library::new(c) }) else { continue; };
        unsafe {
            macro_rules! sym { ($name:literal) => { match lib.get::<*const c_void>($name) { Ok(s) => std::mem::transmute_copy(&*s), Err(_) => { eprintln!("[wplayer-mpv] missing a required libmpv symbol"); return None; } } }; }
            let api = MpvApi {
                create: sym!(b"mpv_create\0"), initialize: sym!(b"mpv_initialize\0"), terminate_destroy: sym!(b"mpv_terminate_destroy\0"),
                set_option_string: sym!(b"mpv_set_option_string\0"), set_property: sym!(b"mpv_set_property\0"), get_property: sym!(b"mpv_get_property\0"),
                command: sym!(b"mpv_command\0"), wait_event: sym!(b"mpv_wait_event\0"), error_string: sym!(b"mpv_error_string\0"), free: sym!(b"mpv_free\0"), request_log_messages: sym!(b"mpv_request_log_messages\0"), _lib: lib,
            };
            eprintln!("[wplayer-mpv] loaded {}", c.display());
            return Some(api);
        }
    }
    eprintln!("[wplayer-mpv] libmpv-2.dll not found; native video engine disabled");
    None
}
fn mpv_err(api: &MpvApi, code: c_int) -> String { unsafe { let p = (api.error_string)(code); if p.is_null() { format!("error {code}") } else { CStr::from_ptr(p).to_string_lossy().to_string() } } }

#[cfg(windows)]
mod win {
    use super::*;
    #[repr(C)] pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
    #[link(name = "user32")]
    extern "system" {
        pub fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: isize, inst: isize, param: *mut c_void) -> isize;
        pub fn DestroyWindow(h: isize) -> i32;
        pub fn ShowWindow(h: isize, cmd: i32) -> i32;
        pub fn MoveWindow(h: isize, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
        pub fn IsWindow(h: isize) -> i32;
        pub fn SetWindowPos(h: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        pub fn GetClientRect(h: isize, r: *mut RECT) -> i32;
        pub fn ScreenToClient(h: isize, p: *mut POINT) -> i32;
        pub fn GetWindowRect(h: isize, r: *mut RECT) -> i32;
        pub fn SetTimer(h: isize, id: usize, elapse: u32, func: Option<unsafe extern "system" fn(isize, u32, usize, u32)>) -> usize;
        pub fn KillTimer(h: isize, id: usize) -> i32;
    }
    #[repr(C)] pub struct POINT { pub x: i32, pub y: i32 }
    pub const WS_CHILD: u32 = 0x4000_0000;
    pub const WS_VISIBLE: u32 = 0x1000_0000;
    pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
    pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
    pub const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    pub const HWND_TOP: isize = 0;
    pub const SWP_NOACTIVATE: u32 = 0x0010;
    pub const SWP_SHOWWINDOW: u32 = 0x0040;
    pub const SWP_HIDEWINDOW: u32 = 0x0080;
    pub static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
    pub static HOST_HWND: AtomicIsize = AtomicIsize::new(0);
    pub static HOST_POS: Mutex<(i32, i32, i32, i32)> = Mutex::new((0, 0, 0, 0));
    pub static HOST_VISIBLE: AtomicBool = AtomicBool::new(false);
    /// Video aspect ratio (width / height) reported by the engine; 0 means unknown.
    pub static HOST_ASPECT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    /// 30 Hz sync timer owned by the Win32 message loop: keeps the native video rectangle glued to
    /// the placeholder while the user scrolls, resizes or switches stage.
    pub unsafe extern "system" fn sync_timer(_hwnd: isize, _msg: u32, _id: usize, _time: u32) {
        let host = HOST_HWND.load(Ordering::Relaxed);
        if host == 0 || IsWindow(host) == 0 { return; }
        let main = MAIN_HWND.load(Ordering::Relaxed);
        let visible = HOST_VISIBLE.load(Ordering::Relaxed);
        if !visible { ShowWindow(host, 0); return; }
        let (mut x, mut y, mut w, mut h) = *HOST_POS.lock().unwrap();
        if w < 8 || h < 8 { ShowWindow(host, 0); return; }
        // Keep the native video surface at the video's own aspect ratio inside the placeholder rectangle.
        let aspect_bits = HOST_ASPECT.load(Ordering::Relaxed);
        let aspect = f32::from_bits(aspect_bits);
        if aspect > 0.2 && aspect < 5.0 {
            let target_w = ((h as f32) * aspect).round() as i32;
            if target_w < w { x += (w - target_w) / 2; w = target_w.max(8); }
            else { let target_h = ((w as f32) / aspect).round() as i32; if target_h < h { y += (h - target_h) / 2; h = target_h.max(8); } }
        }
        // Convert the desired client-rect to screen coordinates relative to the main window.
        let mut origin = POINT { x: 0, y: 0 };
        let mut wr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetClientRect(main, &mut wr);
        // Screen position of main client origin:
        let mut mr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(main, &mut mr);
        let _ = ScreenToClient;
        let _ = origin;
        // Child coordinates are relative to the parent's client area. Use SetWindowPos with HWND_TOP.
        let mut cr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(host, &mut cr);
        let cur_w = cr.right - cr.left; let cur_h = cr.bottom - cr.top;
        if cur_w != w || cur_h != h { MoveWindow(host, x, y, w, h, 1); }
        else {
            // MoveWindow with repaint=0 avoids flicker when only position changed.
            let _ = SetWindowPos(host, HWND_TOP, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        if !(cur_w == w && cur_h == h) { SetWindowPos(host, HWND_TOP, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW); }
        ShowWindow(host, 5);
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvState {
    pub available: bool, pub active: bool, pub position_ms: u64, pub duration_ms: u64, pub paused: bool, pub ended: bool,
    pub hwdec: String, pub vo: String, pub video_w: u32, pub video_h: u32, pub fps: f64, pub dropped_frames: u64,
    pub subtitle: String, pub tracks: Vec<MpvTrack>,
}
impl MpvState {
    pub fn empty(available: bool) -> Self { Self { available, active: false, position_ms: 0, duration_ms: 0, paused: false, ended: false, hwdec: String::new(), vo: String::new(), video_w: 0, video_h: 0, fps: 0.0, dropped_frames: 0, subtitle: String::new(), tracks: vec![] } }
}
#[derive(Clone, Serialize)]
pub struct MpvTrack { pub id: i64, pub kind: String, pub title: String, pub lang: String, pub selected: bool, pub external: bool, pub codec: String }

struct Inner {
    mpv: Option<MpvHandle>, active: bool, paused: bool, ended: bool, audio_only: bool,
    hwdec: String, vo: String, video_w: u32, video_h: u32, fps: f64, dropped: u64, subtitle: String, tracks: Vec<MpvTrack>,
}
unsafe impl Send for Inner {}

pub struct MpvEngine { inner: Arc<Mutex<Inner>>, stop: Arc<AtomicBool> }
static ENGINE: Mutex<Option<Arc<MpvEngine>>> = Mutex::new(None);

pub fn set_parent(hwnd: isize) { #[cfg(windows)] { win::MAIN_HWND.store(hwnd, Ordering::SeqCst); } #[cfg(not(windows))] { let _ = hwnd; } }

/// Must be called once from the main (GUI) thread after the main window exists: the host child
/// window and its sync timer belong to that thread's message queue.
pub fn init_host() { #[cfg(windows)] { let h = ensure_host(); eprintln!("[wplayer-mpv] init_host -> {h}"); } }
#[cfg(windows)]
fn ensure_host() -> isize {
    let existing = win::HOST_HWND.load(Ordering::SeqCst);
    if existing != 0 && unsafe { win::IsWindow(existing) } != 0 { return existing; }
    let main = win::MAIN_HWND.load(Ordering::SeqCst);
    if main == 0 || unsafe { win::IsWindow(main) } == 0 { eprintln!("[wplayer-mpv] main window handle unavailable"); return 0; }
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let title: Vec<u16> = "WPlayerMpvHost\0".encode_utf16().collect();
    let h = unsafe { win::CreateWindowExW(win::WS_EX_TRANSPARENT | win::WS_EX_NOACTIVATE, class.as_ptr(), title.as_ptr(), win::WS_CHILD | win::WS_CLIPCHILDREN | win::WS_CLIPSIBLINGS, 0, 0, 16, 16, main, 0, 0, std::ptr::null_mut()) };
    if h == 0 { eprintln!("[wplayer-mpv] CreateWindowExW failed"); return 0; }
    win::HOST_HWND.store(h, Ordering::SeqCst);
    unsafe { win::SetTimer(main, 0x5750, 33, Some(win::sync_timer)); }
    eprintln!("[wplayer-mpv] host child window created");
    h
}

impl MpvEngine {
    fn get_or_create() -> Result<Arc<MpvEngine>, String> {
        let mut slot = ENGINE.lock().unwrap();
        if let Some(e) = slot.as_ref() { return Ok(e.clone()); }
        let e = Arc::new(MpvEngine::spawn()?);
        *slot = Some(e.clone());
        Ok(e)
    }
    fn spawn() -> Result<MpvEngine, String> {
        let api = crate::mpv::api().ok_or_else(|| "libmpv 未安装：请将 libmpv-2.dll 放到安装目录".to_string())?;
        let handle = unsafe { (api.create)() };
        if handle.is_null() { return Err("mpv_create 失败".into()); }
        let set_opt = |k: &str, v: &str| { let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap()); unsafe { (api.set_option_string)(handle, k.as_ptr(), v.as_ptr()) } };
        set_opt("config", "no"); set_opt("idle", "yes"); set_opt("osc", "no"); set_opt("osd-level", "0");
        set_opt("input-default-bindings", "no"); set_opt("input-vo-keyboard", "no"); set_opt("input-media-keys", "no");
        set_opt("terminal", "no"); set_opt("msg-level", "all=info,vo=info,vd=info");
        set_opt("hwdec", "auto-safe"); set_opt("vo", "gpu-next"); set_opt("gpu-api", "d3d11");
        set_opt("keep-open", "yes"); set_opt("force-window", "yes"); set_opt("sub-auto", "fuzzy"); set_opt("sub-codepage", "utf8");
        set_opt("volume", "85"); set_opt("audio-file-auto", "no"); set_opt("resume-playback", "no");
        set_opt("user-agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36");
        #[cfg(windows)]
        { let host = win::HOST_HWND.load(Ordering::SeqCst); if host != 0 { set_opt("wid", &host.to_string()); } else { eprintln!("[wplayer-mpv] WARNING: host window not initialized on main thread"); } }
        let r = unsafe { (api.initialize)(handle) };
        if r < 0 { unsafe { (api.terminate_destroy)(handle); } return Err(format!("mpv_initialize 失败: {}", mpv_err(api, r))); }
        { let lvl = CString::new("info").unwrap(); unsafe { (api.request_log_messages)(handle, lvl.as_ptr()); } }
        let inner = Arc::new(Mutex::new(Inner { mpv: Some(handle), active: false, paused: false, ended: false, audio_only: false, hwdec: String::new(), vo: String::new(), video_w: 0, video_h: 0, fps: 0.0, dropped: 0, subtitle: String::new(), tracks: Vec::new() }));
        let stop = Arc::new(AtomicBool::new(false));
        let eng = MpvEngine { inner: inner.clone(), stop: stop.clone() };
        let ev_inner = inner.clone(); let ev_stop = stop.clone();
        std::thread::Builder::new().name("wplayer-mpv-events".into()).spawn(move || {
            let Some(api) = crate::mpv::api() else { return; };
            while !ev_stop.load(Ordering::Relaxed) {
                let h = { let g = ev_inner.lock().unwrap(); g.mpv };
                let Some(h) = h else { break; };
                let ev = unsafe { (api.wait_event)(h, 0.05) };
                if ev.is_null() { continue; }
                let ev = unsafe { &*ev };
                match ev.event_id {
                    MPV_EVENT_SHUTDOWN => break,
                    MPV_EVENT_FILE_LOADED => { let mut g = ev_inner.lock().unwrap(); g.ended = false; g.paused = false; }
                    MPV_EVENT_END_FILE => { let e = unsafe { &*(ev.data as *const MpvEventEndFile) }; if e.reason == 0 { let mut g = ev_inner.lock().unwrap(); g.ended = true; g.paused = true; } }
                    MPV_EVENT_LOG_MESSAGE => { if ev.data.is_null() { continue; } let m = unsafe { &*(ev.data as *const MpvEventLogMessage) }; let text = unsafe { CStr::from_ptr(m.text) }.to_string_lossy(); let prefix = unsafe { CStr::from_ptr(m.prefix) }.to_string_lossy(); eprintln!("[mpv {}] {}", prefix, text.trim_end()); }
                    MPV_EVENT_PLAYBACK_RESTART => { let mut g = ev_inner.lock().unwrap(); g.ended = false; }
                    _ => {}
                }
            }
        }).ok();
        Ok(eng)
    }

    fn poll_props(&self) {
        let Some(api) = crate::mpv::api() else { return; };
        let h = { let g = self.inner.lock().unwrap(); g.mpv };
        let Some(h) = h else { return; };
        let get_str = |name: &str| -> String { let c = CString::new(name).unwrap(); let mut p: *mut c_char = std::ptr::null_mut(); let r = unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_STRING, &mut p as *mut _ as *mut c_void) }; if r < 0 || p.is_null() { String::new() } else { let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().to_string(); unsafe { (api.free)(p as *mut c_void) }; s } };
        let get_i64 = |name: &str| -> i64 { let c = CString::new(name).unwrap(); let mut v: i64 = 0; if unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_INT64, &mut v as *mut _ as *mut c_void) } >= 0 { v } else { 0 } };
        let get_f64 = |name: &str| -> f64 { let c = CString::new(name).unwrap(); let mut v: f64 = 0.0; if unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_DOUBLE, &mut v as *mut _ as *mut c_void) } >= 0 { v } else { 0.0 } };
        let hwdec = get_str("hwdec-current"); let vo = get_str("current-vo");
        let w = get_i64("width"); let hh = get_i64("height"); let fps = get_f64("estimated-vf-fps"); let dropped = get_i64("decoder-frame-drop-count");
        let sub = get_str("current-tracks/sub/title");
        let mut g = self.inner.lock().unwrap();
        if !hwdec.is_empty() { g.hwdec = hwdec; }
        if !vo.is_empty() { g.vo = vo; }
        g.video_w = w.max(0) as u32; g.video_h = hh.max(0) as u32;
        if w > 0 && hh > 0 { win::HOST_ASPECT.store((w as f32 / hh as f32).to_bits(), Ordering::Relaxed); }
        if fps > 0.0 { g.fps = fps; }
        g.dropped = dropped.max(0) as u64;
        if !sub.is_empty() { g.subtitle = sub; }
    }
    pub fn state(&self) -> MpvState {
        self.poll_props();
        let Some(api) = api() else { return MpvState::empty(false); };
        let g = self.inner.lock().unwrap();
        let Some(h) = g.mpv else { return MpvState::empty(false); };
        let mut p: f64 = 0.0; let mut d: f64 = 0.0;
        let c = CString::new("time-pos").unwrap(); unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_DOUBLE, &mut p as *mut _ as *mut c_void) };
        let c = CString::new("duration").unwrap(); unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_DOUBLE, &mut d as *mut _ as *mut c_void) };
        MpvState { available: true, active: g.active, position_ms: (p.max(0.0) * 1000.0) as u64, duration_ms: (d.max(0.0) * 1000.0) as u64, paused: g.paused, ended: g.ended, hwdec: g.hwdec.clone(), vo: g.vo.clone(), video_w: g.video_w, video_h: g.video_h, fps: g.fps, dropped_frames: g.dropped, subtitle: g.subtitle.clone(), tracks: g.tracks.clone() }
    }
}

/// Start playing a local file or URL. Subtitles are auto-detected beside local files (sub-auto).
pub fn open(url: &str, start_ms: u64, paused: bool, audio_only: bool, title: &str) -> Result<MpvState, String> {
    let eng = MpvEngine::get_or_create()?;
    let api = api().ok_or_else(|| "libmpv 不可用".to_string())?;
    {
        let mut g = eng.inner.lock().unwrap();
        g.active = true; g.ended = false; g.paused = paused; g.audio_only = audio_only; g.dropped = 0; g.hwdec.clear(); g.vo.clear(); g.subtitle.clear();
        g.video_w = 0; g.video_h = 0; g.fps = 0.0;
    }
    let h = eng.inner.lock().unwrap().mpv.unwrap();
    let cstr = |s: &str| CString::new(s.replace('\0', "")).unwrap();
    let cmd = cstr("loadfile"); let file = cstr(url); let mode = cstr("replace");
    let mut args: Vec<*const c_char> = vec![cmd.as_ptr(), file.as_ptr(), mode.as_ptr(), std::ptr::null()];
    eprintln!("[wplayer-mpv] open url={url} start={start_ms} paused={paused} audio_only={audio_only}");
    let r = unsafe { (api.command)(h, args.as_mut_ptr()) };
    if r < 0 { return Err(format!("mpv 打开失败: {}", mpv_err(api, r))); }
    let mut set_flag = |name: &str, v: bool| { let c = CString::new(name).unwrap(); let mut b: c_int = if v { 1 } else { 0 }; unsafe { (api.set_property)(h, c.as_ptr(), MPV_FORMAT_FLAG, &mut b as *mut _ as *mut c_void) }; };
    set_flag("vid", !audio_only);
    set_flag("pause", paused);
    if !title.is_empty() { set_flag("force-media-title", false); let _ = set_flag; }
    if start_ms > 0 { let c = cstr("seek"); let t = cstr(&format!("{:.3}", start_ms as f64 / 1000.0)); let abs = cstr("absolute+exact"); let mut args: Vec<*const c_char> = vec![c.as_ptr(), t.as_ptr(), abs.as_ptr(), std::ptr::null()]; unsafe { (api.command)(h, args.as_mut_ptr()) }; }
    Ok(eng.state())
}

pub fn command(args: &[&str]) -> Result<(), String> {
    let Some(api) = api() else { return Err("libmpv 不可用".into()); };
    let Some(eng) = ENGINE.lock().unwrap().clone() else { return Err("播放器尚未创建".into()); };
    let h = eng.inner.lock().unwrap().mpv.ok_or("mpv 句柄无效")?;
    let cs: Vec<CString> = args.iter().map(|s| CString::new(*s).unwrap()).collect();
    let mut ptrs: Vec<*const c_char> = cs.iter().map(|c| c.as_ptr()).collect(); ptrs.push(std::ptr::null());
    let r = unsafe { (api.command)(h, ptrs.as_mut_ptr()) };
    if r < 0 { return Err(format!("mpv 命令 {} 失败: {}", args.first().unwrap_or(&""), mpv_err(api, r))); }
    Ok(())
}
pub fn set_flag(name: &str, on: bool) -> Result<(), String> {
    let Some(api) = api() else { return Err("libmpv 不可用".into()); };
    let Some(eng) = ENGINE.lock().unwrap().clone() else { return Err("播放器尚未创建".into()); };
    let h = eng.inner.lock().unwrap().mpv.ok_or("mpv 句柄无效")?;
    let c = CString::new(name).unwrap(); let mut b: c_int = if on { 1 } else { 0 };
    let r = unsafe { (api.set_property)(h, c.as_ptr(), MPV_FORMAT_FLAG, &mut b as *mut _ as *mut c_void) };
    if r < 0 { return Err(mpv_err(api, r)); }
    if name == "pause" { eng.inner.lock().unwrap().paused = on; }
    Ok(())
}
pub fn set_string(name: &str, value: &str) -> Result<(), String> {
    let Some(api) = api() else { return Err("libmpv 不可用".into()); };
    let Some(eng) = ENGINE.lock().unwrap().clone() else { return Err("播放器尚未创建".into()); };
    let h = eng.inner.lock().unwrap().mpv.ok_or("mpv 句柄无效")?;
    let c = CString::new(name).unwrap(); let v = CString::new(value).unwrap();
    let r = unsafe { (api.set_property)(h, c.as_ptr(), MPV_FORMAT_STRING, v.as_ptr() as *mut c_void) };
    if r < 0 { return Err(mpv_err(api, r)); }
    Ok(())
}
pub fn set_double(name: &str, value: f64) -> Result<(), String> {
    let Some(api) = api() else { return Err("libmpv 不可用".into()); };
    let Some(eng) = ENGINE.lock().unwrap().clone() else { return Err("播放器尚未创建".into()); };
    let h = eng.inner.lock().unwrap().mpv.ok_or("mpv 句柄无效")?;
    let c = CString::new(name).unwrap(); let mut v = value;
    let r = unsafe { (api.set_property)(h, c.as_ptr(), MPV_FORMAT_DOUBLE, &mut v as *mut _ as *mut c_void) };
    if r < 0 { return Err(mpv_err(api, r)); }
    Ok(())
}

/// Report the placeholder rectangle in physical pixels (relative to the webview's top-left) and
/// whether the video surface should be shown.
pub fn set_bounds(x: i32, y: i32, w: i32, h: i32, visible: bool) {
    #[cfg(windows)]
    {
        let main = win::MAIN_HWND.load(Ordering::SeqCst);
        if main != 0 {
            // The webview fills the main window's client area (decorations are disabled).
            let mut cr = win::RECT { left: 0, top: 0, right: 0, bottom: 0 };
            unsafe { win::GetClientRect(main, &mut cr); }
            let cw = cr.right - cr.left; let ch = cr.bottom - cr.top;
            let x = x.max(0).min(cw.max(1)); let y = y.max(0).min(ch.max(1));
            let w = w.max(1).min((cw - x).max(1)); let h = h.max(1).min((ch - y).max(1));
            *win::HOST_POS.lock().unwrap() = (x, y, w, h);
        }
        win::HOST_VISIBLE.store(visible, Ordering::SeqCst);
    }
    #[cfg(not(windows))] { let _ = (x, y, w, h, visible); }
}

pub fn stop() {
    // Clone the handle and release the registry lock before issuing any mpv call: the if-let
    // scrutinee temporary would otherwise stay alive for the whole block and self-deadlock when
    // command() locks the registry again.
    let eng = { ENGINE.lock().unwrap().clone() };
    if let Some(eng) = eng {
        { let mut g = eng.inner.lock().unwrap(); g.active = false; }
        let _ = command(&["stop"]);
        #[cfg(windows)] { win::HOST_VISIBLE.store(false, Ordering::SeqCst); if let Ok(mut pos) = win::HOST_POS.lock() { *pos = (0, 0, 0, 0); } }
    }
}
pub fn available() -> bool { api().is_some() }
pub fn is_active() -> bool { ENGINE.lock().unwrap().as_ref().map(|e| e.inner.lock().unwrap().active).unwrap_or(false) }
pub fn current_state() -> MpvState {
    let eng = { ENGINE.lock().unwrap().clone() };
    if let Some(e) = eng { e.state() } else { MpvState::empty(available()) }
}
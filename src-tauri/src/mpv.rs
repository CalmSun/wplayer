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

use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use libloading::Library;
use serde::Serialize;

type MpvHandle = *mut c_void;
type MpvFormat = c_int;
const MPV_FORMAT_STRING: MpvFormat = 1;
const MPV_FORMAT_FLAG: MpvFormat = 3;
const MPV_FORMAT_INT64: MpvFormat = 4;
const MPV_FORMAT_DOUBLE: MpvFormat = 5;
const MPV_FORMAT_NODE: MpvFormat = 6;
const MPV_FORMAT_NODE_MAP: c_int = 8;
const MPV_FORMAT_NODE_ARRAY: c_int = 7;

/// C-layout mirror of libmpv's `mpv_node` / `mpv_node_list` (see target/mpvdev/include/mpv/client.h).
/// Only the fields needed to read `track-list` are accessed; mpv owns the nested storage and frees it
/// through `mpv_free_node_contents`.
#[repr(C)]
struct MpvNode { u: *mut c_void, format: c_int }
#[repr(C)]
struct MpvNodeList { num: c_int, values: *mut MpvNode, keys: *mut *mut c_char }

/// Copy a string field from an mpv node. The node's memory belongs to mpv and is freed by the caller.
unsafe fn node_str(node: &MpvNode) -> Option<String> {
    if node.format != MPV_FORMAT_STRING || node.u.is_null() { return None; }
    let p = node.u as *const c_char;
    if p.is_null() { return None; }
    Some(CStr::from_ptr(p).to_string_lossy().to_string())
}

/// Read a typed scalar field from an mpv node, accepting integer/flag/double variants where appropriate.
unsafe fn node_i64(node: &MpvNode) -> Option<i64> {
    match node.format {
        MPV_FORMAT_INT64 => Some(*(&node.u as *const *mut c_void as *const i64)),
        MPV_FORMAT_FLAG => Some((*(&node.u as *const *mut c_void as *const c_int) != 0) as i64),
        _ => node_str(node).and_then(|s| s.trim().parse::<i64>().ok()),
    }
}

/// Resolve a key in an mpv_node map. Keys in mpv maps are arbitrarily ordered, so match by name rather than index.
unsafe fn node_field<'a>(list: *const MpvNodeList, key: &str) -> Option<&'a MpvNode> {
    if list.is_null() { return None; }
    let l = &*list;
    if l.num <= 0 || l.keys.is_null() || l.values.is_null() { return None; }
    for i in 0..l.num as isize {
        let k = *l.keys.offset(i);
        if k.is_null() { continue; }
        if CStr::from_ptr(k).to_str().ok() == Some(key) { return Some(&*l.values.offset(i)); }
    }
    None
}

/// Convert mpv's live `track-list` into the public MpvTrack records used by the video stage's subtitle/audio buttons.
/// Returns None when the property is unavailable so the last valid list is preserved; a valid empty list clears it.
fn read_track_list(api: &MpvApi, h: MpvHandle) -> Option<Vec<MpvTrack>> {
    let mut root = MpvNode { u: std::ptr::null_mut(), format: 0 };
    let name = CString::new("track-list").unwrap();
    let rc = unsafe { (api.get_property)(h, name.as_ptr(), MPV_FORMAT_NODE, &mut root as *mut MpvNode as *mut c_void) };
    if rc < 0 { return None; }
    let mut tracks = Vec::new();
    if root.format == MPV_FORMAT_NODE_ARRAY && !root.u.is_null() {
        unsafe {
            let list = &*(root.u as *const MpvNodeList);
            if list.num > 0 && !list.values.is_null() {
                for i in 0..list.num as isize {
                    let item = &*list.values.offset(i);
                    if item.format != MPV_FORMAT_NODE_MAP || item.u.is_null() { continue; }
                    let map = item.u as *const MpvNodeList;
                    let Some(id) = node_field(map, "id").and_then(|n| node_i64(n)) else { continue; };
                    let kind = node_field(map, "type").and_then(|n| node_str(n)).unwrap_or_default();
                    if kind.is_empty() { continue; }
                    let title = node_field(map, "title").and_then(|n| node_str(n)).unwrap_or_default();
                    let lang = node_field(map, "lang").and_then(|n| node_str(n)).unwrap_or_default();
                    let codec = node_field(map, "codec").and_then(|n| node_str(n)).unwrap_or_default();
                    let selected = node_field(map, "selected").and_then(|n| node_i64(n)).unwrap_or(0) != 0;
                    let external = node_field(map, "external").and_then(|n| node_i64(n)).unwrap_or(0) != 0;
                    tracks.push(MpvTrack { id, kind, title, lang, selected, external, codec });
                }
            }
        }
    }
    unsafe { (api.free_node_contents)(&mut root) };
    Some(tracks)
}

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
    free_node_contents: unsafe extern "C" fn(*mut MpvNode),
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
                free_node_contents: sym!(b"mpv_free_node_contents\0"),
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
        pub fn IsWindow(h: isize) -> i32;
        pub fn IsWindowVisible(h: isize) -> i32;
        pub fn IsIconic(h: isize) -> i32;
        pub fn SetWindowPos(h: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        pub fn GetClientRect(h: isize, r: *mut RECT) -> i32;
        pub fn ClientToScreen(h: isize, p: *mut POINT) -> i32;
        pub fn GetWindowRect(h: isize, r: *mut RECT) -> i32;
        pub fn GetForegroundWindow() -> isize;
        pub fn GetWindow(h: isize, cmd: u32) -> isize;
        pub fn SetTimer(h: isize, id: usize, elapse: u32, func: Option<unsafe extern "system" fn(isize, u32, usize, u32)>) -> usize;
        pub fn KillTimer(h: isize, id: usize) -> i32;
    }
    #[repr(C)] pub struct POINT { pub x: i32, pub y: i32 }
    pub const WS_POPUP: u32 = 0x8000_0000;
    pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
    pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
    pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    pub const SWP_NOSIZE: u32 = 0x0001;
    pub const SWP_NOMOVE: u32 = 0x0002;
    pub const SWP_NOACTIVATE: u32 = 0x0010;
    pub const GW_HWNDNEXT: u32 = 2;
    pub static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
    pub static HOST_HWND: AtomicIsize = AtomicIsize::new(0);
    pub static HOST_POS: Mutex<(i32, i32, i32, i32)> = Mutex::new((0, 0, 0, 0));
    pub static HOST_VISIBLE: AtomicBool = AtomicBool::new(false);
    pub static HOST_SHOWN: AtomicBool = AtomicBool::new(false);
    /// Video aspect ratio (width / height) reported by the engine; 0 means unknown.
    pub static HOST_ASPECT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    /// 30 Hz sync timer owned by the Win32 message loop: keeps the native video window glued directly
    /// below the transparent main window while it is on screen, without touching it on idle ticks.
    pub unsafe extern "system" fn sync_timer(_hwnd: isize, _msg: u32, _id: usize, _time: u32) {
        let host = HOST_HWND.load(Ordering::Relaxed);
        let main = MAIN_HWND.load(Ordering::Relaxed);
        if host == 0 || IsWindow(host) == 0 { return; }
        let hide = || {
            if HOST_SHOWN.swap(false, Ordering::Relaxed) { ShowWindow(host, 0); }
        };
        let main_ok = main != 0 && IsWindow(main) != 0 && IsWindowVisible(main) != 0 && IsIconic(main) == 0;
        if !HOST_VISIBLE.load(Ordering::Relaxed) || !main_ok { hide(); return; }
        let (x, y, w, h) = *HOST_POS.lock().unwrap();
        if w < 8 || h < 8 { hide(); return; }
        // HOST_POS is in physical pixels relative to the main window's client area (the WebView viewport).
        let mut pt = POINT { x, y };
        if ClientToScreen(main, &mut pt) == 0 { hide(); return; }
        let (sx, sy) = (pt.x, pt.y);
        let was_shown = HOST_SHOWN.load(Ordering::Relaxed);
        let mut cr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(host, &mut cr);
        let moved = cr.left != sx || cr.top != sy || (cr.right - cr.left) != w || (cr.bottom - cr.top) != h;
        let directly_below_main = GetWindow(main, GW_HWNDNEXT) == host;
        if !was_shown {
            // SW_SHOWNOACTIVATE (4) shows the video window without stealing focus from the WebView, then
            // it is inserted directly BELOW the transparent main window in z-order. DWM composites the
            // main window's transparent WebView pixels over it, so DOM bars float above the real picture.
            ShowWindow(host, 4);
            HOST_SHOWN.store(true, Ordering::Relaxed);
            let _ = SetWindowPos(host, main, sx, sy, w, h, SWP_NOACTIVATE);
        } else if moved {
            let _ = SetWindowPos(host, main, sx, sy, w, h, SWP_NOACTIVATE);
        } else if !directly_below_main {
            // Activating the main window from the taskbar/Alt+Tab raises all owned tool windows together,
            // which can push the mpv window above the WebView (the picture then hides the controls).
            // Re-insert it directly below the main window; SWP_NOMOVE|SWP_NOSIZE keeps it cheap.
            let _ = SetWindowPos(host, main, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvState {
    pub available: bool, pub active: bool, pub position_ms: u64, pub duration_ms: u64, pub paused: bool, pub ended: bool,
    pub hwdec: String, pub vo: String, pub video_w: u32, pub video_h: u32, pub fps: f64, pub dropped_frames: u64,
    /// Frames dropped by the video output / display sync (`frame-drop-count`), distinct from decoder drops.
    #[serde(default)] pub vo_dropped_frames: u64,
    /// Whether mpv display sync is active (smooth frame pacing instead of render-all mode).
    #[serde(default)] pub display_sync_active: bool,
    /// Estimated display refresh rate in Hz as reported by mpv (`display-fps`); 0 when not yet known.
    #[serde(default)] pub display_fps: f64,
    pub subtitle: String, pub tracks: Vec<MpvTrack>,
    /// Monotonic number assigned when a new file is handed to mpv; lets the UI identify one actual play.
    #[serde(default)] pub load_seq: u64,
    /// True only after FILE_LOADED for the latest open request; the UI waits for this before attaching a DASH audio track.
    #[serde(default)] pub file_loaded: bool,
    /// True when mpv currently reports a selected audio track (including an attached external AAC track).
    #[serde(default)] pub audio_ready: bool,
}
impl MpvState {
    pub fn empty(available: bool) -> Self { Self { available, active: false, position_ms: 0, duration_ms: 0, paused: false, ended: false, hwdec: String::new(), vo: String::new(), video_w: 0, video_h: 0, fps: 0.0, dropped_frames: 0, vo_dropped_frames: 0, display_sync_active: false, display_fps: 0.0, subtitle: String::new(), tracks: vec![], load_seq: 0, file_loaded: false, audio_ready: false } }
}

static LOAD_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Latest file handed to the native video engine. Zero means no load has been issued yet.
pub fn current_load_seq() -> u64 { LOAD_SEQ.load(std::sync::atomic::Ordering::Acquire) }
#[derive(Clone, Serialize)]
pub struct MpvTrack { pub id: i64, pub kind: String, pub title: String, pub lang: String, pub selected: bool, pub external: bool, pub codec: String }

/// Maximum number of recent mpv log lines kept for diagnostics (bounded ring buffer).
const DIAG_LOG_CAP: usize = 400;

struct Inner {
    mpv: Option<MpvHandle>, active: bool, paused: bool, ended: bool, audio_only: bool,
    file_loaded: bool, requested_path: String, audio_ready: bool,
    hwdec: String, vo: String, video_w: u32, video_h: u32, fps: f64, dropped: u64, vo_dropped: u64, display_sync: bool, display_fps: f64, subtitle: String, tracks: Vec<MpvTrack>,
    /// Recent mpv log lines for the current/newest playback (hardware decode fallback reasons, VO warnings).
    logs: VecDeque<String>,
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
    // A normal top-level popup (not a WS_CHILD of the transparent WebView): mpv renders into a real DWM
    // redirection surface. The sync timer keeps it directly below the main window, so the transparent
    // WebView pixels composite over the live video. Tool window + no-activate keeps it off the taskbar
    // and prevents it from stealing keyboard focus from the WebView.
    let h = unsafe { win::CreateWindowExW(win::WS_EX_TOOLWINDOW | win::WS_EX_NOACTIVATE, class.as_ptr(), title.as_ptr(), win::WS_POPUP | win::WS_CLIPCHILDREN | win::WS_CLIPSIBLINGS, 0, 0, 16, 16, 0, 0, 0, std::ptr::null_mut()) };
    if h == 0 { eprintln!("[wplayer-mpv] CreateWindowExW failed"); return 0; }
    win::HOST_HWND.store(h, Ordering::SeqCst);
    unsafe { win::SetTimer(main, 0x5750, 33, Some(win::sync_timer)); }
    eprintln!("[wplayer-mpv] host window created");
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
        // Bilibili 126 streams are HEVC Main10 profile 8 with HLG/BT.2020 and Dolby Vision RPU.
        // Without a tone-mapping chain gpu-next renders them as dark/washed-out SDR. Respect the display's
        // HDR capability via target-colorspace-hint and apply a colour-preserving HDR->SDR mapping otherwise.
        // Keep the peak static (hdr-compute-peak=no): per-scene/per-frame peak detection makes the whole
        // picture visibly pulse between bright and dim while scenes or moving highlights change. SDR files
        // are unaffected because the mapping chain only runs for HDR/BT.2020 sources.
        set_opt("target-colorspace-hint", "yes"); set_opt("tone-mapping", "bt.2446a"); set_opt("hdr-compute-peak", "no");
        // Fit the complete video inside the native rectangle while preserving its original aspect ratio
        // (contain, centered). panscan must stay 0 so a window whose ratio differs from the video never
        // crops the edges; the unused area is letterboxed/pillarboxed by mpv instead.
        set_opt("panscan", "0"); set_opt("keepaspect", "yes");
        set_opt("keep-open", "yes"); set_opt("force-window", "yes"); set_opt("sub-auto", "fuzzy"); set_opt("sub-codepage", "utf8");
        set_opt("volume", "85"); set_opt("audio-file-auto", "no"); set_opt("resume-playback", "no");
        set_opt("user-agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36");
        #[cfg(windows)]
        { let host = win::HOST_HWND.load(Ordering::SeqCst); if host != 0 { set_opt("wid", &host.to_string()); } else { eprintln!("[wplayer-mpv] WARNING: host window not initialized on main thread"); } }
        let r = unsafe { (api.initialize)(handle) };
        if r < 0 { unsafe { (api.terminate_destroy)(handle); } return Err(format!("mpv_initialize 失败: {}", mpv_err(api, r))); }
        { let lvl = CString::new("info").unwrap(); unsafe { (api.request_log_messages)(handle, lvl.as_ptr()); } }
        let inner = Arc::new(Mutex::new(Inner { mpv: Some(handle), active: false, paused: false, ended: false, audio_only: false, file_loaded: false, requested_path: String::new(), audio_ready: false, hwdec: String::new(), vo: String::new(), video_w: 0, video_h: 0, fps: 0.0, dropped: 0, vo_dropped: 0, display_sync: false, display_fps: 0.0, subtitle: String::new(), tracks: Vec::new(), logs: VecDeque::new() }));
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
                    MPV_EVENT_FILE_LOADED => {
                        // FILE_LOADED has no request id. Confirm mpv's current path is the file this open queued, so a late
                        // event from a replaced file cannot unlock the next open's audio track. Never hold the state lock here.
                        let (active, expected) = { let g = ev_inner.lock().unwrap(); (g.active, g.requested_path.clone()) };
                        if active && !expected.is_empty() {
                            let c = CString::new("path").unwrap(); let mut p: *mut c_char = std::ptr::null_mut();
                            let r = unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_STRING, &mut p as *mut _ as *mut c_void) };
                            let matched = r >= 0 && !p.is_null() && unsafe { CStr::from_ptr(p) }.to_str().ok() == Some(expected.as_str());
                            if r >= 0 && !p.is_null() { unsafe { (api.free)(p as *mut c_void) }; }
                            let mut g = ev_inner.lock().unwrap();
                            if g.active && g.requested_path == expected && matched { g.file_loaded = true; }
                        }
                        let mut g = ev_inner.lock().unwrap(); g.ended = false;
                    }
                    MPV_EVENT_END_FILE => { let e = unsafe { &*(ev.data as *const MpvEventEndFile) }; if e.reason == 0 { let mut g = ev_inner.lock().unwrap(); g.ended = true; g.paused = true; } }
                    MPV_EVENT_LOG_MESSAGE => { if ev.data.is_null() { continue; } let m = unsafe { &*(ev.data as *const MpvEventLogMessage) }; let text = unsafe { CStr::from_ptr(m.text) }.to_string_lossy(); let prefix = unsafe { CStr::from_ptr(m.prefix) }.to_string_lossy(); let line = format!("[{}] {}", prefix.trim(), text.trim_end()); eprintln!("[mpv {}] {}", prefix, text.trim_end()); let mut g = ev_inner.lock().unwrap(); if g.logs.len() >= DIAG_LOG_CAP { g.logs.pop_front(); } g.logs.push_back(line); }
                    // Do not clear `ended` here: keep-open can emit PLAYBACK_RESTART at EOF. The
                    // next poll_props reads eof-reached and clears it after a real seek/new file.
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
        let get_flag = |name: &str| -> Option<bool> { let c = CString::new(name).unwrap(); let mut v: c_int = 0; let r = unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_FLAG, &mut v as *mut _ as *mut c_void) }; if r >= 0 { Some(v != 0) } else { None } };
        let get_f64 = |name: &str| -> f64 { let c = CString::new(name).unwrap(); let mut v: f64 = 0.0; if unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_DOUBLE, &mut v as *mut _ as *mut c_void) } >= 0 { v } else { 0.0 } };
        let pause_flag = get_flag("pause");
        let hwdec = get_str("hwdec-current"); let vo = get_str("current-vo");
        let w = get_i64("width"); let hh = get_i64("height"); let fps = get_f64("estimated-vf-fps"); let dropped = get_i64("decoder-frame-drop-count");
        // Query the live selected audio track. This is true after external AAC is attached and false while only video/danmaku exist.
        let selected_audio = !get_str("current-tracks/audio/id").is_empty();
        // Display-sync drops are counted separately by mpv; for 4K/8K playback the VO-side count is the
        // metric that matters, so report both instead of only the decoder counter.
        let vo_dropped = get_i64("frame-drop-count");
        let display_sync = get_flag("display-sync-active").unwrap_or(false);
        let display_fps = get_f64("display-fps");
        let sub = get_str("current-tracks/sub/title");
        let tracks = read_track_list(api, h);
        // `keep-open=yes` keeps the last frame after EOF and can emit PLAYBACK_RESTART again, so the
        // event flag alone missed completion (UI stayed "playing" forever). Poll mpv's authoritative
        // eof-reached property; seeking away or loading another file clears it again.
        let eof_reached = get_flag("eof-reached");
        let mut g = self.inner.lock().unwrap();
        if let Some(paused) = pause_flag { if g.active && !g.ended { g.paused = paused; } }
        if let Some(eof) = eof_reached { if g.active { g.ended = eof; } }
        if !hwdec.is_empty() { g.hwdec = hwdec; }
        if !vo.is_empty() { g.vo = vo; }
        g.video_w = w.max(0) as u32; g.video_h = hh.max(0) as u32;
        if w > 0 && hh > 0 { win::HOST_ASPECT.store((w as f32 / hh as f32).to_bits(), Ordering::Relaxed); }
        if fps > 0.0 { g.fps = fps; }
        g.dropped = dropped.max(0) as u64;
        g.vo_dropped = vo_dropped.max(0) as u64;
        g.display_sync = display_sync;
        g.display_fps = if display_fps.is_finite() && display_fps > 0.0 { display_fps } else { 0.0 };
        if let Some(tracks) = tracks { g.tracks = tracks; }
        if !sub.is_empty() { g.subtitle = sub; }
        g.audio_ready = selected_audio;
    }
    pub fn state(&self) -> MpvState {
        self.poll_props();
        let Some(api) = api() else { return MpvState::empty(false); };
        let g = self.inner.lock().unwrap();
        let Some(h) = g.mpv else { return MpvState::empty(false); };
        let mut p: f64 = 0.0; let mut d: f64 = 0.0;
        let c = CString::new("time-pos").unwrap(); unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_DOUBLE, &mut p as *mut _ as *mut c_void) };
        let c = CString::new("duration").unwrap(); unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_DOUBLE, &mut d as *mut _ as *mut c_void) };
        let load_seq = LOAD_SEQ.load(std::sync::atomic::Ordering::Acquire);
        let loaded = g.file_loaded && g.active;
        MpvState { load_seq, file_loaded: loaded, audio_ready: if loaded { g.audio_ready } else { false }, available: true, active: g.active, position_ms: (p.max(0.0) * 1000.0) as u64, duration_ms: (d.max(0.0) * 1000.0) as u64, paused: g.paused, ended: g.ended, hwdec: g.hwdec.clone(), vo: g.vo.clone(), video_w: g.video_w, video_h: g.video_h, fps: g.fps, dropped_frames: g.dropped, vo_dropped_frames: g.vo_dropped, display_sync_active: g.display_sync, display_fps: g.display_fps, subtitle: g.subtitle.clone(), tracks: g.tracks.clone() }
    }
}

/// Start playing a local file or URL. Subtitles are auto-detected beside local files (sub-auto).
pub fn open(url: &str, start_ms: u64, paused: bool, audio_only: bool, title: &str) -> Result<MpvState, String> {
    let eng = MpvEngine::get_or_create()?;
    let api = api().ok_or_else(|| "libmpv 不可用".to_string())?;
    {
        let mut g = eng.inner.lock().unwrap();
        g.active = true; g.ended = false; g.paused = paused; g.audio_only = audio_only; g.file_loaded = false; g.audio_ready = false; g.requested_path = url.to_string(); g.dropped = 0; g.vo_dropped = 0; g.display_sync = false; g.display_fps = 0.0; g.hwdec.clear(); g.vo.clear(); g.subtitle.clear();
        g.video_w = 0; g.video_h = 0; g.fps = 0.0;
        g.tracks.clear();
        g.logs.clear(); // diagnostics belong to the newest file only
        LOAD_SEQ.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }
    let h = eng.inner.lock().unwrap().mpv.unwrap();
    let cstr = |s: &str| CString::new(s.replace('\0', "")).unwrap();
    let cmd = cstr("loadfile"); let file = cstr(url); let mode = cstr("replace");
    let mut args: Vec<*const c_char> = vec![cmd.as_ptr(), file.as_ptr(), mode.as_ptr(), std::ptr::null()];
    eprintln!("[wplayer-mpv] open url={url} start={start_ms} paused={paused} audio_only={audio_only}");
    let r = unsafe { (api.command)(h, args.as_mut_ptr()) };
    if r < 0 { return Err(format!("mpv 打开失败: {}", mpv_err(api, r))); }
    // libmpv queues loadfile asynchronously; return without blocking local playback. The event thread records FILE_LOADED
    // for the requested path and state() reports fileLoaded, so the DASH caller can wait on its own load sequence.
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
    if name == "pause" { let mut g = eng.inner.lock().unwrap(); g.paused = on; if !on { g.ended = false; } }
    Ok(())
}
pub fn set_string(name: &str, value: &str) -> Result<(), String> {
    let Some(api) = api() else { return Err("libmpv 不可用".into()); };
    let Some(eng) = ENGINE.lock().unwrap().clone() else { return Err("播放器尚未创建".into()); };
    let h = eng.inner.lock().unwrap().mpv.ok_or("mpv 句柄无效")?;
    let c = CString::new(name).unwrap(); let v = CString::new(value).unwrap();
    // mpv_set_property with MPV_FORMAT_STRING expects a pointer to a `char *` (address of the
    // C string pointer), not the string bytes themselves. Passing `v.as_ptr()` directly was read
    // as a pointer value whose first "character" is the address, so dynamic string options like
    // video-sync / hwdec / interpolation were rejected with a format error.
    let mut ptr: *mut c_char = v.as_ptr() as *mut c_char;
    let r = unsafe { (api.set_property)(h, c.as_ptr(), MPV_FORMAT_STRING, &mut ptr as *mut *mut c_char as *mut c_void) };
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

/// Read a string-typed mpv property for diagnostics and UI confirmation (returns empty on error).
pub fn get_string_prop(name: &str) -> String {
    let Some(api) = api() else { return String::new(); };
    let Some(eng) = ENGINE.lock().unwrap().clone() else { return String::new(); };
    let h = { eng.inner.lock().unwrap().mpv };
    let Some(h) = h else { return String::new(); };
    let c = CString::new(name).unwrap(); let mut p: *mut c_char = std::ptr::null_mut();
    let r = unsafe { (api.get_property)(h, c.as_ptr(), MPV_FORMAT_STRING, &mut p as *mut *mut c_char as *mut c_void) };
    if r < 0 || p.is_null() { return String::new(); }
    let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().to_string();
    unsafe { (api.free)(p as *mut c_void) };
    s
}

/// Snapshot of the recent native mpv log lines (newest last). Used by Settings → “视频诊断” so users can
/// see why a codec fell back to software decoding or which VO/display-sync path was chosen.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvDiag { pub lines: Vec<String>, pub hwdec: String, pub video_sync: String, pub hwdec_current: String, pub vo: String, pub display_sync: bool, pub video_w: u32, pub video_h: u32, pub fps: f64, pub decoder_drops: u64, pub vo_drops: u64, pub active: bool }

pub fn diag_snapshot() -> MpvDiag {
    let eng = { ENGINE.lock().unwrap().clone() };
    let Some(eng) = eng else { return MpvDiag { lines: vec![], hwdec: String::new(), video_sync: String::new(), hwdec_current: String::new(), vo: String::new(), display_sync: false, video_w: 0, video_h: 0, fps: 0.0, decoder_drops: 0, vo_drops: 0, active: false }; };
    let _ = eng.state(); // refresh polled props before reading
    // Read mpv properties before locking the state (get_string_prop also locks the engine).
    let hwdec = get_string_prop("hwdec"); let video_sync = get_string_prop("video-sync");
    let g = eng.inner.lock().unwrap();
    MpvDiag { lines: g.logs.iter().cloned().collect(), hwdec, video_sync, hwdec_current: g.hwdec.clone(), vo: g.vo.clone(), display_sync: g.display_sync, video_w: g.video_w, video_h: g.video_h, fps: g.fps, decoder_drops: g.dropped, vo_drops: g.vo_dropped, active: g.active }
}

/// Video decoding / frame-pacing preferences for the next and current file. Every option is applied
/// through the corrected `set_string` (pointer-to-C-string) so failures are real mpv errors instead
/// of the old pointer bug; callers can surface them or keep the previous value.
pub const HWDEC_MODES: &[&str] = &["auto-safe", "auto", "auto-copy", "d3d11va", "d3d11va-copy", "nvdec", "nvdec-copy", "dxva2", "dxva2-copy", "no"];
pub const VIDEO_SYNC_MODES: &[&str] = &["audio", "display-resample", "display-resample-vdrop", "display-resample-desync", "display-tempo", "desync"];

pub fn set_hwdec_mode(mode: &str) -> Result<(), String> {
    if !HWDEC_MODES.contains(&mode) { return Err(format!("不支持的硬件解码模式: {mode}")); }
    set_string("hwdec", mode)
}

pub fn set_video_sync(mode: &str) -> Result<(), String> {
    if !VIDEO_SYNC_MODES.contains(&mode) { return Err(format!("不支持的显示同步模式: {mode}")); }
    set_string("video-sync", mode)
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
        { let mut g = eng.inner.lock().unwrap(); g.active = false; g.tracks.clear(); }
        let _ = command(&["stop"]);
        // Keep HOST_SHOWN until the UI-thread sync timer observes HOST_VISIBLE=false and hides the child;
        // calling ShowWindow from this worker thread could block on the window owner's message loop.
        #[cfg(windows)] { win::HOST_VISIBLE.store(false, Ordering::SeqCst); if let Ok(mut pos) = win::HOST_POS.lock() { *pos = (0, 0, 0, 0); } }
    }
}
pub fn available() -> bool { api().is_some() }
pub fn is_active() -> bool { ENGINE.lock().unwrap().as_ref().map(|e| e.inner.lock().unwrap().active).unwrap_or(false) }
pub fn current_state() -> MpvState {
    let eng = { ENGINE.lock().unwrap().clone() };
    if let Some(e) = eng { e.state() } else { MpvState::empty(available()) }
}

/// Return the engine to its idle/stopped state without destroying the libmpv context.
/// The original `stop()` only paused playback and left `active=true`; after leaving the video
/// stage, WPlayer could then mistake a background video for a playing audio track.
pub fn idle() -> Result<(), String> {
    command(&["stop"])?;
    let Some(eng) = ENGINE.lock().unwrap().clone() else { return Ok(()); };
    let mut g = eng.inner.lock().unwrap();
    g.active = false; g.ended = false; g.paused = false; g.audio_only = false; g.file_loaded = false; g.audio_ready = false;
    g.tracks.clear();
    g.video_w = 0; g.video_h = 0; g.fps = 0.0; g.dropped = 0; g.vo_dropped = 0; g.display_sync = false; g.display_fps = 0.0;
    Ok(())
}

// ── Additive helpers (no callbacks / property polling; existing engine behaviour above is unchanged) ──

static DANMAKU_GEN: AtomicU64 = AtomicU64::new(1);

/// Remove old generated danmaku scripts, keeping the newest 12 so mpv can still be reading one.
fn prune_danmaku_dir(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return; };
    let mut files: Vec<(u64, PathBuf)> = Vec::new();
    for ent in rd.flatten() {
        let name = ent.file_name();
        let name = name.to_string_lossy();
        let Some(gen) = name.strip_prefix("danmaku-").and_then(|s| s.strip_suffix(".ass")).and_then(|s| s.parse::<u64>().ok()) else { continue; };
        files.push((gen, ent.path()));
    }
    if files.len() <= 12 { return; }
    files.sort_by_key(|(g, _)| *g);
    let remove = files.len() - 12;
    for (_, p) in files.into_iter().take(remove) { let _ = std::fs::remove_file(p); }
}

/// Serialize generated subtitle-track writes. A late older danmaku request must not attach its stale ASS
/// after a newer settings/quality change has already installed the current one.
static SUBTITLE_TRACK_LOCK: Mutex<()> = Mutex::new(());
/// Highest frontend danmaku request generation already applied; an out-of-order older push must not overwrite it.
static LATEST_DANMAKU_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Latest user-requested danmaku visibility. New generated tracks are only data carriers; this flag controls whether mpv draws subtitles.
pub fn set_sub_visibility(on: bool) -> Result<(), String> { set_flag("sub-visibility", on) }
/// Add an ASS track under a stable title and remove every earlier generated track of the same family.
/// mpv's `sub-add` always appends a new external track; without this cleanup every danmaku setting or
/// quality switch accumulated dead tracks and could leave the stale/old one selected.
fn replace_generated_track(p: &str, title: &str, prefix: &str) -> Result<(), String> {
    command(&["sub-add", p, "select", title])?;
    let Some(api) = api() else { return Ok(()); };
    let Some(eng) = ENGINE.lock().unwrap().clone() else { return Ok(()); };
    let h = { eng.inner.lock().unwrap().mpv };
    let Some(h) = h else { return Ok(()); };
    if let Some(tracks) = read_track_list(api, h) {
        let subs: Vec<&MpvTrack> = tracks.iter().filter(|t| t.kind == "sub" && t.external).collect();
        let mut generated = subs.iter().filter(|t| t.title == title || (t.codec == "ass" && t.title.starts_with(prefix) && t.id > 0)).map(|t| t.id).collect::<Vec<_>>();
        generated.sort_unstable();
        let keep = generated.pop();
        if let Some(keep) = keep {
            // Update our cached list immediately so the UI sees only the newly selected real family track.
            if let Ok(mut g) = eng.inner.lock() { if let Some(list) = read_track_list(api, h) { g.tracks = list; } }
            for id in generated {
                let _ = command(&["sub-remove", &id.to_string()]);
            }
            let _ = keep;
        }
    }
    Ok(())
}
/// Write the ASS danmaku script under a fresh file name and select it in mpv via "sub-add".
/// Never overwrites a script mpv may still have open, so switching quality or changing danmaku
/// settings always attaches a clean, current track for the playing file. The previous generated
/// WPlayer danmaku track is removed so stale comments cannot survive a quality/settings switch.
pub fn load_danmaku(dir: &Path, ass: &str, seq: Option<u64>) -> Result<(), String> {
    if let Some(seq) = seq { LATEST_DANMAKU_SEQ.fetch_max(seq, Ordering::SeqCst); }
    if api().is_none() { return Err("libmpv 不可用".into()); }
    if ENGINE.lock().unwrap().is_none() { return Err("播放器尚未创建".into()); }
    let _guard = SUBTITLE_TRACK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(seq) = seq { if seq < LATEST_DANMAKU_SEQ.load(Ordering::SeqCst) { return Ok(()); } }
    std::fs::create_dir_all(dir).map_err(|e| format!("创建弹幕目录失败: {e}"))?;
    let gen = DANMAKU_GEN.fetch_add(1, Ordering::Relaxed);
    let name = format!("danmaku-{gen:05}.ass");
    let path = dir.join(&name);
    std::fs::write(&path, ass.as_bytes()).map_err(|e| format!("写入弹幕脚本失败: {e}"))?;
    let p = path.to_string_lossy().to_string();
    // Give the generated track a stable title: the video stage uses it to exclude danmaku from "字幕轨" cycling.
    if let Err(e) = replace_generated_track(&p, "WPlayer 弹幕", "danmaku-") {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    prune_danmaku_dir(dir);
    Ok(())
}
/// Load an ASS subtitle (Bilibili CC / translated captions) into the native video surface.
/// The DOM `.vs-subtitle` overlay is hidden beneath the mpv child window during hardware playback,
/// so Bilibili's online captions must be rendered by libass as a real native track like local subtitles.
/// An empty script/selection removes the generated track. Stable title `WPlayer 字幕` keeps it separate
/// from danmaku (`WPlayer 弹幕`) and from user-embedded/external subtitle tracks.
pub fn load_subtitle(dir: &Path, ass: Option<&str>) -> Result<(), String> {
    if api().is_none() { return Err("libmpv 不可用".into()); }
    if ENGINE.lock().unwrap().is_none() { return Err("播放器尚未创建".into()); }
    let _guard = SUBTITLE_TRACK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ass) = ass.filter(|s| !s.trim().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建字幕目录失败: {e}"))?;
        let gen = DANMAKU_GEN.fetch_add(1, Ordering::Relaxed);
        let name = format!("subtitle-{gen:05}.ass");
        let path = dir.join(&name);
        std::fs::write(&path, ass.as_bytes()).map_err(|e| format!("写入字幕脚本失败: {e}"))?;
        let p = path.to_string_lossy().to_string();
        if let Err(e) = replace_generated_track(&p, "WPlayer 字幕", "subtitle-") {
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        Ok(())
    } else {
        // No subtitle chosen: remove only previously generated `WPlayer 字幕` tracks, keep user tracks.
        let Some(api) = api() else { return Ok(()); };
        let Some(eng) = ENGINE.lock().unwrap().clone() else { return Ok(()); };
        let h = { eng.inner.lock().unwrap().mpv };
        let Some(h) = h else { return Ok(()); };
        if let Some(tracks) = read_track_list(api, h) {
            let ids: Vec<i64> = tracks.iter().filter(|t| t.kind == "sub" && t.external && t.title == "WPlayer 字幕").map(|t| t.id).collect();
            for id in ids { let _ = command(&["sub-remove", &id.to_string()]); }
            if let Ok(mut g) = eng.inner.lock() { if let Some(list) = read_track_list(api, h) { g.tracks = list; } }
        }
        Ok(())
    }
}

/// Ask mpv for a freeze frame (libass subtitles included) and return it as a data URL.
pub fn snapshot_data_url(dir: &Path) -> Result<String, String> {
    use base64::Engine as _;
    if api().is_none() { return Err("libmpv 不可用".into()); }
    if !is_active() { return Err("视频尚未开始播放".into()); }
    std::fs::create_dir_all(dir).map_err(|e| format!("创建截帧目录失败: {e}"))?;
    let id = DANMAKU_GEN.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("freeze-{}-{id}.png", std::process::id()));
    let p = path.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&path);
    let mut last_err = String::new();
    for attempt in 0..3 {
        let _ = std::fs::remove_file(&path);
        if let Err(e) = command(&["screenshot-to-file", &p, "subtitles"]) { last_err = e; } else {
            let mut seen: u64 = 0; let mut stable = 0; let mut done = false;
            for _ in 0..250 {
                if let Ok(meta) = std::fs::metadata(&path) {
                    let len = meta.len();
                    if len > 64 && len == seen { stable += 1; if stable >= 2 { done = true; break; } } else { stable = 0; }
                    seen = len;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            if done {
                if let Ok(bytes) = std::fs::read(&path) {
                    if bytes.len() > 64 {
                        let mime = if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) { Some("image/png") } else if bytes.starts_with(&[0xFF, 0xD8]) { Some("image/jpeg") } else { None };
                        if let Some(mime) = mime {
                            let _ = std::fs::remove_file(&path);
                            return Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)));
                        }
                    }
                }
                last_err = "mpv 截帧尚未就绪".into();
            } else { last_err = "mpv 截帧超时".into(); }
        }
        let _ = std::fs::remove_file(&path);
        if attempt < 2 { std::thread::sleep(std::time::Duration::from_millis(60)); }
    }
    Err(if last_err.is_empty() { "无法截取当前视频画面".into() } else { format!("无法截取当前视频画面: {last_err}") })
}

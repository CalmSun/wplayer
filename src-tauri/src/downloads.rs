//! Safe download publication and host-side task coordination.
//!
//! NetEase's downloader first writes the actual audio container into an isolated staging folder.
//! These helpers publish the completed file under a fresh, collision-free name and write the
//! optional lyric sidecar through a sibling temp file. Existing downloads and lyrics are never
//! overwritten by the application's download commands. The provider keeps its bytes in the
//! caller's per-operation staging folder; publication moves them to a fresh name.
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

const AUDIO_EXTENSIONS: &[&str] = &["flac", "m4a", "ogg", "wav", "mp3"];
static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);
static STAGE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Reserve a unique staging folder for one download. The sequence prevents collisions even for
/// two requests with the same song id in the same millisecond and process.
pub fn new_stage_dir(staging_root: &Path, song_id: i64) -> PathBuf {
    let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    staging_root.join(format!("ne-{song_id}-{}-{}-{seq}", std::process::id(), wplayer_library::unix_ms_now()))
}

/// One active download operation at a time. The permit is owned so it can be held across awaits.
pub struct DownloadCoordinator {
    gate: Arc<Semaphore>,
    cancel: AtomicBool,
    active_batch: AtomicU64,
    next_batch: AtomicU64,
}
impl Default for DownloadCoordinator {
    fn default() -> Self {
        Self { gate: Arc::new(Semaphore::new(1)), cancel: AtomicBool::new(false), active_batch: AtomicU64::new(0), next_batch: AtomicU64::new(1) }
    }
}
impl DownloadCoordinator {
    /// Reject overlapping single/batch operations instead of racing on the same output paths.
    pub fn try_acquire(&self) -> Result<DownloadPermit, String> {
        let permit = self.gate.clone().try_acquire_owned().map_err(|_| "已有下载任务正在进行中，请等待完成或先停止当前任务".to_string())?;
        Ok(DownloadPermit { _permit: permit })
    }
    /// Start a batch token. The caller owns the DownloadPermit for the whole operation and must
    /// call finish_batch in its cleanup path (prefer BatchFinish for cancellation-safe teardown).
    pub fn begin_batch_id(&self) -> u64 {
        let id = self.next_batch.fetch_add(1, Ordering::AcqRel);
        self.cancel.store(false, Ordering::Release);
        self.active_batch.store(id, Ordering::Release);
        id
    }
    pub fn batch_cancelled(&self, id: u64) -> bool {
        self.active_batch.load(Ordering::Acquire) == id && self.cancel.load(Ordering::Acquire)
    }
    /// Request a stop after the current item. A no-op when only a single download is running.
    pub fn cancel_batch(&self) {
        if self.active_batch.load(Ordering::Acquire) != 0 { self.cancel.store(true, Ordering::Release); }
    }
    /// Clear only the token belonging to this batch; a stale cleanup cannot reset a newer batch.
    pub fn finish_batch(&self, id: u64) {
        let _ = self.active_batch.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire);
        if self.active_batch.load(Ordering::Acquire) == 0 { self.cancel.store(false, Ordering::Release); }
    }
}
pub struct DownloadPermit { _permit: OwnedSemaphorePermit }
/// Cancellation-safe cleanup for an async command: drop clears only the token it created.
pub struct BatchFinish { pub coordinator: Arc<DownloadCoordinator>, pub id: u64, pub _permit: DownloadPermit }
impl Drop for BatchFinish {
    fn drop(&mut self) { self.coordinator.finish_batch(self.id); }
}

/// Make a user-visible, portable filename stem without discarding the song title.
pub fn safe_file_stem(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    let safe = safe.trim().trim_end_matches(['.', ' ']).to_string();
    if safe.is_empty() { "song".into() } else { safe }
}

fn exists(path: &Path) -> bool { fs::symlink_metadata(path).is_ok() }
fn occupied(dir: &Path, stem: &str) -> bool {
    AUDIO_EXTENSIONS.iter().any(|ext| exists(&dir.join(format!("{stem}.{ext}"))))
        || exists(&dir.join(format!("{stem}.lrc"))) || exists(&dir.join(format!("{stem}.LRC")))
}

/// Pick a free stem for both the audio and its same-name lyric sidecar. Existing files of any
/// supported audio extension, or an existing sidecar, reserve the name.
pub fn choose_destination(dir: &Path, desired_stem: &str, ext: &str) -> Result<CommittedAudio, String> {
    for n in 0..10_000u32 {
        let stem = if n == 0 { desired_stem.to_string() } else { format!("{desired_stem} ({n})") };
        if occupied(dir, &stem) { continue; }
        return Ok(CommittedAudio {
            path: wplayer_netease::official::with_audio_extension(&dir.join(&stem), ext),
            lrc_path: wplayer_netease::official::with_audio_extension(&dir.join(&stem), "lrc"),
        });
    }
    Err("下载目录中同名文件过多，请整理后重试".into())
}

/// Destination paths chosen for one downloaded song. Kept together so the sidecar always has
/// the same unique stem as the audio it belongs to.
#[derive(Debug, Clone)]
pub struct CommittedAudio { pub path: PathBuf, pub lrc_path: PathBuf }

fn temp_path(dir: &Path, purpose: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".wplayer-{}-{}-{seq}.{purpose}.part", std::process::id(), wplayer_library::unix_ms_now()))
}

fn install_staged(staged: &Path, target: &Path, dir: &Path) -> Result<(), String> {
    // Same-volume rename is atomic and preserves the already complete download.
    match fs::rename(staged, target) {
        Ok(()) => return Ok(()),
        Err(rename_error) => {
            if exists(target) { return Err(format!("目标文件已存在，未覆盖：{}", target.display())); }
            // Custom download folders may be on another drive. Copy to a sibling temp on the
            // destination volume first, then publish only the fully copied file.
            let temp = temp_path(dir, "audio");
            let copied = (|| -> std::io::Result<()> {
                fs::copy(staged, &temp)?;
                fs::rename(&temp, target)?;
                Ok(())
            })();
            if let Err(copy_error) = copied {
                let _ = fs::remove_file(&temp);
                return Err(format!("保存音频失败：{copy_error}（原目录移动失败：{rename_error}）"));
            }
            let _ = fs::remove_file(staged);
            return Ok(());
        }
    }
}

/// Publish a staged audio file into `dest_dir` without replacing any existing audio or lyrics.
pub fn commit_staged_audio(staged: &Path, dest_dir: &Path, desired_stem: &str, ext: &str) -> Result<CommittedAudio, String> {
    commit_staged_audio_with(staged, dest_dir, desired_stem, ext, |staged, target, dir| install_staged(staged, target, dir))
}
/// Commit with an injected publication step so failure cleanup can be tested without mocking the filesystem.
pub fn commit_staged_audio_with<F>(staged: &Path, dest_dir: &Path, desired_stem: &str, ext: &str, publish: F) -> Result<CommittedAudio, String>
where F: FnOnce(&Path, &Path, &Path) -> Result<(), String> {
    let size = fs::metadata(staged).map(|m| m.len()).unwrap_or(0);
    if !staged.is_file() || size == 0 { return Err("未找到有效的已下载暂存音频文件".into()); }
    if ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric()) { return Err("无法识别下载音频格式".into()); }
    fs::create_dir_all(dest_dir).map_err(|e| format!("无法创建下载目录：{e}"))?;
    let target = choose_destination(dest_dir, desired_stem, ext)?;
    publish(staged, &target.path, dest_dir)?;
    Ok(target)
}

/// List the actual downloaded audio files in a per-operation staging folder. This remains valid
/// if a provider writes to the reserved stem rather than a name-derived sibling.
pub fn staged_files(stage: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(stage) else { return Vec::new(); };
    entries.flatten().filter_map(|entry| {
        let path = entry.path();
        let is_audio = path.extension().and_then(|ext| ext.to_str()).map(|ext| AUDIO_EXTENSIONS.iter().any(|known| ext.eq_ignore_ascii_case(known))).unwrap_or(false);
        (is_audio && entry.file_type().ok()?.is_file()).then_some(path)
    }).collect()
}

/// Structured result of a completed audio download. `ok`/audio success never depends on whether
/// lyrics were available; callers can report the exact lyric outcome without guessing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedDownload {
    pub path: String,
    /// "saved" (sidecar written), "none" (provider has no lyric lines), or "failed".
    pub lyrics_status: &'static str,
    pub lyrics_warning: Option<String>,
}

/// Publish a completed staged download, then try to save its lyric sidecar. Audio publication
/// failures return Err. Once audio is safely published, lyric failures are reported separately
/// and never turn the saved audio into an apparent failed download.
pub fn publish_staged(staged: &Path, dir: &Path, title: &str, ext: &str, lyrics: Result<wplayer_core::Lyrics, String>) -> Result<SavedDownload, String> {
    let desired = safe_file_stem(title);
    let committed = commit_staged_audio(staged, dir, &desired, ext)?;
    let (lyrics_status, lyrics_warning) = match lyrics {
        Ok(lyrics) => match write_lrc_sidecar(&committed.lrc_path, &lyrics) {
            Ok(true) => ("saved", None),
            Ok(false) => ("none", None),
            Err(e) => ("failed", Some(e)),
        },
        Err(e) => ("failed", Some(format!("歌词获取失败：{e}"))),
    };
    // Remove the now-empty per-download staging folder; leave any unexpected leftover bytes intact.
    if let Some(parent) = staged.parent() { let _ = fs::remove_dir(parent); }
    Ok(SavedDownload { path: committed.path.to_string_lossy().to_string(), lyrics_status, lyrics_warning })
}

/// Render timed or plain lyric lines to LRC. Plain lines remain at 00:00.00 so existing local
/// parsers can still display them without inventing per-line timing. No lines means no sidecar.
pub fn format_lrc_sidecar(lyrics: &wplayer_core::Lyrics) -> Option<String> {
    let mut out = String::new();
    for line in &lyrics.lines {
        if line.text.trim().is_empty() { continue; }
        let total = line.start_ms; let minutes = total / 60_000; let seconds = (total % 60_000) as f64 / 1000.0;
        out.push_str(&format!("[{:02}:{:05.2}]{}\n", minutes, seconds, line.text));
    }
    if out.is_empty() { None } else { Some(out) }
}

/// Write the sidecar through a sibling temp file and publish without clobbering existing lyrics.
/// Ok(false) means the provider returned no lyric lines; Err describes an actual write failure.
pub fn write_lrc_sidecar(path: &Path, lyrics: &wplayer_core::Lyrics) -> Result<bool, String> {
    let Some(text) = format_lrc_sidecar(lyrics) else { return Ok(false); };
    let parent = path.parent().ok_or_else(|| "歌词保存路径无效".to_string())?;
    let temp = temp_path(parent, "lyrics");
    let written = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if exists(path) { return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "同名歌词已存在")); }
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&temp);
        return Err(format!("保存歌词失败：{e}"));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wplayer_core::{LyricLine, Lyrics};
    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self { let p = std::env::temp_dir().join(format!("wplayer-download-test-{tag}-{}-{}", std::process::id(), TEMP_SEQ.fetch_add(1, Ordering::Relaxed))); fs::create_dir_all(&p).unwrap(); Self(p) }
    }
    impl Drop for TempDir { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
    fn timed() -> Lyrics { Lyrics { synced: true, lines: vec![LyricLine { start_ms: 62_345, text: "第二句".into(), ..Default::default() }], provider: Some("netease".into()), instrumental: false, ..Default::default() } }

    #[test]
    fn commits_under_fresh_names_and_never_overwrites_existing_audio_or_lyrics() {
        let td = TempDir::new("collision");
        let dest = td.0.join("music"); let stage = td.0.join("stage");
        fs::create_dir_all(&dest).unwrap(); fs::create_dir_all(&stage).unwrap();
        fs::write(dest.join("晴天.mp3"), b"existing audio").unwrap();
        fs::write(dest.join("晴天.lrc"), b"existing lyrics").unwrap();
        fs::write(dest.join("晴天 (1).lrc"), b"existing other lyrics").unwrap();
        let staged = stage.join("opaque-token.flac"); fs::write(&staged, b"new lossless bytes").unwrap();
        let chosen = commit_staged_audio(&staged, &dest, "晴天", "flac").unwrap();
        assert_eq!(chosen.path.file_name().unwrap(), "晴天 (2).flac");
        assert_eq!(chosen.lrc_path.file_name().unwrap(), "晴天 (2).lrc");
        assert_eq!(fs::read(&chosen.path).unwrap(), b"new lossless bytes");
        assert!(!staged.exists(), "staged file is moved out of staging on commit");
        assert_eq!(fs::read(dest.join("晴天.mp3")).unwrap(), b"existing audio");
        assert_eq!(fs::read(dest.join("晴天.lrc")).unwrap(), b"existing lyrics");
        assert_eq!(fs::read(dest.join("晴天 (1).lrc")).unwrap(), b"existing other lyrics");
        assert!(write_lrc_sidecar(&chosen.lrc_path, &timed()).unwrap());
        assert_eq!(fs::read_to_string(&chosen.lrc_path).unwrap(), "[01:02.35]第二句\n");
        assert_eq!(fs::read(dest.join("晴天.lrc")).unwrap(), b"existing lyrics");
        // A second download of the same title gets its own name, including when only a different container exists.
        let staged2 = stage.join("opaque-token-2.mp3"); fs::write(&staged2, b"another mp3").unwrap();
        let chosen2 = commit_staged_audio(&staged2, &dest, "晴天", "mp3").unwrap();
        assert_eq!(chosen2.path.file_name().unwrap(), "晴天 (3).mp3");
        assert_eq!(fs::read(&chosen2.path).unwrap(), b"another mp3");
        assert_eq!(fs::read(dest.join("晴天.mp3")).unwrap(), b"existing audio");
        // Existing sidecars are also protected by the low-level writer itself.
        assert!(write_lrc_sidecar(&dest.join("晴天.lrc"), &timed()).is_err());
        assert_eq!(fs::read(dest.join("晴天.lrc")).unwrap(), b"existing lyrics");
        assert!(fs::read_dir(&dest).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".part")));
    }

    #[test]
    fn plain_or_instrumental_lyrics_do_not_create_false_timed_or_empty_sidecars() {
        let td = TempDir::new("lyrics");
        let plain = Lyrics { synced: false, lines: vec![LyricLine { start_ms: 0, text: "第一句".into(), ..Default::default() }, LyricLine { start_ms: 0, text: "第二句".into(), ..Default::default() }], provider: Some("netease".into()), instrumental: false, ..Default::default() };
        let text = format_lrc_sidecar(&plain).unwrap(); assert_eq!(text, "[00:00.00]第一句\n[00:00.00]第二句\n");
        let instrumental = Lyrics { synced: false, lines: vec![], instrumental: true, ..Default::default() };
        assert!(format_lrc_sidecar(&instrumental).is_none());
        assert_eq!(write_lrc_sidecar(&td.0.join("纯音乐.lrc"), &instrumental), Ok(false));
        assert!(!td.0.join("纯音乐.lrc").exists());
        let path = td.0.join("纯文本.lrc"); assert_eq!(write_lrc_sidecar(&path, &plain), Ok(true));
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }

    #[test]
    fn failed_commit_leaves_no_partial_target_and_sanitizes_names() {
        let td = TempDir::new("failure"); let dest = td.0.join("music");
        let missing = td.0.join("stage").join("not-written.mp3");
        assert!(commit_staged_audio(&missing, &dest, "song", "mp3").is_err());
        assert!(!dest.join("song.mp3").exists());
        let empty = td.0.join("empty.mp3"); fs::write(&empty, b"").unwrap();
        // A zero-byte stage is not a valid download; do not publish it.
        assert!(commit_staged_audio(&empty, &dest, "song", "mp3").is_err());
        assert!(!dest.join("song.mp3").exists());
        assert_eq!(safe_file_stem("  A/B:C*D?E\"F<G>H|I.  "), "A_B_C_D_E_F_G_H_I");
        assert_eq!(safe_file_stem("   ..."), "song");
        assert_eq!(safe_file_stem("第一行\n第二行"), "第一行_第二行");
    }

    #[test]
    fn coordinator_rejects_overlap_and_cancel_only_affects_active_batch() {
        let c = Arc::new(DownloadCoordinator::default());
        c.cancel_batch(); // nothing active: no stale cancel state
        let permit = c.try_acquire().unwrap();
        assert!(c.try_acquire().is_err(), "a second download cannot share final paths or cancel state");
        let id = c.begin_batch_id();
        let guard = BatchFinish { coordinator: c.clone(), id, _permit: permit };
        assert!(!c.batch_cancelled(id));
        c.cancel_batch();
        assert!(c.batch_cancelled(id));
        assert!(c.try_acquire().is_err(), "cancel does not release the in-flight gate");
        drop(guard);
        // Reacquire immediately after the RAII guard: token and gate must both be cleared.
        let permit2 = c.try_acquire().unwrap();
        let next = c.begin_batch_id();
        assert!(!c.batch_cancelled(next));
        assert!(!c.batch_cancelled(id), "a stale token cannot cancel the new batch");
        c.finish_batch(id);
        assert!(!c.batch_cancelled(next));
        drop(permit2);
        // A permit without a batch leaves a stale cancel request harmless for a later single download.
        let _single = c.try_acquire().unwrap();
        c.cancel_batch();
        assert!(!c.batch_cancelled(next + 1));
    }

    #[test]
    fn publication_failure_leaves_no_destination_or_temp_files() {
        let td = TempDir::new("publish-fail"); let dest = td.0.join("music");
        fs::create_dir_all(&dest).unwrap(); fs::write(dest.join("旧文件.mp3"), b"original").unwrap();
        let staged = td.0.join("stage-audio.flac"); fs::write(&staged, b"complete new bytes").unwrap();
        let err = commit_staged_audio_with(&staged, &dest, "旧文件", "flac", |_src, target, _dir| {
            assert_eq!(target.file_name().unwrap(), "旧文件 (1).flac");
            Err("injected rename failure".into())
        }).unwrap_err();
        assert!(err.contains("injected"));
        assert_eq!(fs::read(dest.join("旧文件.mp3")).unwrap(), b"original");
        assert!(!dest.join("旧文件 (1).flac").exists());
        assert!(staged.is_file(), "failed publication keeps the downloaded staging bytes available to the host guard");
        let names: Vec<_> = fs::read_dir(&dest).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("旧文件.mp3")]);
        assert!(commit_staged_audio_with(&staged, &dest, "x", "../bad", |_, _, _| Ok(())).is_err());
    }

    #[test]
    fn staged_discovery_accepts_provider_owned_filename_and_rejects_non_audio_or_multiple_inputs() {
        let td = TempDir::new("discovery");
        assert!(staged_files(&td.0).is_empty());
        fs::write(td.0.join("audio.part"), b"incomplete").unwrap();
        fs::write(td.0.join("notes.txt"), b"not media").unwrap();
        fs::write(td.0.join("cover.jpg"), b"image").unwrap();
        assert!(staged_files(&td.0).is_empty(), "only completed audio files count; partial bytes and notes never get published");
        let root = td.0.parent().unwrap();
        let a = new_stage_dir(root, 123); let b = new_stage_dir(root, 123);
        assert_ne!(a, b);
        fs::create_dir_all(&a).unwrap();
        let got = a.join("audio.mp3"); fs::write(&got, b"ID3 audio").unwrap();
        assert_eq!(staged_files(&a), vec![got.clone()]);
        // Do not assume the provider picked the stem name; it can choose the actual container/name.
        let provider = a.join("downloaded-file.m4a"); fs::rename(&got, &provider).unwrap();
        assert_eq!(staged_files(&a), vec![provider]);
        fs::write(a.join(".wplayer-temp.flac.part"), b"leftover").unwrap();
        assert_eq!(staged_files(&a).len(), 1);
    }

    #[test]
    fn published_audio_reports_lyric_saved_none_failed_without_rolling_back_audio() {
        let td = TempDir::new("outcomes"); let dest = td.0.join("music");
        let stage_once = |name: &str, payload: &[u8]| {
            let stage = td.0.join(name); fs::create_dir_all(&stage).unwrap();
            let file = stage.join("audio.mp3"); fs::write(&file, payload).unwrap(); file
        };
        let saved = publish_staged(&stage_once("stage-a", b"audio payload"), &dest, "三态", "mp3", Ok(timed())).unwrap();
        assert_eq!(saved.lyrics_status, "saved"); assert!(saved.lyrics_warning.is_none());
        assert_eq!(fs::read_to_string(dest.join("三态.lrc")).unwrap(), "[01:02.35]第二句\n");
        assert_eq!(fs::read(dest.join("三态.mp3")).unwrap(), b"audio payload");
        assert!(!td.0.join("stage-a").exists(), "empty staging folder is removed after publication");
        // Same title again: provider has no lyric lines, so no sidecar is invented and the first stays intact.
        let none = publish_staged(&stage_once("stage-b", b"second payload"), &dest, "三态", "mp3", Ok(Lyrics::default())).unwrap();
        assert_eq!(none.lyrics_status, "none"); assert!(none.lyrics_warning.is_none());
        assert_eq!(Path::new(&none.path).file_name().unwrap(), "三态 (1).mp3");
        assert!(!dest.join("三态 (1).lrc").exists());
        assert_eq!(fs::read(dest.join("三态.lrc")).unwrap(), b"[01:02.35]\xe7\xac\xac\xe4\xba\x8c\xe5\x8f\xa5\n");
        assert!(!td.0.join("stage-b").exists());
        // Provider lyric error: audio remains published, result is failed with its explicit warning.
        let failed = publish_staged(&stage_once("stage-c", b"third payload"), &dest, "三态", "mp3", Err("network down".into())).unwrap();
        assert_eq!(failed.lyrics_status, "failed"); assert!(failed.lyrics_warning.unwrap().contains("network down"));
        assert_eq!(Path::new(&failed.path).file_name().unwrap(), "三态 (2).mp3");
        assert_eq!(fs::read(&failed.path).unwrap(), b"third payload");
        assert!(!dest.join("三态 (2).lrc").exists());
        assert!(!td.0.join("stage-c").exists());
        // An existing sidecar reserves that name for the audio too, so no unrelated lyric is paired with it.
        fs::write(dest.join("三态 (3).lrc"), b"unrelated existing lyrics").unwrap();
        let reserved = publish_staged(&stage_once("stage-d", b"fourth payload"), &dest, "三态", "mp3", Ok(timed())).unwrap();
        assert_eq!(reserved.lyrics_status, "saved"); assert_eq!(Path::new(&reserved.path).file_name().unwrap(), "三态 (4).mp3");
        assert_eq!(fs::read_to_string(dest.join("三态 (4).lrc")).unwrap(), "[01:02.35]第二句\n");
        assert_eq!(fs::read(&reserved.path).unwrap(), b"fourth payload");
        assert_eq!(fs::read(dest.join("三态 (3).lrc")).unwrap(), b"unrelated existing lyrics");
        // Serialization matches the TS contract consumed by single and batch UI paths.
        let value = serde_json::to_value(&saved).unwrap();
        assert_eq!(value["lyricsStatus"], "saved"); assert_eq!(value["path"], saved.path); assert!(value["lyricsWarning"].is_null());
    }
}

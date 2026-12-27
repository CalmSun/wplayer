//! Local media library for WPlayer: recursive scanning, tag reading and SQLite persistence.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::Picture;
use lofty::probe::Probe;
use lofty::tag::ItemKey;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use wplayer_core::WPlayerError;

const AUDIO_EXTS: &[&str] = &["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "wma", "aiff", "aif", "ape", "dsf"];
const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "webm", "mov", "m4v", "avi", "flv", "ts", "wmv", "rmvb"];

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Current Unix timestamp in milliseconds (used by host-side playback journaling).
pub fn unix_ms_now() -> i64 { now_ms() }

/// A local audio track.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<u32>,
    pub track_no: Option<u32>,
    pub duration_ms: u64,
    /// Uppercase container, e.g. MP3 / FLAC.
    pub format: String,
    pub sample_rate: u32,
    pub bitrate: u32,
    pub bit_depth: u32,
    pub file_path: String,
    pub file_size: u64,
    /// Cover as data URI when embedded, else None.
    pub cover: Option<String>,
    pub added_at: i64,
    pub play_count: u32,
    pub last_played_at: Option<i64>,
}

/// A local video file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoItem {
    pub id: String,
    pub title: String,
    pub file_path: String,
    pub file_size: u64,
    pub duration_ms: u64,
    pub format: String,
    pub added_at: i64,
    pub play_count: u32,
    pub last_played_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayEntry {
    pub track_id: String,
    pub title: String,
    pub item_json: String,
    pub added_at: i64,
    pub position: i64,
}

/// One listening entry. Unlike a provider-neutral MediaItem this snapshot survives file moves,
/// library rescans and online-playback logouts; it is intentionally separate from "liked" or stats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningEntry {
    pub id: i64, pub item_id: String, pub title: String, pub subtitle: String, pub album: Option<String>,
    pub cover_url: Option<String>, pub source: String, pub kind: String, pub duration_ms: u64,
    pub position_ms: u64, pub played_at: i64, pub counted: bool,
}

/// Result of registering explicitly opened files in the local library.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OpenedMedia { pub tracks: Vec<Track>, pub videos: Vec<VideoItem> }

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub audio_added: u32,
    pub video_added: u32,
    pub removed: u32,
    pub skipped: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumSummary { pub name: String, pub artist: String, pub cover: Option<String>, pub year: Option<u32>, pub track_count: u32, pub duration_ms: u64 }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistSummary { pub name: String, pub track_count: u32, pub album_count: u32, pub cover: Option<String> }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist { pub id: String, pub name: String, pub description: String, pub cover: Option<String>, pub created_at: i64, pub updated_at: i64, pub track_count: u32 }

/// SQLite-backed music + video library.
pub struct Library {
    conn: Mutex<Connection>,
}

impl Library {
    /// Open (or create) a library database at path.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, WPlayerError> {
        if let Some(parent) = path.as_ref().parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).map_err(|e| WPlayerError::Provider(format!("sqlite: {e}")))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self, WPlayerError> {
        let conn = Connection::open_in_memory().map_err(|e| WPlayerError::Provider(format!("sqlite: {e}")))?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, WPlayerError> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS tracks (
               id TEXT PRIMARY KEY, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL,
               album_artist TEXT NOT NULL, genre TEXT NOT NULL, year INTEGER, track_no INTEGER,
               duration_ms INTEGER NOT NULL, format TEXT NOT NULL, sample_rate INTEGER NOT NULL,
               bitrate INTEGER NOT NULL, bit_depth INTEGER NOT NULL, file_path TEXT NOT NULL UNIQUE,
               file_size INTEGER NOT NULL, cover TEXT, added_at INTEGER NOT NULL,
               play_count INTEGER NOT NULL DEFAULT 0, last_played_at INTEGER);
             CREATE TABLE IF NOT EXISTS videos (
               id TEXT PRIMARY KEY, title TEXT NOT NULL, file_path TEXT NOT NULL UNIQUE,
               file_size INTEGER NOT NULL, duration_ms INTEGER NOT NULL DEFAULT 0, format TEXT NOT NULL,
               added_at INTEGER NOT NULL, play_count INTEGER NOT NULL DEFAULT 0, last_played_at INTEGER);
             CREATE TABLE IF NOT EXISTS playlists (
               id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL DEFAULT '',
               cover TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS playlist_items (
               playlist_id TEXT NOT NULL, position INTEGER NOT NULL, track_id TEXT NOT NULL,
               title TEXT NOT NULL, item_json TEXT NOT NULL, added_at INTEGER NOT NULL,
               PRIMARY KEY (playlist_id, position));
             CREATE TABLE IF NOT EXISTS play_history (
               id INTEGER PRIMARY KEY AUTOINCREMENT, item_id TEXT NOT NULL, title TEXT NOT NULL,
               subtitle TEXT NOT NULL DEFAULT '', album TEXT, cover_url TEXT, source TEXT NOT NULL DEFAULT 'local',
               kind TEXT NOT NULL DEFAULT 'audio', duration_ms INTEGER NOT NULL DEFAULT 0, position_ms INTEGER NOT NULL DEFAULT 0,
               played_at INTEGER NOT NULL, counted INTEGER NOT NULL DEFAULT 1);
             CREATE INDEX IF NOT EXISTS idx_tracks_title ON tracks(title);
             CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(album);
             CREATE INDEX IF NOT EXISTS idx_play_history_time ON play_history(played_at DESC, id DESC);").map_err(sql_err)?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    /// Recursively scan folders. Idempotent for unchanged files; removes deleted files.
    pub fn scan_folders(&self, folders: &[String]) -> Result<ScanReport, WPlayerError> {
        let mut report = ScanReport::default();
        let mut audio_files: Vec<PathBuf> = Vec::new();
        let mut video_files: Vec<PathBuf> = Vec::new();
        for folder in folders {
            collect_files(Path::new(folder), &mut audio_files, &mut video_files);
        }
        for path in audio_files {
            let key = path.to_string_lossy().to_string();
            let Ok(meta) = fs::metadata(&path) else { continue };
            if self.audio_unchanged(&key, meta.len())? { report.skipped += 1; continue; }
            match self.insert_audio_file(&path, meta.len() as u64) {
                Ok(()) => report.audio_added += 1,
                Err(_) => report.skipped += 1,
            }
        }
        for path in video_files {
            let key = path.to_string_lossy().to_string();
            let Ok(meta) = fs::metadata(&path) else { continue };
            if self.video_exists(&key)? { report.skipped += 1; continue; }
            self.upsert_video(&path, meta.len() as u64, 0)?;
            report.video_added += 1;
        }
        let conn = self.conn.lock().unwrap();
        let mut gone: Vec<String> = Vec::new();
        {
            let mut stmt = conn.prepare("SELECT file_path FROM tracks").map_err(sql_err)?;
            let paths = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(sql_err)?;
            for p in paths.flatten() { if !Path::new(&p).exists() { gone.push(p); } }
        }
        for p in &gone { conn.execute("DELETE FROM tracks WHERE file_path=?1", params![p]).map_err(sql_err)?; report.removed += 1; }
        let mut gone_v: Vec<String> = Vec::new();
        {
            let mut stmt = conn.prepare("SELECT file_path FROM videos").map_err(sql_err)?;
            let paths = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(sql_err)?;
            for p in paths.flatten() { if !Path::new(&p).exists() { gone_v.push(p); } }
        }
        for p in &gone_v { conn.execute("DELETE FROM videos WHERE file_path=?1", params![p]).map_err(sql_err)?; report.removed += 1; }
        Ok(report)
    }

    /// Register explicitly opened media files (OS file association / Open With) in the library without rescanning folders.
    /// Existing records keep their id and counters; metadata is refreshed only when the file size changed.
    pub fn import_media_files(&self, paths: &[String]) -> Result<OpenedMedia, WPlayerError> {
        let mut tracks: Vec<Track> = Vec::new();
        let mut videos: Vec<VideoItem> = Vec::new();
        for raw in paths {
            let path = Path::new(raw);
            let Ok(meta) = fs::metadata(path) else { continue; };
            if !meta.is_file() { continue; }
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let key = path.to_string_lossy().to_string();
            if AUDIO_EXTS.contains(&ext.as_str()) {
                let unchanged = self.audio_unchanged(&key, meta.len())?;
                if !unchanged { self.insert_audio_file(path, meta.len() as u64)?; }
                if let Some(t) = self.track_by_path(&key)? { tracks.push(t); }
            } else if VIDEO_EXTS.contains(&ext.as_str()) {
                if !self.video_exists(&key)? { self.upsert_video(path, meta.len() as u64, 0)?; }
                if let Some(v) = self.video_by_path(&key)? { videos.push(v); }
            }
        }
        Ok(OpenedMedia { tracks, videos })
    }

    fn track_by_path(&self, path: &str) -> Result<Option<Track>, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT id,title,artist,album,album_artist,genre,year,track_no,duration_ms,format,sample_rate,bitrate,bit_depth,file_path,file_size,cover,added_at,play_count,last_played_at FROM tracks WHERE file_path=?1", params![path], row_to_track).optional().map_err(sql_err)
    }

    fn video_by_path(&self, path: &str) -> Result<Option<VideoItem>, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT id,title,file_path,file_size,duration_ms,format,added_at,play_count,last_played_at FROM videos WHERE file_path=?1", params![path], row_to_video).optional().map_err(sql_err)
    }

    fn audio_unchanged(&self, path: &str, size: u64) -> Result<bool, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        let existing: Option<i64> = conn
            .query_row("SELECT file_size FROM tracks WHERE file_path=?1", params![path], |r| r.get(0))
            .optional().map_err(sql_err)?;
        Ok(existing.map(|s| s as u64 == size).unwrap_or(false))
    }

    fn video_exists(&self, path: &str) -> Result<bool, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        let existing: Option<i64> = conn
            .query_row("SELECT 1 FROM videos WHERE file_path=?1", params![path], |r| r.get(0))
            .optional().map_err(sql_err)?;
        Ok(existing.is_some())
    }

    fn insert_audio_file(&self, path: &Path, size: u64) -> Result<(), WPlayerError> {
        let track = read_track(path, size)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO tracks (id,title,artist,album,album_artist,genre,year,track_no,duration_ms,format,sample_rate,bitrate,bit_depth,file_path,file_size,cover,added_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)
             ON CONFLICT(file_path) DO UPDATE SET id=excluded.id,title=excluded.title,artist=excluded.artist,album=excluded.album,album_artist=excluded.album_artist,genre=excluded.genre,year=excluded.year,track_no=excluded.track_no,duration_ms=excluded.duration_ms,format=excluded.format,sample_rate=excluded.sample_rate,bitrate=excluded.bitrate,bit_depth=excluded.bit_depth,file_size=excluded.file_size,cover=excluded.cover",
            params![track.id, track.title, track.artist, track.album, track.album_artist, track.genre, track.year, track.track_no, track.duration_ms as i64, track.format, track.sample_rate, track.bitrate, track.bit_depth, track.file_path, track.file_size as i64, track.cover, track.added_at],
        ).map_err(sql_err)?;
        Ok(())
    }

    fn upsert_video(&self, path: &Path, size: u64, duration_ms: u64) -> Result<(), WPlayerError> {
        let key = path.to_string_lossy().to_string();
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| key.clone());
        let title = prettify_name(&stem);
        let format = extension_upper(path);
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO videos (id,title,file_path,file_size,duration_ms,format,added_at) VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(file_path) DO UPDATE SET file_size=excluded.file_size,duration_ms=excluded.duration_ms",
            params![format!("local:{}", stable_id(&key)), title, key, size as i64, duration_ms as i64, format, now_ms()],
        ).map_err(sql_err)?;
        Ok(())
    }

    /// All audio tracks ordered by artist, album, track number, title.
    pub fn tracks(&self) -> Result<Vec<Track>, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id,title,artist,album,album_artist,genre,year,track_no,duration_ms,format,sample_rate,bitrate,bit_depth,file_path,file_size,cover,added_at,play_count,last_played_at FROM tracks ORDER BY artist COLLATE NOCASE, album COLLATE NOCASE, track_no, title COLLATE NOCASE").map_err(sql_err)?;
        let rows = stmt.query_map([], row_to_track).map_err(sql_err)?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn track(&self, id: &str) -> Result<Option<Track>, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT id,title,artist,album,album_artist,genre,year,track_no,duration_ms,format,sample_rate,bitrate,bit_depth,file_path,file_size,cover,added_at,play_count,last_played_at FROM tracks WHERE id=?1", params![id], row_to_track).optional().map_err(sql_err)
    }

    /// Search tracks by title, artist or album (case-insensitive substring).
    pub fn search(&self, query: &str) -> Result<Vec<Track>, WPlayerError> {
        let q = query.trim().to_lowercase();
        let all = self.tracks()?;
        if q.is_empty() { return Ok(all); }
        Ok(all.into_iter().filter(|t| {
            t.title.to_lowercase().contains(&q) || t.artist.to_lowercase().contains(&q) || t.album.to_lowercase().contains(&q)
        }).collect())
    }

    pub fn albums(&self) -> Result<Vec<AlbumSummary>, WPlayerError> {
        let tracks = self.tracks()?;
        let mut map: BTreeMap<String, AlbumSummary> = Default::default();
        for t in tracks {
            let name = if t.album.is_empty() { "未知专辑".to_string() } else { t.album.clone() };
            let key = format!("{}\u{1f}{}", t.artist, name);
            let e = map.entry(key).or_insert_with(|| AlbumSummary {
                name, artist: t.artist.clone(), cover: t.cover.clone(), year: t.year, track_count: 0, duration_ms: 0,
            });
            e.track_count += 1; e.duration_ms += t.duration_ms;
            if e.cover.is_none() { e.cover = t.cover.clone(); }
        }
        let mut v: Vec<_> = map.into_values().collect(); v.sort_by(|a, b| a.name.cmp(&b.name)); Ok(v)
    }

    pub fn artists(&self) -> Result<Vec<ArtistSummary>, WPlayerError> {
        let tracks = self.tracks()?;
        let mut map: BTreeMap<String, ArtistSummary> = Default::default();
        for t in tracks {
            let e = map.entry(t.artist.clone()).or_insert_with(|| ArtistSummary { name: t.artist.clone(), track_count: 0, album_count: 0, cover: t.cover.clone() });
            e.track_count += 1; if e.cover.is_none() { e.cover = t.cover.clone(); }
        }
        let mut v: Vec<_> = map.into_values().collect(); v.sort_by(|a,b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        let conn = self.conn.lock().unwrap();
        for a in v.iter_mut() {
            let n: i64 = conn.query_row("SELECT COUNT(DISTINCT album) FROM tracks WHERE artist=?1", params![a.name], |r| r.get(0)).unwrap_or(0);
            a.album_count = n as u32;
        }
        Ok(v)
    }

    pub fn videos(&self) -> Result<Vec<VideoItem>, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id,title,file_path,file_size,duration_ms,format,added_at,play_count,last_played_at FROM videos ORDER BY added_at DESC, title").map_err(sql_err)?;
        let rows = stmt.query_map([], row_to_video).map_err(sql_err)?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn mark_track_played(&self, id: &str) -> Result<(), WPlayerError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE tracks SET play_count=play_count+1, last_played_at=?1 WHERE id=?2", params![now_ms(), id]).map_err(sql_err)?;
        Ok(())
    }

    pub fn mark_video_played(&self, id: &str) -> Result<(), WPlayerError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE videos SET play_count=play_count+1, last_played_at=?1 WHERE id=?2", params![now_ms(), id]).map_err(sql_err)?;
        Ok(())
    }

    pub fn update_video_duration(&self, id: &str, duration_ms: u64) -> Result<(), WPlayerError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE videos SET duration_ms=?1 WHERE id=?2", params![duration_ms as i64, id]).map_err(sql_err)?;
        Ok(())
    }

    /// Append a listening event. When `counted` is true the matching local library item's play counter is incremented atomically with the journal insert.
    /// An entry with counted=false records a resume/checkpoint without claiming a completed or qualified play.
    pub fn record_listening(&self, item: &wplayer_core::MediaItem, position_ms: u64, played_at: i64, counted: bool) -> Result<i64, WPlayerError> {
        if item.id.trim().is_empty() { return Err(WPlayerError::InvalidInput("无效的媒体 ID".into())); }
        let source = match item.source { wplayer_core::Source::Local => "local", wplayer_core::Source::Netease => "netease", wplayer_core::Source::Bilibili => "bilibili" };
        let kind = match item.kind { wplayer_core::MediaKind::Audio => "audio", wplayer_core::MediaKind::Video => "video" };
        let at = played_at.max(1);
        // Embedded covers are already base64 data URIs in the local library (hundreds of KB each).
        // A history list needs only a thumbnail reference, not a second copy of every cover.
        let cover: Option<&str> = item.cover_url.as_deref().filter(|u| u.starts_with("http://") || u.starts_with("https://") || u.starts_with("asset:") || u.starts_with("tauri://"));
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(sql_err)?;
        tx.execute("INSERT INTO play_history (item_id,title,subtitle,album,cover_url,source,kind,duration_ms,position_ms,played_at,counted) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)", params![item.id, item.title, item.subtitle, item.album, cover, source, kind, item.duration_ms as i64, position_ms.min(item.duration_ms.max(position_ms)) as i64, at, if counted { 1 } else { 0 }]).map_err(sql_err)?;
        let id = tx.last_insert_rowid();
        if counted {
            if item.kind == wplayer_core::MediaKind::Video {
                tx.execute("UPDATE videos SET play_count=play_count+1, last_played_at=?1 WHERE id=?2", params![at, item.id]).map_err(sql_err)?;
            } else if item.source == wplayer_core::Source::Local {
                tx.execute("UPDATE tracks SET play_count=play_count+1, last_played_at=?1 WHERE id=?2", params![at, item.id]).map_err(sql_err)?;
            }
        }
        tx.commit().map_err(sql_err)?;
        Ok(id)
    }

    /// Most recent listening entries first. limit is clamped to 1..=1000.
    pub fn listening_history(&self, limit: u32) -> Result<Vec<ListeningEntry>, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id,item_id,title,subtitle,album,cover_url,source,kind,duration_ms,position_ms,played_at,counted FROM play_history ORDER BY played_at DESC, id DESC LIMIT ?1").map_err(sql_err)?;
        let rows = stmt.query_map(params![limit.clamp(1, 1000)], |r| Ok(ListeningEntry {
            id: r.get(0)?, item_id: r.get(1)?, title: r.get(2)?, subtitle: r.get(3)?, album: r.get(4)?, cover_url: r.get(5)?, source: r.get(6)?, kind: r.get(7)?,
            duration_ms: r.get::<_, i64>(8)? as u64, position_ms: r.get::<_, i64>(9)? as u64, played_at: r.get(10)?, counted: r.get::<_, i64>(11)? != 0,
        })).map_err(sql_err)?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    /// Remove the entire listening journal only; library tracks, play counts and liked state are not changed.
    pub fn clear_listening_history(&self) -> Result<u32, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute("DELETE FROM play_history", []).map_err(sql_err)?;
        Ok(n as u32)
    }

    pub fn recent_tracks(&self, limit: u32) -> Result<Vec<Track>, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id,title,artist,album,album_artist,genre,year,track_no,duration_ms,format,sample_rate,bitrate,bit_depth,file_path,file_size,cover,added_at,play_count,last_played_at FROM tracks WHERE last_played_at IS NOT NULL ORDER BY last_played_at DESC LIMIT ?1").map_err(sql_err)?;
        let rows = stmt.query_map(params![limit], row_to_track).map_err(sql_err)?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn create_playlist(&self, id: &str, name: &str) -> Result<Playlist, WPlayerError> {
        let name = name.trim();
        if id.trim().is_empty() { return Err(WPlayerError::InvalidInput("无效的歌单 ID".into())); }
        if name.is_empty() { return Err(WPlayerError::InvalidInput("歌单名称不能为空".into())); }
        if name.chars().count() > 80 { return Err(WPlayerError::InvalidInput("歌单名称过长".into())); }
        let now = now_ms();
        let conn = self.conn.lock().unwrap();
        // Plain INSERT: a duplicate id must never replace an existing collection and erase its items.
        let inserted = conn.execute("INSERT INTO playlists (id,name,description,cover,created_at,updated_at) VALUES (?1,?2,'',NULL,?3,?4)", params![id, name, now, now]).map_err(sql_err)?;
        if inserted == 0 { return Err(WPlayerError::InvalidInput("歌单 ID 已存在".into())); }
        Ok(Playlist { id: id.to_string(), name: name.to_string(), description: String::new(), cover: None, created_at: now, updated_at: now, track_count: 0 })
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id,name,description,cover,created_at,updated_at, (SELECT COUNT(*) FROM playlist_items WHERE playlist_id=playlists.id) FROM playlists ORDER BY updated_at DESC").map_err(sql_err)?;
        let rows = stmt.query_map([], |r| {
            Ok(Playlist { id: r.get(0)?, name: r.get(1)?, description: r.get(2)?, cover: r.get(3)?, created_at: r.get(4)?, updated_at: r.get(5)?, track_count: r.get::<_, i64>(6)? as u32 })
        }).map_err(sql_err)?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn playlist_items(&self, playlist_id: &str) -> Result<Vec<PlayEntry>, WPlayerError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT track_id,title,item_json,added_at,position FROM playlist_items WHERE playlist_id=?1 ORDER BY position").map_err(sql_err)?;
        let rows = stmt.query_map(params![playlist_id], |r| {
            Ok(PlayEntry { track_id: r.get(0)?, title: r.get(1)?, item_json: r.get(2)?, added_at: r.get(3)?, position: r.get(4)? })
        }).map_err(sql_err)?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn add_playlist_item(&self, playlist_id: &str, track_id: &str, title: &str, item_json: &str) -> Result<(), WPlayerError> {
        if track_id.trim().is_empty() { return Err(WPlayerError::InvalidInput("无效的媒体 ID".into())); }
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(sql_err)?;
        // Validate the parent and append inside one transaction. A missing/deleted playlist must not
        // leave an orphan row that could attach to a later collection. Do not use OR REPLACE: it
        // silently overwrites an existing position on conflict and loses an item.
        let exists: i64 = tx.query_row("SELECT COUNT(*) FROM playlists WHERE id=?1", params![playlist_id], |r| r.get(0)).map_err(sql_err)?;
        if exists == 0 { return Err(WPlayerError::InvalidInput("歌单不存在或已被删除".into())); }
        let next: i64 = tx.query_row("SELECT COALESCE(MAX(position),-1)+1 FROM playlist_items WHERE playlist_id=?1", params![playlist_id], |r| r.get(0)).map_err(sql_err)?;
        let now = now_ms();
        tx.execute("INSERT INTO playlist_items (playlist_id,position,track_id,title,item_json,added_at) VALUES (?1,?2,?3,?4,?5,?6)", params![playlist_id, next, track_id, title, item_json, now]).map_err(sql_err)?;
        tx.execute("UPDATE playlists SET updated_at=?1 WHERE id=?2", params![now, playlist_id]).map_err(sql_err)?;
        tx.commit().map_err(sql_err)?;
        Ok(())
    }

    /// Remove one row from a playlist and compact the remaining positions. If the row no longer
    /// exists (for example a stale UI button), report it instead of claiming a successful delete.
    pub fn remove_playlist_item(&self, playlist_id: &str, position: i64) -> Result<(), WPlayerError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(sql_err)?;
        let deleted = tx.execute("DELETE FROM playlist_items WHERE playlist_id=?1 AND position=?2", params![playlist_id, position]).map_err(sql_err)?;
        if deleted == 0 { return Err(WPlayerError::InvalidInput("曲目已不在歌单中，请刷新后重试".into())); }
        let remaining: Vec<(String, String, String, i64)> = {
            let mut stmt = tx.prepare("SELECT track_id,title,item_json,added_at FROM playlist_items WHERE playlist_id=?1 ORDER BY position").map_err(sql_err)?;
            let rows = stmt.query_map(params![playlist_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(sql_err)?;
            rows.filter_map(Result::ok).collect()
        };
        tx.execute("DELETE FROM playlist_items WHERE playlist_id=?1", params![playlist_id]).map_err(sql_err)?;
        for (i, (track_id, title, item_json, added_at)) in remaining.into_iter().enumerate() {
            tx.execute("INSERT INTO playlist_items (playlist_id,position,track_id,title,item_json,added_at) VALUES (?1,?2,?3,?4,?5,?6)", params![playlist_id, i as i64, track_id, title, item_json, added_at]).map_err(sql_err)?;
        }
        tx.execute("UPDATE playlists SET updated_at=?1 WHERE id=?2", params![now_ms(), playlist_id]).map_err(sql_err)?;
        tx.commit().map_err(sql_err)?;
        Ok(())
    }
    /// Move one custom-playlist row, renumbering contiguous positions inside one SQLite transaction.
    pub fn reorder_playlist_item(&self, playlist_id: &str, from: i64, to: i64) -> Result<(), WPlayerError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(sql_err)?;
        let mut entries: Vec<(i64, String, String, String, i64)> = {
            let mut stmt = tx.prepare("SELECT position,track_id,title,item_json,added_at FROM playlist_items WHERE playlist_id=?1 ORDER BY position").map_err(sql_err)?;
            let rows = stmt.query_map(params![playlist_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).map_err(sql_err)?;
            rows.filter_map(Result::ok).collect()
        };
        if from == to { return Ok(()); }
        // A stale position must fail visibly rather than report a successful reorder with no change.
        let Some(index) = entries.iter().position(|e| e.0 == from) else { return Err(WPlayerError::InvalidInput("曲目已变动，请刷新歌单后重试".into())); };
        let Some(target) = entries.iter().position(|e| e.0 == to) else { return Err(WPlayerError::InvalidInput("目标位置已变动，请刷新歌单后重试".into())); };
        let moved = entries.remove(index);
        entries.insert(target, moved);
        tx.execute("DELETE FROM playlist_items WHERE playlist_id=?1", params![playlist_id]).map_err(sql_err)?;
        for (position, (_, track_id, title, item_json, added_at)) in entries.into_iter().enumerate() {
            tx.execute("INSERT INTO playlist_items (playlist_id,position,track_id,title,item_json,added_at) VALUES (?1,?2,?3,?4,?5,?6)", params![playlist_id, position as i64, track_id, title, item_json, added_at]).map_err(sql_err)?;
        }
        tx.execute("UPDATE playlists SET updated_at=?1 WHERE id=?2", params![now_ms(), playlist_id]).map_err(sql_err)?;
        tx.commit().map_err(sql_err)?;
        Ok(())
    }
    pub fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<(), WPlayerError> {
        let name = name.trim();
        if name.is_empty() { return Err(WPlayerError::InvalidInput("歌单名称不能为空".into())); }
        if name.chars().count() > 80 { return Err(WPlayerError::InvalidInput("歌单名称过长".into())); }
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute("UPDATE playlists SET name=?1, updated_at=?2 WHERE id=?3", params![name, now_ms(), playlist_id]).map_err(sql_err)?;
        if changed == 0 { return Err(WPlayerError::InvalidInput("歌单不存在或已被删除".into())); }
        Ok(())
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> Result<(), WPlayerError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(sql_err)?;
        // Delete parent and items atomically so a failure cannot leave an unopenable collection.
        tx.execute("DELETE FROM playlist_items WHERE playlist_id=?1", params![playlist_id]).map_err(sql_err)?;
        let removed = tx.execute("DELETE FROM playlists WHERE id=?1", params![playlist_id]).map_err(sql_err)?;
        if removed == 0 { return Err(WPlayerError::InvalidInput("歌单不存在或已被删除".into())); }
        tx.commit().map_err(sql_err)?;
        Ok(())
    }
}

fn sql_err(e: rusqlite::Error) -> WPlayerError { WPlayerError::Provider(format!("sqlite: {e}")) }

fn collect_files(dir: &Path, audio: &mut Vec<PathBuf>, video: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return; };
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else { continue; };
        if ft.is_dir() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') || name == "node_modules" { continue; }
            collect_files(&path, audio, video);
        } else if ft.is_file() {
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if AUDIO_EXTS.contains(&ext.as_str()) { audio.push(path); }
            else if VIDEO_EXTS.contains(&ext.as_str()) { video.push(path); }
        }
    }
}

fn extension_upper(path: &Path) -> String { path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| "UNKNOWN".into()) }

fn stable_id(s: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() { hash ^= *b as u64; hash = hash.wrapping_mul(0x100000001b3); }
    format!("{hash:016x}")
}

fn prettify_name(stem: &str) -> String {
    let s = stem.replace(['_', '.'], " ");
    let trimmed = s.trim();
    if trimmed.is_empty() { stem.to_string() } else { trimmed.chars().take(120).collect() }
}

fn image_mime(data: &[u8]) -> &'static str {
    if data.len() >= 3 && data[0] == 0xFF && data[1] == 0xD8 { "image/jpeg" }
    else if data.len() >= 8 && &data[0..8] == b"\x89PNG\r\n\x1a\n" { "image/png" }
    else if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" { "image/webp" }
    else if data.len() >= 2 && &data[0..2] == b"BM" { "image/bmp" }
    else { "image/jpeg" }
}

fn picture_to_data_uri(pic: &Picture) -> Option<String> {
    let data = pic.data();
    if data.is_empty() { return None; }
    let mime = image_mime(data);
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(data)))
}

fn pick_picture(tagged: &lofty::file::TaggedFile, path: &Path) -> Option<String> {
    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        if let Some(p) = tag.pictures().first() { if let Some(uri) = picture_to_data_uri(p) { return Some(uri); } }
    }
    for tag in tagged.tags() {
        if let Some(p) = tag.pictures().first() { if let Some(uri) = picture_to_data_uri(p) { return Some(uri); } }
    }
    if let Some(dir) = path.parent() {
        for name in ["cover.jpg", "cover.png", "folder.jpg", "folder.png", "front.jpg", "front.png", "album.jpg", "album.png"] {
            let p = dir.join(name);
            if let Ok(bytes) = fs::read(&p) {
                if bytes.len() < 3_000_000 {
                    return Some(format!("data:{};base64,{}", image_mime(&bytes), base64::engine::general_purpose::STANDARD.encode(bytes)));
                }
            }
        }
    }
    None
}

fn infer_from_stem(stem: &str) -> (Option<String>, String) {
    if let Some((a, t)) = stem.split_once(" - ") {
        if !a.trim().is_empty() && !t.trim().is_empty() { return (Some(a.trim().to_string()), prettify_name(t.trim())); }
    }
    (None, prettify_name(stem))
}

/// Read lyrics embedded in an audio file's existing tags without modifying the file.
///
/// Lofty maps ID3 `USLT` to `ItemKey::UnsyncLyrics`; Vorbis/FLAC/MP4 lyrics use `LYRICS` or
/// `UNSYNCEDLYRICS` (mapped to `ItemKey::Lyrics`). We inspect every tag, preferring the primary
/// tag and non-empty entries. Timed LRC text stays line-synced; text-only tags remain static.
/// No network, file writing or sidecar I/O happens here, and unknown/corrupt tags return None.
pub fn read_embedded_lyrics(path: &Path) -> Option<wplayer_core::Lyrics> {
    const MAX_TAG_TEXT: usize = 512 * 1024;
    let tagged = lofty::read_from_path(path).ok()?;
    let mut tags = Vec::with_capacity(tagged.tags().len());
    if let Some(primary) = tagged.primary_tag() { tags.push(primary); }
    for tag in tagged.tags() { if !tags.iter().any(|t| std::ptr::eq(*t, tag)) { tags.push(tag); } }
    for tag in tags {
        for key in [ItemKey::UnsyncLyrics, ItemKey::Lyrics] {
            for value in tag.get_strings(key) {
                if value.len() > MAX_TAG_TEXT { continue; }
                if let Some(lyrics) = wplayer_core::lyrics::parse_text(value, "embedded") { return Some(lyrics); }
            }
        }
    }
    None
}

/// Read tags and audio properties for one path, falling back to the file name.
pub fn read_track(path: &Path, size: u64) -> Result<Track, WPlayerError> {
    let key = path.to_string_lossy().to_string();
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| key.clone());
    let (inferred_artist, inferred_title) = infer_from_stem(&stem);
    let mut title = inferred_title;
    let mut artist = inferred_artist.unwrap_or_else(|| "未知歌手".into());
    let mut album = String::new();
    let mut album_artist = String::new();
    let mut genre = String::new();
    let mut year = None;
    let mut track_no = None;
    let mut duration_ms = 0u64;
    let mut sample_rate = 0u32;
    let mut bitrate = 0u32;
    let mut bit_depth = 0u32;
    let mut cover = None;
    if let Ok(tagged) = lofty::read_from_path(path) {
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            if let Some(v) = tag.get_string(ItemKey::TrackTitle) { title = v.trim().to_string(); }
            if let Some(v) = tag.get_string(ItemKey::TrackArtist) { artist = v.trim().to_string(); }
            if let Some(v) = tag.get_string(ItemKey::AlbumTitle) { album = v.trim().to_string(); }
            if let Some(v) = tag.get_string(ItemKey::AlbumArtist) { album_artist = v.trim().to_string(); }
            if let Some(v) = tag.get_string(ItemKey::Genre) { genre = v.trim().to_string(); }
            year = tag.get_string(ItemKey::Year).and_then(|v| v.get(..4)).and_then(|v| v.parse().ok());
            track_no = tag.get_string(ItemKey::TrackNumber).and_then(|v| v.split('/').next()).and_then(|v| v.trim().parse().ok());
        }
        let props = tagged.properties();
        duration_ms = props.duration().as_millis() as u64;
        sample_rate = props.sample_rate().unwrap_or(0);
        bitrate = props.audio_bitrate().unwrap_or(0);
        bit_depth = props.bit_depth().unwrap_or(0) as u32;
        cover = pick_picture(&tagged, path);
    }
    if cover.is_none() {
        // sibling cover fallback even when the audio file could not be parsed
        let empty_cover_tag = Probe::open(path).ok();
        if empty_cover_tag.is_none() {
            if let Some(dir) = path.parent() {
                for name in ["cover.jpg", "cover.png", "folder.jpg", "folder.png"] {
                    let p = dir.join(name);
                    if let Ok(bytes) = fs::read(&p) {
                        if bytes.len() < 3_000_000 {
                            cover = Some(format!("data:{};base64,{}", image_mime(&bytes), base64::engine::general_purpose::STANDARD.encode(bytes)));
                            break;
                        }
                    }
                }
            }
        }
    }
    Ok(Track {
        id: format!("local:{}", stable_id(&key)), title, artist, album, album_artist,
        genre, year, track_no, duration_ms, format: extension_upper(path), sample_rate, bitrate, bit_depth,
        file_path: key, file_size: size, cover, added_at: now_ms(), play_count: 0, last_played_at: None,
    })
}

fn row_to_track(r: &rusqlite::Row<'_>) -> rusqlite::Result<Track> {
    Ok(Track {
        id: r.get(0)?, title: r.get(1)?, artist: r.get(2)?, album: r.get(3)?, album_artist: r.get(4)?, genre: r.get(5)?,
        year: r.get(6)?, track_no: r.get(7)?, duration_ms: r.get::<_, i64>(8)? as u64, format: r.get(9)?,
        sample_rate: r.get(10)?, bitrate: r.get(11)?, bit_depth: r.get(12)?, file_path: r.get(13)?,
        file_size: r.get::<_, i64>(14)? as u64, cover: r.get(15)?, added_at: r.get(16)?,
        play_count: r.get(17)?, last_played_at: r.get(18)?,
    })
}

fn row_to_video(r: &rusqlite::Row<'_>) -> rusqlite::Result<VideoItem> {
    Ok(VideoItem {
        id: r.get(0)?, title: r.get(1)?, file_path: r.get(2)?, file_size: r.get::<_, i64>(3)? as u64,
        duration_ms: r.get::<_, i64>(4)? as u64, format: r.get(5)?, added_at: r.get(6)?,
        play_count: r.get(7)?, last_played_at: r.get(8)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            static TEST_DIR_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = TEST_DIR_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("wplayer-lib-test-{tag}-{}-{seq}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

    fn write_wav(path: &Path, seconds: f32, freq: f32) {
        let sr = 8000u32; let n = (sr as f32 * seconds) as u32;
        let mut buf: Vec<u8> = Vec::with_capacity(44 + (n * 2) as usize);
        let data_len = n * 2;
        buf.extend_from_slice(b"RIFF"); buf.extend_from_slice(&(36 + data_len).to_le_bytes()); buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16u32.to_le_bytes()); buf.extend_from_slice(&1u16.to_le_bytes()); buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&sr.to_le_bytes()); buf.extend_from_slice(&(sr * 2).to_le_bytes()); buf.extend_from_slice(&2u16.to_le_bytes()); buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data"); buf.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..n { let s = ((i as f32 / sr as f32 * freq * std::f32::consts::TAU).sin() * 8000.0) as i16; buf.extend_from_slice(&s.to_le_bytes()); }
        fs::write(path, buf).unwrap();
    }

    #[test]
    fn listening_history_records_qualified_plays_once_and_keeps_snapshots() {
        let td = TempDir::new("history");
        write_wav(&td.0.join("aurora.wav"), 0.3, 440.0);
        let lib = Library::open(td.0.join("lib.sqlite")).unwrap();
        lib.scan_folders(&[td.0.to_string_lossy().to_string()]).unwrap();
        let track = lib.tracks().unwrap().into_iter().next().unwrap();
        let item = wplayer_core::MediaItem { id: track.id.clone(), source: wplayer_core::Source::Local, kind: wplayer_core::MediaKind::Audio, title: track.title.clone(), subtitle: track.artist.clone(), artists: vec![], album: Some(track.album.clone()), cover_url: None, duration_ms: track.duration_ms, badges: vec![], native_id: Some(track.id.clone()), cid: None, web_url: None, local_path: Some(track.file_path.clone()) };
        let first = lib.record_listening(&item, 6000, 1_800_000_000_000, true).unwrap();
        let resumed = lib.record_listening(&item, 7000, 1_800_000_010_000, false).unwrap();
        let second = lib.record_listening(&item, 12000, 1_800_000_020_000, true).unwrap();
        assert!(second > resumed && resumed > first);
        let rows = lib.listening_history(100).unwrap();
        assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![second, resumed, first]);
        assert_eq!(rows.iter().map(|r| r.counted).collect::<Vec<_>>(), vec![true, false, true]);
        assert_eq!(rows[0].position_ms, 12000); assert_eq!(rows[1].position_ms, 7000);
        let after = lib.track(&track.id).unwrap().unwrap();
        assert_eq!(after.play_count, 2); assert_eq!(after.last_played_at, Some(1_800_000_020_000));
        // A history entry is a snapshot: library changes or rescans do not erase it, and clearing history does not erase play counts.
        fs::remove_file(&track.file_path).unwrap(); lib.scan_folders(&[td.0.to_string_lossy().to_string()]).unwrap();
        assert!(lib.tracks().unwrap().is_empty()); assert_eq!(lib.listening_history(2).unwrap().len(), 2);
        assert_eq!(lib.clear_listening_history().unwrap(), 3); assert!(lib.listening_history(100).unwrap().is_empty());
        assert_eq!(lib.clear_listening_history().unwrap(), 0);
        // Online audio/video is journaled but never changes local play counters.
        let remote = wplayer_core::MediaItem { id: "ne:123".into(), source: wplayer_core::Source::Netease, kind: wplayer_core::MediaKind::Audio, title: "两 难".into(), subtitle: "加木".into(), artists: vec![], album: Some("两 难".into()), cover_url: None, duration_ms: 170000, badges: vec![], native_id: Some("123".into()), cid: None, web_url: None, local_path: None };
        lib.record_listening(&remote, 10000, 1_800_000_100_000, true).unwrap();
        let one = lib.listening_history(100).unwrap(); assert_eq!(one.len(), 1); assert_eq!((one[0].item_id.as_str(), one[0].source.as_str(), one[0].subtitle.as_str()), ("ne:123", "netease", "加木"));
    }

    #[test]
    fn import_media_files_registers_opened_files_without_rescan() {
        let td = TempDir::new("import-files");
        let video = td.0.join("Opened Sample.MKV"); fs::write(&video, b"not-a-real-mkv").unwrap();
        let track = td.0.join("opened-song.wav"); write_wav(&track, 0.4, 440.0);
        let ignored = td.0.join("readme.txt"); fs::write(&ignored, b"x").unwrap();
        let lib = Library::open_in_memory().unwrap();
        let paths = vec![video.to_string_lossy().to_string(), track.to_string_lossy().to_string(), ignored.to_string_lossy().to_string(), td.0.join("missing.mp4").to_string_lossy().to_string()];
        let opened = lib.import_media_files(&paths).unwrap();
        assert_eq!(opened.videos.len(), 1); assert_eq!(opened.videos[0].format, "MKV");
        assert_eq!(opened.tracks.len(), 1);
        assert_eq!(lib.videos().unwrap().len(), 1); assert_eq!(lib.tracks().unwrap().len(), 1);
        // Re-import is idempotent and returns the same rows (same ids/counters).
        let again = lib.import_media_files(&paths[..2]).unwrap();
        assert_eq!(again.videos[0].id, opened.videos[0].id); assert_eq!(again.tracks[0].id, opened.tracks[0].id);
        assert_eq!(lib.videos().unwrap().len(), 1);
    }
    #[test]
    fn scan_search_and_rescan_are_idempotent() {
        let td = TempDir::new("scan");
        write_wav(&td.0.join("周杰伦 - 晴天.wav"), 1.0, 440.0);
        write_wav(&td.0.join("another_track.wav"), 0.5, 660.0);
        fs::write(td.0.join("clip.mp4"), b"not-a-real-mp4").unwrap();
        let lib = Library::open(td.0.join("lib.sqlite")).unwrap();
        let report = lib.scan_folders(&[td.0.to_string_lossy().to_string()]).unwrap();
        assert_eq!(report.audio_added, 2);
        assert_eq!(report.video_added, 1);
        let tracks = lib.tracks().unwrap();
        assert_eq!(tracks.len(), 2);
        let sunny = tracks.iter().find(|t| t.title == "晴天").unwrap();
        assert_eq!(sunny.artist, "周杰伦");
        assert!(sunny.duration_ms >= 990 && sunny.duration_ms <= 1010, "duration {}", sunny.duration_ms);
        assert!(lib.search("周杰伦").unwrap().iter().any(|t| t.title == "晴天"));
        let second = lib.scan_folders(&[td.0.to_string_lossy().to_string()]).unwrap();
        assert_eq!(second.audio_added, 0);
        assert_eq!(second.skipped, 3);
        assert_eq!(lib.videos().unwrap().len(), 1);
        fs::remove_file(td.0.join("another_track.wav")).unwrap();
        let third = lib.scan_folders(&[td.0.to_string_lossy().to_string()]).unwrap();
        assert_eq!(third.removed, 1);
        assert_eq!(lib.tracks().unwrap().len(), 1);
    }

    #[test]
    fn playlists_persist_online_and_local_items() {
        let lib = Library::open_in_memory().unwrap();
        lib.create_playlist("p1", "我的最爱").unwrap();
        lib.add_playlist_item("p1", "ne:123", "晴天", "{\"id\":\"ne:123\"}").unwrap();
        lib.add_playlist_item("p1", "local:abc", "晴天 (live)", "{\"id\":\"local:abc\"}").unwrap();
        let lists = lib.playlists().unwrap();
        assert_eq!(lists.len(), 1); assert_eq!(lists[0].track_count, 2);
        let items = lib.playlist_items("p1").unwrap();
        assert_eq!(items[0].track_id, "ne:123"); assert_eq!(items[1].title, "晴天 (live)");
    }
    #[test]
    fn reorders_and_renames_custom_playlist_with_stable_rows() {
        let lib = Library::open_in_memory().unwrap();
        lib.create_playlist("p1", "旧名称").unwrap();
        for i in 0..4 { lib.add_playlist_item("p1", &format!("id:{i}"), &format!("Song {i}"), "{}").unwrap(); }
        lib.remove_playlist_item("p1", 1).unwrap();
        let rows = lib.playlist_items("p1").unwrap();
        let added: Vec<i64> = rows.iter().map(|r| r.added_at).collect();
        // Removal compacts positions so the next append cannot collide with a gap.
        assert_eq!(rows.iter().map(|r| r.position).collect::<Vec<_>>(), vec![0, 1, 2]);
        lib.reorder_playlist_item("p1", 0, 2).unwrap();
        let rows = lib.playlist_items("p1").unwrap();
        assert_eq!(rows.iter().map(|r| r.track_id.as_str()).collect::<Vec<_>>(), vec!["id:2", "id:3", "id:0"]);
        assert_eq!(rows.iter().map(|r| r.position).collect::<Vec<_>>(), vec![0, 1, 2]);
        // Row timestamps are preserved when renumbered and the deleted id:1 never returns.
        assert_eq!(added.len(), 3);
        assert!(rows.iter().all(|r| { let original: usize = r.track_id.strip_prefix("id:").unwrap().parse().unwrap(); let sample = if original == 0 { 0 } else { original - 1 }; r.added_at == added[sample] }));
        lib.reorder_playlist_item("p1", 2, 0).unwrap();
        assert_eq!(lib.playlist_items("p1").unwrap()[0].track_id, "id:0");
        assert!(lib.reorder_playlist_item("p1", 99, 0).is_err());
        assert!(lib.remove_playlist_item("p1", 99).is_err());
        lib.rename_playlist("p1", "新名称").unwrap();
        assert_eq!(lib.playlists().unwrap()[0].name, "新名称");
        assert!(lib.rename_playlist("p1", "   ").is_err());
    }

    #[test]
    fn playlist_edits_are_atomic_and_reject_stale_or_orphaned_mutations() {
        let lib = Library::open_in_memory().unwrap();
        assert!(lib.create_playlist("p1", "  ").is_err());
        assert!(lib.add_playlist_item("missing", "id:a", "A", "{}").is_err());
        let made = lib.create_playlist("p1", " 原歌单 ").unwrap();
        assert_eq!(made.name, "原歌单");
        assert!(lib.create_playlist("p1", "不应覆盖").is_err());
        assert_eq!(lib.playlists().unwrap()[0].name, "原歌单");
        for i in 0..3 { lib.add_playlist_item("p1", &format!("id:{i}"), &format!("Song {i}"), "{}").unwrap(); }
        assert!(lib.add_playlist_item("p1", "", "empty", "{}").is_err());
        let before = lib.playlist_items("p1").unwrap();
        assert_eq!(before.iter().map(|r| r.position).collect::<Vec<_>>(), vec![0, 1, 2]);
        // A stale position must not claim success or alter the list.
        assert!(lib.remove_playlist_item("p1", 9).is_err());
        assert!(lib.reorder_playlist_item("p1", 0, 9).is_err());
        assert_eq!(lib.playlist_items("p1").unwrap().iter().map(|r| r.track_id.clone()).collect::<Vec<_>>(), before.iter().map(|r| r.track_id.clone()).collect::<Vec<_>>());
        // Removing a middle row compacts positions and the next add uses exactly the first free slot.
        lib.remove_playlist_item("p1", 1).unwrap();
        let after = lib.playlist_items("p1").unwrap();
        assert_eq!(after.iter().map(|r| r.position).collect::<Vec<_>>(), vec![0, 1]);
        lib.add_playlist_item("p1", "id:3", "Song 3", "{}").unwrap();
        let appended = lib.playlist_items("p1").unwrap();
        assert_eq!(appended.iter().map(|r| r.track_id.as_str()).collect::<Vec<_>>(), vec!["id:0", "id:2", "id:3"]);
        assert_eq!(appended.iter().map(|r| r.position).collect::<Vec<_>>(), vec![0, 1, 2]);
        // Deleting removes both the collection and its rows. An old add/rename cannot resurrect them.
        lib.delete_playlist("p1").unwrap();
        assert!(lib.playlists().unwrap().is_empty() && lib.playlist_items("p1").unwrap().is_empty());
        assert!(lib.add_playlist_item("p1", "orphan", "Orphan", "{}").is_err());
        assert!(lib.rename_playlist("p1", "幽灵").is_err());
        assert!(lib.delete_playlist("p1").is_err());
        assert!(lib.playlists().unwrap().is_empty() && lib.playlist_items("p1").unwrap().is_empty());
    }

    #[test]
    fn reads_embedded_synced_and_plain_lyrics_without_sidecars_or_modification() {
        use lofty::config::WriteOptions;
        use lofty::tag::{Accessor, ItemValue, Tag, TagItem, TagType};
        let td = TempDir::new("embedded-lyrics");
        // Real MP3 container copied from the repo fixture, with only the copied file's ID3 modified.
        let mp3 = td.0.join("tagged.mp3");
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo-media/library/city-rain.mp3");
        fs::copy(&src, &mp3).unwrap();
        let mut tag = Tag::new(TagType::Id3v2);
        tag.set_title("Embedded Sync".into()); tag.set_artist("Tag Artist".into());
        assert!(tag.insert(TagItem::new(ItemKey::UnsyncLyrics, ItemValue::Text("[00:01.20]Embedded first\n[00:03.40]Embedded second".into()))));
        // Save only to the temporary copy and read back through Lofty to prove the fixture is a genuine USLT tag.
        let mut tagged = lofty::read_from_path(&mp3).unwrap(); tagged.insert_tag(tag); tagged.save_to_path(&mp3, WriteOptions::default()).unwrap();
        let reread = lofty::read_from_path(&mp3).unwrap(); let t = reread.primary_tag().unwrap();
        assert_eq!(t.get_string(ItemKey::UnsyncLyrics), Some("[00:01.20]Embedded first\n[00:03.40]Embedded second"));
        let before = fs::read(&mp3).unwrap();
        let timed = read_embedded_lyrics(&mp3).unwrap();
        assert!(timed.synced); assert_eq!(timed.provider.as_deref(), Some("embedded"));
        assert_eq!(timed.lines.iter().map(|l| (l.start_ms, l.text.as_str())).collect::<Vec<_>>(), vec![(1200, "Embedded first"), (3400, "Embedded second")]);
        assert_eq!(fs::read(&mp3).unwrap(), before, "reading lyrics must not alter the audio file");
        // A text-only USLT stays static; metadata headers are removed and a BOM is not displayed.
        let plain = td.0.join("plain.mp3"); fs::copy(&src, &plain).unwrap();
        let mut tag = Tag::new(TagType::Id3v2); tag.insert_text(ItemKey::UnsyncLyrics, "\u{feff}[ar:Artist]\n作词：某人\n\n第一句\n第二句".into());
        let mut tagged = lofty::read_from_path(&plain).unwrap(); tagged.insert_tag(tag); tagged.save_to_path(&plain, WriteOptions::default()).unwrap();
        let l = read_embedded_lyrics(&plain).unwrap(); assert!(!l.synced); assert_eq!(l.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["作词：某人", "第一句", "第二句"]);
        assert!(l.lines.iter().all(|l| l.start_ms == 0 && l.words.is_empty()));
        // FLAC Vorbis comments use LYRICS rather than ID3 USLT. Round-trip on a copy of the demo FLAC.
        let flac = td.0.join("tagged.flac");
        fs::copy(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo-media/library/aurora-overture.flac"), &flac).unwrap();
        let mut tag = Tag::new(TagType::VorbisComments); tag.insert_text(ItemKey::Lyrics, "[00:02.00]Vorbis timed line\n[00:05.50]Vorbis next".into());
        let mut tagged = lofty::read_from_path(&flac).unwrap(); tagged.insert_tag(tag); tagged.save_to_path(&flac, WriteOptions::default()).unwrap();
        let l = read_embedded_lyrics(&flac).unwrap(); assert!(l.synced); assert_eq!(l.lines.iter().map(|l| (l.start_ms, l.text.as_str())).collect::<Vec<_>>(), vec![(2000, "Vorbis timed line"), (5500, "Vorbis next")]);
        // An existing external sidecar must never be confused with the embedded tags by this reader.
        fs::write(td.0.join("plain.lrc"), "[00:00.10]sidecar only").unwrap();
        assert_eq!(read_embedded_lyrics(&plain).unwrap().lines[1].text, "第一句");
        // A file without any lyric tag (WAV) and a missing file return None without inventing lyrics.
        let wav = td.0.join("no-lyrics.wav"); write_wav(&wav, 0.3, 440.0); assert!(read_embedded_lyrics(&wav).is_none());
        assert!(read_embedded_lyrics(&td.0.join("missing.mp3")).is_none());
    }
}

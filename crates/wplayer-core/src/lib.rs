//! Shared, provider-neutral domain model for WPlayer.
//!
//! Every source (local library, NetEase Cloud Music, Bilibili) is normalised
//! into the same `MediaItem` so that one queue, one search surface and one
//! now-playing stage can host audio and video from any of them.

use serde::{Deserialize, Serialize};

pub mod lyrics;
pub use lyrics::{LyricLine, LyricWord, Lyrics};

/// Where a media item comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Local,
    Netease,
    Bilibili,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Local => "本地",
            Source::Netease => "网易云",
            Source::Bilibili => "哔哩哔哩",
        }
    }
}

/// Audio-only or audio+video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Audio,
    Video,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artist {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl Artist {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), id: None }
    }
}

/// A provider-neutral media card or playable item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    /// Globally unique id, e.g. `ne:186016`, `bili:BV1xx`, `local:<hash>`.
    pub id: String,
    pub source: Source,
    pub kind: MediaKind,
    pub title: String,
    /// Secondary display line: artists joined by " / ", or uploader name.
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub artists: Vec<Artist>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// Cover / thumbnail URL (HTTP(S) or data: URI).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    /// Duration in milliseconds. Zero means unknown.
    #[serde(default)]
    pub duration_ms: u64,
    /// Short badges such as `FLAC`, `Hi-Res`, `1080P`, `MV`.
    #[serde(default)]
    pub badges: Vec<String>,
    /// Provider-native identifier: NetEase song id, Bilibili bvid, local track id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_id: Option<String>,
    /// Bilibili selected page cid (videos only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cid: Option<i64>,
    /// Canonical web page for the item, when one exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_url: Option<String>,
    /// Local absolute path (local source only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
}

impl MediaItem {
    pub fn duration_text(&self) -> String {
        format_duration(self.duration_ms)
    }
}

/// Format milliseconds as `m:ss` or `h:mm:ss`.
pub fn format_duration(ms: u64) -> String {
    let total = ms / 1000;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A resolved, directly playable audio stream (short-lived signed URL).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedAudio {
    pub item: MediaItem,
    pub url: String,
    /// Headers required when fetching the URL.
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    pub quality: String,
    #[serde(default)]
    pub trial: bool,
    /// Whether the account/region cannot play the full track.
    #[serde(default)]
    pub restricted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Coarse playback state pushed to the UI.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AudioStatus {
    pub state: AudioState,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AudioState {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Stopped,
    Ended,
    Error,
}

/// Unified error type used by every workspace crate.
#[derive(Debug, thiserror::Error)]
pub enum WPlayerError {
    #[error("network error: {0}")]
    Network(String),
    #[error("provider error: {0}")]
    Provider(String),
    #[error("authentication required: {0}")]
    AuthRequired(String),
    #[error("content unavailable: {0}")]
    Unavailable(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, WPlayerError>;

//! Provider-neutral lyric structures shared by NetEase, Bilibili and local LRC.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricWord {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub start_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<u64>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub romanization: Option<String>,
    /// Word/character timings for karaoke rendering (NetEase YRC or estimated).
    #[serde(default)]
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    /// True when at least one line carries a timestamp.
    pub synced: bool,
    pub lines: Vec<LyricLine>,
    /// Raw provider payload for debugging / export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(default)]
    pub instrumental: bool,
}

impl Lyrics {
    pub fn plain(text: &str, provider: &str) -> Self {
        let lines = text
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(|l| LyricLine { text: l.to_string(), ..Default::default() })
            .collect::<Vec<_>>();
        Self { synced: false, lines, raw: None, provider: Some(provider.to_string()), instrumental: false }
    }

    /// Index of the active line at `position_ms` (or None before first line).
    pub fn active_index(&self, position_ms: u64) -> Option<usize> {
        if self.lines.is_empty() { return None; }
        let idx = self.lines.partition_point(|l| l.start_ms <= position_ms);
        idx.checked_sub(1)
    }
}

/// Parse a LRC timestamp tag like `[01:23.45]` into milliseconds.
pub fn parse_lrc_timestamp(tag: &str) -> Option<u64> {
    let tag = tag.trim().trim_start_matches('[').trim_end_matches(']');
    let (min, rest) = tag.split_once(':')?;
    let min: u64 = min.trim().parse().ok()?;
    let (sec, frac) = rest.split_once('.').or_else(|| rest.split_once(':')).unwrap_or((rest, "0"));
    let sec: u64 = sec.trim().parse().ok()?;
    let frac_digits: String = frac.chars().take_while(|c| c.is_ascii_digit()).collect();
    let mut ms: u64 = frac_digits.parse().ok()?;
    for _ in frac_digits.len()..3 { ms *= 10; }
    Some(min * 60_000 + sec * 1000 + ms)
}

/// Parse standard LRC text (`[mm:ss.xx]line`, multiple tags per line allowed).
pub fn parse_lrc(text: &str) -> Vec<(u64, String)> {
    let mut out: Vec<(u64, String)> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        let mut timestamps = Vec::new();
        let mut rest = line;
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else { break; };
            let tag = &rest[1..end];
            if tag.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                if let Some(ms) = parse_lrc_timestamp(tag) { timestamps.push(ms); }
            }
            rest = &rest[end + 1..];
        }
        let content = rest.trim();
        if content.is_empty() { continue; }
        for ts in timestamps { out.push((ts, content.to_string())); }
    }
    out.sort_by_key(|(t, _)| *t);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multiple_lrc_tags() {
        let v = parse_lrc("[00:12.34][00:20.00]Hello\n[01:02.5]World\n[ar:Someone]");
        assert_eq!(v, vec![(12340, "Hello".into()), (20000, "Hello".into()), (62500, "World".into())]);
    }

    #[test]
    fn finds_active_line() {
        let l = Lyrics { synced: true, lines: vec![
            LyricLine { start_ms: 1000, text: "a".into(), ..Default::default() },
            LyricLine { start_ms: 5000, text: "b".into(), ..Default::default() },
        ], ..Default::default() };
        assert_eq!(l.active_index(500), None);
        assert_eq!(l.active_index(1000), Some(0));
        assert_eq!(l.active_index(9999), Some(1));
    }
}

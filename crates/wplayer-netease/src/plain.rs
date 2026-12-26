//! Plain official-endpoint fallbacks for the NetEase client.
//!
//! The SDK transport (eapi/weapi) is frequently risk-controlled for anonymous callers,
//! which used to surface as empty charts, missing lyrics and unplayable songs. These
//! helpers talk to the public `music.163.com/api/*` endpoints directly so catalog,
//! lyrics and playback URLs keep working even when the encrypted transport is blocked.

use serde_json::Value;
use wplayer_core::{MediaItem, ResolvedAudio, Result, WPlayerError};

use super::transport;
use super::{net_err, parse_lyric_body, playlist_to_info, prov_err, song_to_item, NeteaseClient, PlaylistInfo, Quality};

impl NeteaseClient {
    pub(crate) async fn plain_json(&self, url: &str) -> Result<Value> {
        let resp = self
            .plain_http()
            .get(url)
            .header("User-Agent", transport::UA)
            .header("Referer", transport::BASE)
            .header("Cookie", self.plain_cookie())
            .send()
            .await
            .map_err(net_err)?;
        let text = resp.text().await.map_err(net_err)?;
        Ok(transport::parse_first_json(&text).unwrap_or(Value::Null))
    }

    /// Song details through the plain official endpoint.
    pub async fn song_detail_plain(&self, ids: &[i64]) -> Result<Vec<MediaItem>> {
        let joined = ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        let url = format!("https://music.163.com/api/song/detail/?id={}&ids=[{}]", ids.first().copied().unwrap_or(0), joined);
        let body = self.plain_json(&url).await?;
        Ok(body.get("songs").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(song_to_item).collect())
    }

    /// User playlists through the plain official endpoint.
    pub async fn user_playlists_plain(&self, uid: i64, limit: u32, offset: u32) -> Result<Vec<PlaylistInfo>> {
        let url = format!("https://music.163.com/api/user/playlist/?uid={uid}&offset={offset}&limit={limit}");
        let body = self.plain_json(&url).await?;
        Ok(body.get("playlist").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(playlist_to_info).collect())
    }

    /// Chart list through the plain official endpoint. `/toplist/detail` also carries each
    /// chart's update frequency and up to three leading track previews when the service supplies them.
    pub async fn toplist_plain(&self) -> Result<Vec<PlaylistInfo>> {
        let body = self.plain_json("https://music.163.com/api/toplist/detail").await?;
        let mut list = body.get("list").and_then(Value::as_array).cloned().unwrap_or_default();
        if list.is_empty() {
            // Keep the lighter endpoint as a fallback for deployments where detail is unavailable.
            let fallback = self.plain_json("https://music.163.com/api/toplist").await?;
            list = fallback.get("list").and_then(Value::as_array).cloned().unwrap_or_default();
        }
        if list.is_empty() { return Err(prov_err("榜单接口返回为空")); }
        Ok(list.iter().map(playlist_to_info).collect())
    }

    /// Recommended playlists through the plain official endpoint.
    pub async fn recommended_plain(&self) -> Result<Vec<PlaylistInfo>> {
        let body = self.plain_json("https://music.163.com/api/personalized/playlist?limit=12").await?;
        Ok(body.get("result").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(playlist_to_info).collect())
    }

    /// Hot search keywords through the plain official endpoint.
    pub async fn hot_search_plain(&self) -> Result<Vec<String>> {
        let body = self.plain_json("https://music.163.com/api/hotsearch/get").await?;
        let arr = body.get("result").and_then(|r| r.get("hots")).or_else(|| body.get("data")).and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(arr.iter().filter_map(|v| v.get("first").and_then(Value::as_str).or_else(|| v.get("searchWord").and_then(Value::as_str)).map(str::to_string)).collect())
    }

    /// Plain lyric endpoint: returns synced LRC + translation + romanisation without encryption.
    pub async fn lyric_plain(&self, id: i64) -> Result<wplayer_core::Lyrics> {
        let url = format!("https://music.163.com/api/song/lyric?id={id}&lv=1&kv=1&tv=-1&rv=1");
        let body = self.plain_json(&url).await?;
        Ok(parse_lyric_body(&body))
    }

    /// Similar tracks to a seed song, normalized through the existing song shape adapter.
    /// Return only rows actually supplied; never infer a complete result set from the requested limit.
    pub async fn similar_songs(&self, song_id: i64, limit: u32, offset: u32) -> Result<Vec<MediaItem>> {
        if song_id <= 0 { return Err(WPlayerError::InvalidInput("无效的歌曲 ID".into())); }
        let url = format!("https://music.163.com/api/v1/discovery/simiSong?songid={song_id}&m=0&limit={}&offset={}&timestamp={}", limit.clamp(1, 30), offset, super::now_ms());
        let body = self.plain_json(&url).await?;
        let code = body.get("code").and_then(Value::as_i64).unwrap_or(200);
        if code != 200 { return Err(prov_err(format!("相似歌曲暂时不可用（code={code}）"))); }
        let songs = body.get("songs").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(songs.iter().filter_map(song_to_item).collect())
    }

    /// Resolve a playable URL through the official outer redirect. Works anonymously for
    /// free tracks and for the logged-in account's entitled tracks; never returns the
    /// 404/403 placeholder as if it were audio.
    pub async fn song_url_plain(&self, id: i64, item: &MediaItem, quality: Quality) -> Result<ResolvedAudio> {
        let url = format!("https://music.163.com/song/media/outer/url?id={id}.mp3");
        let resp = self
            .plain_http()
            .get(&url)
            .header("User-Agent", transport::UA)
            .header("Referer", transport::BASE)
            .header("Cookie", self.plain_cookie())
            .send()
            .await
            .map_err(net_err)?;
        let status = resp.status();
        let final_url = resp.url().to_string();
        let content_type = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        if !status.is_success() || final_url.contains("404") || final_url.contains("403") || final_url.contains("/login") || content_type.starts_with("text/") {
            return Err(WPlayerError::Unavailable(format!("outer url unavailable ({status} {content_type})")));
        }
        let level = if final_url.contains("m7.") || final_url.contains("m8.") || final_url.contains("m10.") { quality.as_str() } else { "standard" };
        let label = if level == "standard" { "128kbps".to_string() } else { format!("{level} · 高码率") };
        Ok(ResolvedAudio { item: item.clone(), url: final_url, headers: vec![("User-Agent".into(), transport::UA.into()), ("Referer".into(), transport::BASE.into())], quality: format!("{label} · 官方直链"), trial: false, restricted: false, reason: None })
    }
}
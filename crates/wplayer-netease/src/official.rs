//! Official plain-endpoint implementations verified against kaoyan-helper's request flows.
//! Smart order: plain official API first (works with the stored MUSIC_U session), then eapi, then weapi.

use serde_json::Value;
use std::path::{Path, PathBuf};
use wplayer_core::{MediaItem, Result, WPlayerError};
use crate::{transport, Account, CloudSong, NeteaseClient, Quality};
use crate::{net_err, prov_err, song_to_item, upgrade_cover};

fn code_of(v: &Value) -> i64 { v.get("code").and_then(Value::as_i64).or_else(|| v.get("code").and_then(Value::as_str).and_then(|s| s.parse().ok())).unwrap_or(-1) }
fn msg_of(v: &Value) -> String { v.get("message").or_else(|| v.get("msg")).and_then(Value::as_str).unwrap_or("").to_string() }

impl NeteaseClient {
    pub(crate) async fn plain_post(&self, url: &str) -> Result<Value> {
        let resp = self.plain_http().post(url)
            .header("User-Agent", transport::UA).header("Referer", transport::BASE).header("Origin", transport::BASE)
            .header("Cookie", self.plain_cookie()).send().await.map_err(net_err)?;
        let text = resp.text().await.map_err(net_err)?;
        Ok(transport::parse_first_json(&text).unwrap_or(Value::Null))
    }
    pub(crate) fn has_session(&self) -> bool { self.plain_cookie().contains("MUSIC_U=") }

    pub async fn account_official(&self) -> Result<Account> {
        let body = self.plain_json(&format!("https://music.163.com/api/nuser/account/get?timestamp={}", super::now_ms())).await.unwrap_or(Value::Null);
        let profile = body.get("profile").filter(|p| p.is_object());
        if let Some(profile) = profile {
            return Ok(Account {
                uid: profile.get("userId").and_then(Value::as_i64).unwrap_or(0),
                nickname: profile.get("nickname").and_then(Value::as_str).unwrap_or("").to_string(),
                avatar_url: profile.get("avatarUrl").and_then(Value::as_str).unwrap_or("").to_string(),
                vip_type: body.get("account").and_then(|a| a.get("vipType")).and_then(Value::as_i64).unwrap_or(0) as i32,
            });
        }
        Err(WPlayerError::AuthRequired(if self.has_session() { "网易云登录状态已失效，请重新登录".into() } else { "not logged in".into() }))
    }

    pub async fn user_playlists_official(&self, uid: i64, limit: u32, offset: u32) -> Result<Vec<crate::PlaylistInfo>> {
        let url = format!("https://music.163.com/api/user/playlist/?uid={uid}&limit={limit}&offset={offset}&timestamp={}", super::now_ms());
        let body = self.plain_json(&url).await?;
        if code_of(&body) != 200 { return Err(prov_err(format!("获取歌单列表失败（code={} {}）", code_of(&body), msg_of(&body)))); }
        Ok(body.get("playlist").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(crate::playlist_to_info).collect())
    }

    async fn resolve_liked_playlist(&self, uid: i64) -> Result<crate::PlaylistInfo> {
        let list = self.user_playlists_official(uid, 100, 0).await?;
        let found = list.iter().find(|p| p.special_type == 5).or_else(|| list.iter().find(|p| p.name.contains("喜欢"))).or_else(|| list.first()).cloned();
        found.ok_or_else(|| prov_err("未找到「我喜欢的音乐」歌单，请确认已登录网易云音乐"))
    }

    async fn liked_playlist_tracks(&self, playlist_id: i64) -> Result<Vec<MediaItem>> {
        let body = self.plain_json(&format!("https://music.163.com/api/v6/playlist/detail?id={playlist_id}&n=1000&timestamp={}", super::now_ms())).await?;
        if code_of(&body) != 200 { return Err(prov_err(format!("获取歌单详情失败（code={} {}）", code_of(&body), msg_of(&body)))); }
        Ok(body.pointer("/playlist/tracks").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(song_to_item).collect())
    }

    /// 心动模式: official /playmode/intelligence/list with the user's liked playlist id, kaoyan-helper smart flow.
    pub async fn intelligence_list_official(&self, song_id: i64, playlist_id: i64) -> Result<Vec<MediaItem>> {
        if !self.has_session() { return Err(WPlayerError::AuthRequired("请先登录网易云音乐后再开启心动模式".into())); }
        let mut pid = playlist_id;
        if pid <= 0 {
            let acc = self.account_official().await?;
            pid = self.resolve_liked_playlist(acc.uid).await?.id;
        }
        let url = format!("https://music.163.com/api/playmode/intelligence/list?songId={song_id}&type=fromPlayOne&playlistId={pid}&startMusicId={song_id}&count=10&timestamp={}", super::now_ms());
        #[allow(unused_assignments)]
        let mut first_err: Option<String> = None;
        match self.plain_json(&url).await {
            Ok(body) => {
                let code = code_of(&body);
                if code == 200 {
                    let arr = body.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
                    let songs: Vec<MediaItem> = arr.iter().filter_map(|it| it.get("songInfo").and_then(song_to_item).or_else(|| song_to_item(it))).collect();
                    if !songs.is_empty() { return Ok(songs); }
                    first_err = Some("心动模式接口未返回歌曲".into());
                } else if code == 301 {
                    return Err(WPlayerError::AuthRequired("网易云登录状态已失效，请重新登录后再开启心动模式".into()));
                } else {
                    first_err = Some(format!("code={code} {}", msg_of(&body)));
                }
            }
            Err(e) => first_err = Some(e.to_string()),
        }
        // kaoyan-helper fallback: shuffle the liked playlist (up to 100 tracks).
        match self.liked_playlist_tracks(pid).await {
            Ok(mut tracks) if !tracks.is_empty() => {
                use rand::seq::SliceRandom;
                let mut rng = rand::thread_rng();
                tracks.shuffle(&mut rng);
                tracks.truncate(100);
                Ok(tracks)
            }
            Ok(_) => Err(prov_err(format!("心动模式暂时没有可用歌曲（{}）", first_err.unwrap_or_default()))),
            Err(e) => Err(prov_err(format!("心动模式获取失败（{}）；备用歌单也失败：{e}", first_err.unwrap_or_default()))),
        }
    }

    fn cloud_song_from_value(&self, s: &Value) -> Option<CloudSong> {
        let ss = s.get("simpleSong").filter(|v| v.is_object());
        let raw_id = s.get("songId").and_then(Value::as_i64).or_else(|| ss.and_then(|v| v.get("id")).and_then(Value::as_i64))?;
        let mut item = match ss.and_then(song_to_item) {
            Some(it) => it,
            None => {
                let album_obj = ss.and_then(|v| v.get("al")).or_else(|| ss.and_then(|v| v.get("album")));
                let title = ss.and_then(|v| v.get("name")).and_then(Value::as_str).or_else(|| s.get("songName").and_then(Value::as_str)).filter(|t| !t.is_empty()).unwrap_or("云盘歌曲").to_string();
                let artist = ss.and_then(|v| v.get("ar")).and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.get("name").and_then(Value::as_str)).collect::<Vec<_>>().join(" / ")).filter(|a| !a.is_empty()).or_else(|| s.get("artist").and_then(Value::as_str).map(str::to_string)).unwrap_or_else(|| "未知歌手".into());
                let album = album_obj.and_then(|a| a.get("name")).and_then(Value::as_str).or_else(|| s.get("album").and_then(Value::as_str)).map(str::to_string);
                let cover = album_obj.and_then(|a| a.get("picUrl")).and_then(Value::as_str).map(str::to_string).or_else(|| s.get("cover").and_then(Value::as_str).map(str::to_string)).and_then(|u| upgrade_cover(&u));
                let duration_ms = ss.and_then(|v| v.get("dt")).and_then(Value::as_u64).or_else(|| s.get("playTime").and_then(Value::as_u64)).unwrap_or(0);
                MediaItem { id: format!("ne:{raw_id}"), source: wplayer_core::Source::Netease, kind: wplayer_core::MediaKind::Audio, title, subtitle: artist.clone(), artists: vec![wplayer_core::Artist { name: artist, id: None }], album, cover_url: cover, duration_ms, badges: vec![], native_id: Some(raw_id.to_string()), cid: None, web_url: Some(format!("https://music.163.com/#/song?id={raw_id}")), local_path: None }
            }
        };
        item.badges.retain(|b| b != "云盘");
        item.badges.push("云盘".into());
        Some(CloudSong { item, song_id: raw_id, file_name: s.get("fileName").and_then(Value::as_str).unwrap_or("").to_string(), file_size: s.get("fileSize").and_then(Value::as_u64).unwrap_or(0), level: s.get("level").and_then(Value::as_str).unwrap_or("").to_string(), added_at: s.get("addTime").and_then(Value::as_i64).unwrap_or(0) })
    }

    /// Music cloud drive: official /api/v1/cloud/get, mapping each entry's simpleSong like kaoyan-helper.
    pub async fn cloud_drive_official(&self, limit: u32, offset: u32) -> Result<Vec<CloudSong>> {
        if !self.has_session() { return Err(WPlayerError::AuthRequired("请先登录网易云音乐后查看音乐云盘".into())); }
        let url = format!("https://music.163.com/api/v1/cloud/get?limit={limit}&offset={offset}&timestamp={}", super::now_ms());
        let body = self.plain_json(&url).await?;
        let code = code_of(&body);
        if code == 301 { return Err(WPlayerError::AuthRequired("网易云登录状态已失效，请重新登录后查看音乐云盘".into())); }
        if code != 200 { return Err(prov_err(format!("读取音乐云盘失败（code={code} {}）", msg_of(&body)))); }
        let arr = body.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(arr.iter().filter_map(|s| self.cloud_song_from_value(s)).collect())
    }

    pub async fn like_official(&self, id: i64, like: bool) -> Result<()> {
        if !self.has_session() { return Err(WPlayerError::AuthRequired("登录网易云音乐后才能喜欢或取消喜欢歌曲".into())); }
        let mut errors: Vec<String> = Vec::new();
        let plain = format!("https://music.163.com/api/song/like?trackId={id}&like={like}&timestamp={}", super::now_ms());
        match self.plain_json(&plain).await {
            Ok(body) => { let code = code_of(&body); if code == 200 { return Ok(()); } if code == 301 { return Err(WPlayerError::AuthRequired("网易云登录状态已失效，请重新登录".into())); } errors.push(format!("plain code={code} {}", msg_of(&body))); }
            Err(e) => errors.push(format!("plain: {e}")),
        }
        let data = serde_json::json!({"trackId": id, "like": like});
        for (name, body) in [("eapi", self.call_with("/song/like", data.clone(), "eapi").await), ("weapi", self.fallback("/song/like", data.clone(), false).await)] {
            match body { Ok(v) => { let code = code_of(&v); if code == 200 { return Ok(()); } errors.push(format!("{name} code={code} {}", msg_of(&v))); } Err(e) => errors.push(format!("{name}: {e}")) }
        }
        Err(WPlayerError::Provider(format!("喜欢歌曲失败（{}）；请稍后重试或重新登录网易云", errors.join(" | "))))
    }

    pub async fn likelist_official(&self, uid: i64) -> Result<Vec<i64>> {
        let mut user = uid;
        if user <= 0 { user = self.account_official().await?.uid; }
        let body = self.plain_json(&format!("https://music.163.com/api/song/like/get?uid={user}&timestamp={}", super::now_ms())).await?;
        let code = code_of(&body);
        if code == 301 && self.has_session() { return Err(WPlayerError::AuthRequired("网易云登录状态已失效，请重新登录".into())); }
        if code != 200 && body.get("ids").is_none() { return Err(prov_err(format!("读取喜欢列表失败（code={code} {}）", msg_of(&body)))); }
        let ids = body.get("ids").and_then(Value::as_array).cloned().unwrap_or_default();
        if !ids.is_empty() || code == 200 { return Ok(ids.iter().filter_map(Value::as_i64).collect()); }
        let q = ncm_api_rs::Query::new().param("uid", &user.to_string()).param("timestamp", &super::now_ms().to_string());
        let resp = self.client().likelist(&q).await.map_err(net_err)?;
        Ok(resp.body.get("ids").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_i64).collect())
    }

    pub async fn like_comment_official(&self, song_id: i64, comment_id: &str, like: bool) -> Result<()> {
        if !self.has_session() { return Err(WPlayerError::AuthRequired("登录网易云音乐后才能给评论点赞".into())); }
        let thread = format!("R_SO_4_{song_id}");
        let mut errors: Vec<String> = Vec::new();
        // 1) Plain official API first: verified to answer code=200 with the stored desktop session.
        let plain = format!("https://music.163.com/api/v1/comment/{}?threadId={thread}&commentId={comment_id}&timestamp={}", if like { "like" } else { "unlike" }, super::now_ms());
        match self.plain_post(&plain).await {
            Ok(body) => { let code = code_of(&body); if code == 200 { return Ok(()); } errors.push(format!("plain code={code} {}", msg_of(&body))); }
            Err(e) => errors.push(format!("plain: {e}")),
        }
        // 2) eapi (mobile client), then 3) weapi — same order as kaoyan-helper smartRequest.
        let path = if like { "/v1/comment/like" } else { "/v1/comment/unlike" };
        let data = serde_json::json!({"threadId": thread, "commentId": comment_id});
        for (name, body) in [("eapi", self.call_with(path, data.clone(), "eapi").await), ("weapi", self.fallback(path, data.clone(), false).await)] {
            match body { Ok(v) => { let code = code_of(&v); if code == 200 { return Ok(()); } errors.push(format!("{name} code={code} {}", msg_of(&v))); } Err(e) => errors.push(format!("{name}: {e}")) }
        }
        Err(WPlayerError::Provider(format!("评论点赞失败（{}）；如持续失败请重新登录网易云", errors.join(" | "))))
    }

    pub async fn liked_songs_official(&self, uid: i64) -> Result<Vec<MediaItem>> {
        let mut user = uid;
        if user <= 0 { user = self.account_official().await?.uid; }
        let body = self.plain_json(&format!("https://music.163.com/api/song/like/get?uid={user}&timestamp={}", super::now_ms())).await?;
        let code = code_of(&body);
        if code == 301 { return Err(WPlayerError::AuthRequired("网易云登录状态已失效，请重新登录".into())); }
        if code != 200 { return Err(prov_err(format!("读取喜欢列表失败（code={code} {}）", msg_of(&body)))); }
        let ids: Vec<i64> = body.get("ids").and_then(Value::as_array).cloned().unwrap_or_default().iter().filter_map(Value::as_i64).collect();
        if ids.is_empty() { return Ok(vec![]); }
        let mut out: Vec<MediaItem> = Vec::new();
        for chunk in ids.chunks(200) {
            let mut part = match self.song_detail_plain(chunk).await { Ok(v) => v, Err(_) => self.song_detail(chunk).await.unwrap_or_default() };
            out.append(&mut part);
        }
        Ok(out)
    }

    fn pick_url_from(body: &Value) -> Option<String> {
        let d = body.get("data")?;
        let first = d.get(0).or_else(|| d.as_object().map(|_| d));
        first.and_then(|x| x.get("url")).and_then(Value::as_str).filter(|u| !u.is_empty()).map(str::to_string)
    }

    /// Download one song. `dest` is a path without the audio extension: the actual codec is detected
    /// from the downloaded bytes, so a FLAC stream is never saved as a misleading `.mp3` file.
    pub async fn download_song_official(&self, id: i64, quality: Quality, dest: &std::path::Path) -> Result<String> {
        let q = quality.as_str();
        let mut url: Option<String> = None;
        let mut errors: Vec<String> = Vec::new();
        let dl = format!("https://music.163.com/api/song/enhance/download/url/v1?id={id}&level={q}&encodeType=mp3&timestamp={}", super::now_ms());
        match self.plain_json(&dl).await { Ok(v) => { url = Self::pick_url_from(&v); if url.is_none() { errors.push(format!("download/v1 code={} {}", code_of(&v), msg_of(&v))); } } Err(e) => errors.push(e.to_string()) }
        if url.is_none() {
            let pl = format!("https://music.163.com/api/song/enhance/player/url/v1?ids=[{id}]&level={q}&encodeType=mp3&timestamp={}", super::now_ms());
            match self.plain_json(&pl).await { Ok(v) => { url = Self::pick_url_from(&v); if url.is_none() { errors.push(format!("player/v1 code={} {}", code_of(&v), msg_of(&v))); } } Err(e) => errors.push(e.to_string()) }
        }
        if url.is_none() {
            match self.song_url(id, quality).await { Ok(a) => url = Some(a.url), Err(e) => errors.push(e.to_string()) }
        }
        let Some(url) = url else { return Err(WPlayerError::Unavailable(format!("无法获取下载链接（{}）", errors.join(" | ")))); };
        let resp = self.plain_http().get(&url).header("User-Agent", transport::UA).header("Referer", transport::BASE).header("Cookie", self.plain_cookie()).send().await.map_err(net_err)?;
        if !resp.status().is_success() { return Err(WPlayerError::Network(format!("下载失败 HTTP {}", resp.status()))); }
        let bytes = resp.bytes().await.map_err(net_err)?;
        if bytes.len() < 4096 { return Err(WPlayerError::Unavailable("下载内容为空或不可用（可能需要 VIP 或版权受限）".into())); }
        let ext = audio_extension_from_bytes(&bytes);
        // Download to an isolated staging directory first. The host decides how to commit it, so two
        // downloads with the same title never race on one `.part` file or overwrite each other's audio.
        // `dest` already lives inside the caller's unique per-operation folder; keep the file there
        // instead of flattening it into the staging root, or concurrent operations would collide and
        // the host would look in the wrong folder.
        if let Some(staging_root) = self.download_staging() {
            let tmp = staged_audio_path(dest, ext);
            if let Some(parent) = tmp.parent() { std::fs::create_dir_all(parent).map_err(|e| WPlayerError::Io(e))?; }
            std::fs::write(&tmp, &bytes).map_err(|e| WPlayerError::Io(e))?;
            return Ok(url);
        }
        // Direct SDK callers without a host-provided staging directory keep the safe sibling-temp path.
        let final_path = with_audio_extension(dest, ext);
        if let Some(parent) = final_path.parent() { let _ = std::fs::create_dir_all(parent); }
        let tmp = with_audio_extension(&final_path, "part");
        std::fs::write(&tmp, &bytes).map_err(|e| WPlayerError::Io(e))?;
        std::fs::rename(&tmp, &final_path).map_err(|e| WPlayerError::Io(e))?;
        Ok(url)
    }

    /// Latest comments (网易云「最新评论」). The public endpoint with `sortType=2` returns the
    /// ordinary comment stream newest-first. Keep server-pinned hot comments separate from the
    /// offset-paginated regular list: merging them into page 1 makes the list length diverge from
    /// the server page size and every following offset skips regular comments.
    pub async fn comments_sorted_official(&self, song_id: i64, limit: u32, offset: u32) -> Result<crate::CommentPage> {
        let url = format!("https://music.163.com/api/v1/resource/comments/R_SO_4_{song_id}?offset={offset}&limit={limit}&beforeTime=0&sortType=2&timestamp={}", super::now_ms());
        let body = self.plain_json(&url).await?;
        let code = code_of(&body);
        if code != 200 { return Err(prov_err(format!("读取最新评论失败（code={code} {}）", msg_of(&body)))); }
        Ok(super::parse_comment_page(&body))
    }
    /// Regular comments for the hot/all view. The same normalized parser is used with or without
    /// an account cookie; fields are optional because the public endpoint omits some SDK fields.
    pub async fn comments_new_official(&self, song_id: i64, limit: u32, offset: u32) -> Result<crate::CommentPage> {
        let url = format!("https://music.163.com/api/v1/resource/comments/R_SO_4_{song_id}?offset={offset}&limit={limit}&timestamp={}", super::now_ms());
        let body = self.plain_json(&url).await?;
        let code = code_of(&body);
        if code != 200 { return Err(prov_err(format!("读取评论失败（code={code} {}）", msg_of(&body)))); }
        Ok(super::parse_comment_page(&body))
    }

}

/// Append a suffix without treating dots inside the song title as an existing extension
/// (`Mr. Brightside` must stay `Mr. Brightside.flac`, not become `Mr.flac`).
pub fn with_audio_extension(stem: &Path, ext: &str) -> PathBuf {
    let mut name = stem.as_os_str().to_os_string();
    name.push("."); name.push(ext);
    PathBuf::from(name)
}

/// Final on-disk path for downloaded bytes. With a host-provided staging root, `dest` is already a
/// unique per-operation stem such as `<staging>/ne-123-.../audio`; the real container extension is
/// appended in place so the host can find exactly one completed file in its operation folder.
pub fn staged_audio_path(dest: &Path, ext: &str) -> PathBuf {
    with_audio_extension(dest, ext)
}

/// Detect the container from its magic bytes. NetEase may serve lossless FLAC even when an mp3
/// encoding was requested; naming the result after the real container keeps players and OS shells working.
pub fn audio_extension_from_bytes(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"fLaC") { "flac" }
    else if bytes.starts_with(b"OggS") { "ogg" }
    else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" { "wav" }
    else if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" { "m4a" }
    else { "mp3" }
}

#[cfg(test)]
mod official_tests {
    use super::*;
    #[test]
    fn appending_extension_preserves_dots_in_titles() {
        let stem = Path::new(r"C:\music\Mr. Brightside (Live) v2.0");
        let flac = with_audio_extension(stem, "flac");
        assert_eq!(flac.file_name().and_then(|n| n.to_str()), Some("Mr. Brightside (Live) v2.0.flac"));
        assert_eq!(flac.with_extension("lrc").file_name().and_then(|n| n.to_str()), Some("Mr. Brightside (Live) v2.0.lrc"));
        assert_eq!(with_audio_extension(&flac, "part").file_name().and_then(|n| n.to_str()), Some("Mr. Brightside (Live) v2.0.flac.part"));
    }
    #[test]
    fn staged_downloads_stay_inside_their_own_operation_folder() {
        let root = std::env::temp_dir().join(format!("wplayer-staged-path-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let a = root.join("ne-123-1000-1"); let b = root.join("ne-123-1000-2");
        std::fs::create_dir_all(&a).unwrap(); std::fs::create_dir_all(&b).unwrap();
        let first = staged_audio_path(&a.join("audio"), "flac");
        let second = staged_audio_path(&b.join("audio"), "mp3");
        assert_eq!(first, a.join("audio.flac"));
        assert_eq!(second, b.join("audio.mp3"));
        assert_ne!(first.parent(), second.parent());
        assert!(first.starts_with(&a) && second.starts_with(&b));
        std::fs::write(&first, b"first track").unwrap();
        std::fs::write(&second, b"second track").unwrap();
        assert_eq!(std::fs::read(&first).unwrap(), b"first track");
        assert_eq!(std::fs::read(&second).unwrap(), b"second track");
        // The staging root itself must stay free of flattened audio files.
        let root_entries: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().filter(|e| e.path().is_file()).collect();
        assert!(root_entries.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
    #[test]
    fn audio_extension_follows_actual_container_not_requested_suffix() {
        assert_eq!(audio_extension_from_bytes(b"fLaC\0\0\0"), "flac");
        assert_eq!(audio_extension_from_bytes(b"OggS\0\0\0"), "ogg");
        assert_eq!(audio_extension_from_bytes(b"RIFF\0\0\0\0WAVEfmt "), "wav");
        assert_eq!(audio_extension_from_bytes(b"\0\0\0\x20ftypM4A "), "m4a");
        assert_eq!(audio_extension_from_bytes(b"ID3\x04\0\0\0"), "mp3");
        assert_eq!(audio_extension_from_bytes(b"\xff\xfb\x90\x64"), "mp3");
        assert_eq!(audio_extension_from_bytes(b""), "mp3");
    }
    #[test]
    fn cloud_song_uses_simple_song_metadata() {
        let c = NeteaseClient::new(None);
        let v = serde_json::json!({"songId":123,"fileName":"song_ABC.mp3","fileSize":4096,"level":"exhigh","addTime":1700000000,"simpleSong":{"id":123,"name":"果实","ar":[{"name":"演唱者"}],"al":{"name":"专辑","picUrl":"http://p1.music.126.net/a.jpg"},"dt":215000}});
        let cs = c.cloud_song_from_value(&v).expect("cloud mapping");
        assert_eq!(cs.song_id, 123);
        assert_eq!(cs.item.title, "果实");
        assert_eq!(cs.item.subtitle, "演唱者");
        assert_eq!(cs.item.album.as_deref(), Some("专辑"));
        assert_eq!(cs.item.duration_ms, 215000);
        assert!(cs.item.cover_url.as_deref().unwrap_or("").starts_with("https://p1.music.126.net/a.jpg"));
        assert_eq!(cs.level, "exhigh");
        assert_eq!(cs.file_name, "song_ABC.mp3");
    }
    #[test]
    fn cloud_song_falls_back_to_file_name_when_simple_song_missing() {
        let c = NeteaseClient::new(None);
        let v = serde_json::json!({"songId":456,"fileName":"raw.mp3","playTime":32000});
        let cs = c.cloud_song_from_value(&v).expect("cloud mapping");
        assert_eq!(cs.item.title, "云盘歌曲");
        assert_eq!(cs.item.duration_ms, 32000);
        assert!(cs.item.badges.contains(&"云盘".to_string()));
    }
    #[test]
    fn pick_url_prefers_first_item() {
        let v = serde_json::json!({"data":[{"id":1,"url":"https://m7.music.126.net/x.mp3"}]});
        assert_eq!(NeteaseClient::pick_url_from(&v).as_deref(), Some("https://m7.music.126.net/x.mp3"));
        let empty = serde_json::json!({"data":[{"url":null}]});
        assert!(NeteaseClient::pick_url_from(&empty).is_none());
    }
}

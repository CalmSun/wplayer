//! Official plain-endpoint implementations verified against kaoyan-helper's request flows.
//! Smart order: plain official API first (works with the stored MUSIC_U session), then eapi, then weapi.

use serde_json::Value;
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

    /// Download one song to `dest`: kaoyan-helper flow (download url v1 -> player url v1 -> song_url).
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
        if let Some(parent) = dest.parent() { let _ = std::fs::create_dir_all(parent); }
        std::fs::write(dest, &bytes).map_err(|e| WPlayerError::Io(e))?;
        Ok(url)
    }

    /// Comments sorted by time (网易云「最新评论」): the plain endpoint accepts `beforeTime` (ms timestamp) for cursor pagination and returns newest-first comments when `sortType=2` is combined with a fresh `beforeTime` on the first page.
    pub async fn comments_sorted_official(&self, song_id: i64, limit: u32, offset: u32, before_time: Option<i64>) -> Result<crate::CommentPage> {
        let bt = before_time.unwrap_or(0);
        let url = format!("https://music.163.com/api/v1/resource/comments/R_SO_4_{song_id}?offset={offset}&limit={limit}&beforeTime={bt}&sortType=2&timestamp={}", super::now_ms());
        let body = self.plain_json(&url).await?;
        let code = code_of(&body);
        if code != 200 { return Err(prov_err(format!("读取最新评论失败（code={code} {}）", msg_of(&body)))); }
        let mut page = super::parse_comment_page(&body);
        // Merge hot comments into the regular list like kaoyan-helper sortType=2, de-duplicated and sorted by time descending.
        let mut all: Vec<crate::Comment> = Vec::new();
        for c in page.hot.drain(..).chain(page.comments.drain(..)) { if !all.iter().any(|x| x.id == c.id) { all.push(c); } }
        all.sort_by(|a, b| b.time_ms.cmp(&a.time_ms));
        page.total = page.total.max(all.len() as u32);
        page.comments = all;
        page.more = body.get("more").and_then(Value::as_bool).unwrap_or(false);
        Ok(page)
    }
    /// Latest comments for a song (网易云「最新评论」), plain official endpoint with cursor pagination.
    pub async fn comments_new_official(&self, song_id: i64, limit: u32, offset: u32) -> Result<crate::CommentPage> {
        let url = format!("https://music.163.com/api/v1/resource/comments/R_SO_4_{song_id}?offset={offset}&limit={limit}&timestamp={}", super::now_ms());
        let body = self.plain_json(&url).await?;
        let code = code_of(&body);
        if code != 200 { return Err(prov_err(format!("读取最新评论失败（code={code} {}）", msg_of(&body)))); }
        let arr = body.get("comments").and_then(Value::as_array).cloned().unwrap_or_default();
        let parse = |v: &Value| -> crate::Comment {
            let uid = v.pointer("/user/userId").and_then(Value::as_i64).map(|x| x.to_string()).unwrap_or_default();
            let be = v.get("beReplied").and_then(Value::as_array).and_then(|a| a.first());
            crate::Comment { id: v.get("commentId").and_then(Value::as_i64).map(|x| x.to_string()).unwrap_or_default(), user: v.pointer("/user/nickname").and_then(Value::as_str).unwrap_or("").to_string(), avatar: v.pointer("/user/avatarUrl").and_then(Value::as_str).unwrap_or("").to_string(), content: v.get("content").and_then(Value::as_str).unwrap_or("").to_string(), liked_count: v.get("likedCount").and_then(Value::as_u64).unwrap_or(0) as u32, time_ms: v.get("time").and_then(Value::as_i64).unwrap_or(0), replied_user: be.and_then(|b| b.pointer("/user/nickname")).and_then(Value::as_str).map(str::to_string), liked: v.get("liked").and_then(Value::as_bool).unwrap_or(false), replied_count: v.get("replyCount").and_then(Value::as_u64).unwrap_or(0) as u32, location: v.pointer("/ipLocation/location").and_then(Value::as_str).unwrap_or("").to_string(), be_replied: be.and_then(|b| b.get("beRepliedCommentId")).and_then(Value::as_i64).map(|x| x.to_string()).or_else(|| if uid.is_empty() { None } else { Some(uid) }) }
        };
        let comments: Vec<crate::Comment> = arr.iter().map(parse).collect();
        let hot: Vec<crate::Comment> = body.get("hotComments").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(parse).collect();
        let more = body.get("more").and_then(Value::as_bool).unwrap_or(false);
        let total = body.get("total").and_then(Value::as_u64).unwrap_or(0) as u32;
        Ok(crate::CommentPage { hot, comments, total, more, more_hot: false, cursor: String::new() })
    }

}

#[cfg(test)]
mod official_tests {
    use super::*;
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

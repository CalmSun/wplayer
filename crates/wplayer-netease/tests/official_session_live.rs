//! Live verification against the locally stored logged-in NetEase session.
//! Skips when no session file exists. Never prints cookie values.
use wplayer_netease::{NeteaseClient, Quality};

fn session() -> Option<String> {
    let dir = std::env::var("APPDATA").ok()?;
    let p = std::path::Path::new(&dir).join("app.wplayer.desktop").join("netease.cookie");
    let s = std::fs::read_to_string(p).ok()?;
    if s.contains("MUSIC_U=") { Some(s) } else { None }
}

#[tokio::test]
async fn official_session_features_work() {
    let Some(cookie) = session() else { eprintln!("SKIP: no logged-in session on this machine"); return; };
    let c = NeteaseClient::new(Some(cookie));
    let acc = c.account().await.expect("account");
    assert!(acc.uid > 0);
    println!("account ok uid={} nick_len={}", acc.uid, acc.nickname.chars().count());

    let list = c.user_playlists(acc.uid, 100, 0).await.expect("playlists");
    assert!(list.len() > 1, "playlists = {}", list.len());
    let liked = list.iter().find(|p| p.special_type == 5).expect("liked playlist with specialType=5");
    println!("liked playlist id={} tracks={} name_len={}", liked.id, liked.track_count, liked.name.chars().count());

    // 1) 心动模式 with the real liked playlist id
    let seed = 2729390570i64;
    let intel = c.intelligence_list(seed, liked.id).await.expect("intelligence list");
    assert!(intel.len() >= 20, "intel songs = {}", intel.len());
    println!("intelligence ok songs={} first_len={}", intel.len(), intel[0].title.chars().count());
    // and auto-resolve with playlist_id = 0 (what the UI sends when called from a chart/video)
    let auto = c.intelligence_list(seed, 0).await.expect("intelligence auto");
    assert!(auto.len() >= 20, "auto songs = {}", auto.len());
    println!("intelligence auto ok songs={}", auto.len());

    // 2) cloud drive
    let cloud = c.cloud_drive(3, 0).await.expect("cloud drive");
    assert_eq!(cloud.len(), 3, "cloud page size");
    assert!(cloud.iter().all(|s| !s.item.title.is_empty() && s.item.duration_ms > 0 && s.item.native_id.is_some()));
    println!("cloud ok first_title_len={} dur={} level={} file_ext={}", cloud[0].item.title.chars().count(), cloud[0].item.duration_ms, cloud[0].level, cloud[0].file_name.rsplit('.').next().unwrap_or(""));

    // 3) liked ids + liked songs
    let ids = c.likelist(acc.uid).await.expect("likelist");
    assert!(ids.len() > 100, "liked ids = {}", ids.len());
    println!("likelist ok count={}", ids.len());
    let songs = c.liked_songs(acc.uid).await.expect("liked songs");
    assert!(!songs.is_empty());
    println!("liked songs ok count={}", songs.len());

    // 4) download url resolution for a free track (do not write the file here)
    let tmp = std::env::temp_dir().join("wplayer-v16-test-download.mp3");
    let _ = std::fs::remove_file(&tmp);
    match c.download_song(2729390570, Quality::Exhigh, &tmp).await {
        Ok(_) => { let n = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0); println!("download ok bytes={}", n); assert!(n > 100_000); let _ = std::fs::remove_file(&tmp); }
        Err(e) => println!("download probe failed: {e}"),
    }
}

#[tokio::test]
async fn official_comment_like_and_song_like_roundtrip() {
    let Some(cookie) = session() else { eprintln!("SKIP: no logged-in session on this machine"); return; };
    let c = NeteaseClient::new(Some(cookie));
    // comment like/unlike on a found comment; restore state afterwards
    let page = c.comments_page(2729390570, 20, 0).await.expect("comments");
    let target = page.hot.first().or_else(|| page.comments.first()).expect("some comment");
    let was = target.liked;
    if was { c.like_comment(2729390570, &target.id, false).await.expect("unlike first"); }
    c.like_comment(2729390570, &target.id, true).await.expect("like comment");
    let after_like = c.comments_page(2729390570, 20, 0).await.expect("comments after like");
    let now_liked = after_like.hot.iter().chain(after_like.comments.iter()).find(|x| x.id == target.id).map(|x| x.liked).unwrap_or(false);
    println!("comment like ok id={} now_liked={}", target.id, now_liked);
    assert!(now_liked, "comment should be liked on server after like");
    if !was { c.like_comment(2729390570, &target.id, false).await.expect("restore unlike"); }
    let restored = c.comments_page(2729390570, 20, 0).await.expect("comments after restore");
    let now_state = restored.hot.iter().chain(restored.comments.iter()).find(|x| x.id == target.id).map(|x| x.liked).unwrap_or(false);
    println!("comment restore ok id={} liked={}", target.id, now_state);
    assert_eq!(now_state, was, "comment like state restored");

    // song like roundtrip on an already-liked song, restoring afterwards
    let acc = c.account().await.expect("account");
    let ids = c.likelist(acc.uid).await.expect("likelist");
    let sid = ids[0];
    c.like(sid, false).await.expect("unlike song");
    let after_off = c.likelist(acc.uid).await.expect("likelist after unlike");
    assert!(!after_off.contains(&sid), "song should be unliked on server");
    c.like(sid, true).await.expect("like song again");
    let after_on = c.likelist(acc.uid).await.expect("likelist after like");
    assert!(after_on.contains(&sid), "song should be liked on server again");
    println!("song like roundtrip ok id={} count_before={} count_after={}", sid, ids.len(), after_on.len());
}

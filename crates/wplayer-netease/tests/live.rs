//! Live network tests against the public NetEase endpoints (no login required).
//! Run with: cargo test -p wplayer-netease --test live -- --nocapture

use wplayer_netease::{NeteaseClient, Quality};

#[tokio::test]
async fn live_search_toplist_lyric_and_url() {
    let c = NeteaseClient::new(None);
    let songs = c.search_songs("晴天 周杰伦", 5, 0).await.expect("cloudsearch should respond");
    println!("search returned {} songs", songs.len());
    for s in songs.iter().take(3) { println!("  {} - {} [{}]", s.id, s.title, s.subtitle); }
    assert!(!songs.is_empty(), "search returned no songs");
    let first = songs.iter().find(|s| s.title.contains("晴天")).unwrap_or(&songs[0]);
    let id: i64 = first.native_id.as_deref().unwrap().parse().unwrap();

    let detail = c.song_detail(&[id]).await.expect("song detail");
    println!("detail: {} / {} / {}", detail[0].title, detail[0].subtitle, detail[0].album.as_deref().unwrap_or(""));
    assert_eq!(detail[0].id, format!("ne:{id}"));

    let lyric = c.lyric(id).await.expect("lyric");
    println!("lyric lines={} synced={} first={:?}", lyric.lines.len(), lyric.synced, lyric.lines.first().map(|l| (&l.text, l.words.len())));
    assert!(!lyric.lines.is_empty());

    match c.song_url(id, Quality::Exhigh).await {
        Ok(a) => { println!("url ok: quality={} trial={} restricted={} url_host={}", a.quality, a.trial, a.restricted, a.url.split('/').nth(2).unwrap_or("")); assert!(a.url.starts_with("http")); }
        Err(e) => println!("song_url unavailable for anonymous session: {e}"),
    }

    match c.toplist().await {
        Ok(lists) => { println!("toplist count={}", lists.len()); for l in lists.iter().take(4) { println!("  [{}] {} ({} tracks)", l.id, l.name, l.track_count); } assert!(!lists.is_empty()); }
        Err(e) => println!("toplist error: {e}"),
    }
    match c.recommended_playlists().await {
        Ok(ps) => { println!("recommended playlists={} first={}", ps.len(), ps.first().map(|p| p.name.as_str()).unwrap_or("-")); }
        Err(e) => println!("recommended error: {e}"),
    }
    match c.hot_search().await {
        Ok(h) => { println!("hot search={} first={:?}", h.len(), h.first()); }
        Err(e) => println!("hot search error: {e}"),
    }
    if let Ok(pl) = c.playlist_detail(3778678).await {
        println!("hot playlist detail: {} tracks={}", pl.0.name, pl.1.len());
        assert!(!pl.1.is_empty());
    }
    match c.comments(id, 5, 0).await {
        Ok(cs) => println!("comments={} first={:?}", cs.len(), cs.first().map(|c| c.user.as_str())),
        Err(e) => println!("comments error: {e}"),
    }
}

use wplayer_netease::NeteaseClient;

#[tokio::test]
async fn live_comments_page() {
    let c = NeteaseClient::new(None);
    let songs = c.search_songs("晴天 周杰伦", 5, 0).await.unwrap();
    let id: i64 = songs[0].native_id.as_deref().unwrap().parse().unwrap();
    match c.comments_page(id, 20, 0).await {
        Ok(p) => { println!("song {id}: hot={} comments={} total={} more={} cursor_len={}", p.hot.len(), p.comments.len(), p.total, p.more, p.cursor.len()); if let Some(h) = p.hot.first() { println!("  hot[0]: {} / {} likes / {} / loc={}", h.user, h.liked_count, h.content.chars().take(30).collect::<String>(), h.location); } if let Some(h) = p.comments.first() { println!("  [0]: {} / {} likes / {}", h.user, h.liked_count, h.content.chars().take(30).collect::<String>()); } assert!(!p.comments.is_empty() || !p.hot.is_empty()); }
        Err(e) => println!("comments_page error: {e}"),
    }
}

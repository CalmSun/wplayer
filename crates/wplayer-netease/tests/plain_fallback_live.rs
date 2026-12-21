//! Live probes for the plain official NetEase endpoints used as transport fallbacks.
use wplayer_netease::{NeteaseClient, Quality};

#[tokio::test]
async fn plain_endpoints_return_public_catalog() {
    let client = NeteaseClient::new(None);
    let songs = client.song_detail_plain(&[2729390570]).await.expect("song detail plain");
    assert!(!songs.is_empty(), "plain song detail must return the song");
    let charts = client.toplist_plain().await.expect("toplist plain");
    assert!(charts.len() >= 3, "expected several charts, got {}", charts.len());
    let rec = client.recommended_plain().await.expect("recommended plain");
    assert!(!rec.is_empty(), "recommended playlists should not be empty");
    let lyr = client.lyric(2729390570).await.expect("lyric");
    assert!(lyr.synced && lyr.lines.len() > 5, "lyric should be synced with lines, got {}", lyr.lines.len());
}

#[tokio::test]
async fn song_url_resolves_playable_audio_for_anonymous_or_reports_reason() {
    let client = NeteaseClient::new(None);
    match client.song_url(2729390570, Quality::Exhigh).await {
        Ok(a) => {
            assert!(a.url.starts_with("http"), "url should be absolute: {}", a.url);
            assert!(!a.url.contains("404"), "must not resolve to the 404 placeholder");
            // The URL must be fetchable and return audio bytes (range request keeps it light).
            let resp = reqwest::Client::new().get(&a.url).header("Range", "bytes=0-2047").header("User-Agent", "Mozilla/5.0").send().await.expect("fetch resolved url");
            assert!(resp.status().is_success() || resp.status().as_u16() == 206, "status {}", resp.status());
            let ct = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
            let bytes = resp.bytes().await.expect("bytes");
            assert!(bytes.len() >= 512, "audio payload too small: {} ct={ct}", bytes.len());
        }
        Err(e) => panic!("song_url failed for the public track: {e}"),
    }
}
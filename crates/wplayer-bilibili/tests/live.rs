use wplayer_bilibili::{BilibiliClient, start_media_proxy};

#[tokio::test]
async fn live_bilibili_public_flow() {
    let c = BilibiliClient::new();
    let nav = c.nav().await.expect("nav");
    println!("nav logged_in={} uname={:?}", nav.logged_in, nav.uname);

    let pop = c.popular(5).await.expect("popular");
    println!("popular n={} first={} / {}", pop.len(), pop[0].id, pop[0].title);
    assert!(!pop.is_empty());

    match c.search("晴天", 5, 1).await {
        Ok(list) => { println!("search n={} first={:?}", list.len(), list.first().map(|i| (&i.id, &i.title))); assert!(!list.is_empty()); }
        Err(e) => println!("search error: {e}"),
    }
    match c.ranking(5).await { Ok(list) => println!("ranking n={} first={:?}", list.len(), list.first().map(|i| &i.title)), Err(e) => println!("ranking error: {e}") }

    // Real view + playurl + danmaku + proxy range test.
    let detail = c.view("BV1GJ411x7h7").await.expect("view");
    println!("view: {} / {} cid={} pages={} desc_len={}", detail.item.title, detail.item.subtitle, detail.item.cid.unwrap_or(0), detail.pages.len(), detail.desc.len());
    let cid = detail.item.cid.unwrap();
    let play = c.playurl("BV1GJ411x7h7", cid, 80).await.expect("playurl");
    println!("playurl quality={} accept={:?} videos={} audios={} progressive={}", play.quality, play.accept_desc, play.videos.len(), play.audios.len(), play.progressive.len());
    for v in play.videos.iter().take(4) { println!("  video id={} {}x{} codec={} codecid={} bw={} mime={} fr={}", v.id, v.width, v.height, v.codecs, v.codecid, v.bandwidth, v.mime_type, v.frame_rate); }
    for a in play.audios.iter().take(4) { println!("  audio id={} codec={} bw={} mime={}", a.id, a.codecs, a.bandwidth, a.mime_type); }
    assert!(!play.videos.is_empty() && !play.audios.is_empty(), "expected DASH streams");

    let dm = c.danmaku(cid, detail.item.duration_ms).await.expect("danmaku");
    println!("danmaku n={} first={:?}", dm.len(), dm.first().map(|d| (&d.text, d.time_ms)));
    assert!(!dm.is_empty());
    match c.subtitle_list("BV1GJ411x7h7", cid, detail.aid).await { Ok(subs) => println!("subtitles={} {:?}", subs.len(), subs.first().map(|s| &s.lan_doc)), Err(e) => println!("subtitle list error: {e}") }

    // Proxy test: stream first 1024 bytes with Range header.
    let proxy = start_media_proxy().await.expect("proxy start");
    let local = proxy.register(&play.videos[0].url);
    println!("proxy local={}", local);
    let client = reqwest::Client::new();
    let r = client.get(&local).header("Range", "bytes=0-1023").send().await.expect("proxy get");
    println!("proxy status={} content-type={:?} content-range={:?} accept-ranges={:?}", r.status(), r.headers().get("content-type"), r.headers().get("content-range"), r.headers().get("accept-ranges"));
    let bytes = r.bytes().await.unwrap();
    println!("proxy bytes={} first4={:02x?}", bytes.len(), &bytes[..4.min(bytes.len())]);
    assert_eq!(bytes.len(), 1024);
    let bad = client.get(format!("{}/stream/nope", proxy.base_url)).send().await.unwrap();
    assert_eq!(bad.status().as_u16(), 404);
}

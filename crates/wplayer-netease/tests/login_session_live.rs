//! Live probes for the NetEase login flow. They never print cookie values.
use wplayer_netease::NeteaseClient;

#[tokio::test]
async fn qr_key_is_plain_unikey_and_waiting_poll_reports_801() {
    let client = NeteaseClient::new(None);
    let session = client.qr_key().await.expect("qr key");
    assert!(session.key.len() >= 16, "unikey looks too short: {}", session.key.len());
    assert_eq!(session.url, format!("https://music.163.com/login?codekey={}", session.key));
    let status = client.qr_check(&session.key).await.expect("qr check");
    assert_eq!(status.code, 801, "fresh key should be waiting, got {} {}", status.code, status.message);
    assert!(!status.logged_in);
    assert!(status.account.is_none());
    // An unknown key is reported as expired/invalid rather than logging anyone in.
    let bogus = client.qr_check("00000000-0000-0000-0000-000000000000").await.expect("bogus check");
    assert_ne!(bogus.code, 803);
    assert!(!bogus.logged_in);
}

#[tokio::test]
async fn anonymous_account_is_auth_required() {
    let client = NeteaseClient::new(None);
    match client.account().await {
        Err(wplayer_core::WPlayerError::AuthRequired(_)) => {}
        other => panic!("anonymous account must be AuthRequired, got {:?}", other.map(|a| a.uid)),
    }
}

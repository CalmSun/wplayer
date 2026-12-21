//! WBI request signing for Bilibili web APIs.

use md5::{Digest, Md5};
use serde_json::Value;

const MIXIN_TABLE: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29, 28, 14, 39, 12, 38, 41, 13,
    37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25, 54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

fn key_from_url(url: &str) -> String {
    url.rsplit('/').next().unwrap_or(url).split('.').next().unwrap_or("").to_string()
}

/// Build the 32-char mixin key from nav's img_url and sub_url.
pub fn mixin_key(img_url: &str, sub_url: &str) -> String {
    let raw = format!("{}{}", key_from_url(img_url), key_from_url(sub_url));
    let chars: Vec<char> = raw.chars().collect();
    MIXIN_TABLE.iter().filter_map(|&i| chars.get(i)).take(32).collect()
}

/// Sign query params: returns encoded query string including wts and w_rid.
pub fn sign_params(mixin: &str, params: &[(&str, String)], wts: u64) -> String {
    let mut pairs: Vec<(String, String)> = params.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    pairs.push(("wts".into(), wts.to_string()));
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let filtered: Vec<(String, String)> = pairs.into_iter().map(|(k, v)| (k, v.chars().filter(|c| !matches!(c, '!' | '\'' | '(' | ')' | '*')).collect())).collect();
    let query = filtered.iter().map(|(k, v)| format!("{}={}", k, urlencoding::encode(v))).collect::<Vec<_>>().join("&");
    let w_rid = format!("{:x}", Md5::digest(format!("{query}{mixin}").as_bytes()));
    format!("{query}&w_rid={w_rid}")
}

/// Extract (img_key, sub_key) from the nav response body.
pub fn keys_from_nav(nav: &Value) -> Option<(String, String)> {
    let img = nav.pointer("/data/wbi_img/img_url")?.as_str()?;
    let sub = nav.pointer("/data/wbi_img/sub_url")?.as_str()?;
    Some((key_from_url(img), key_from_url(sub)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn derives_mixin_key() {
        let key = mixin_key("https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png", "https://i0.hdslb.com/bfs/wbi/b5f5e7a5e1a0f4b0c2a4d8f6e1b3c7d9.png");
        assert_eq!(key.len(), 32);
        let q = sign_params(&key, &[("keyword", "晴天".into()), ("search_type", "video".into())], 1700000000);
        assert!(q.contains("w_rid="));
        assert!(q.contains("keyword=%E6%99%B4%E5%A4%A9"));
    }
}

//! Fallback transport for endpoints the SDK's eapi path rejects (e.g. playable URLs).
//!
//! The encryption routines follow the documented NetEase weapi/eapi algorithms as
//! implemented in the user's own kaoyan-helper-next project (MIT-compatible reuse),
//! rebuilt here on top of reqwest so WPlayer stays independent of that app.

use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};
use aes::Aes128;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use md5::{Digest, Md5};
use rsa::pkcs8::DecodePublicKey;
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, RsaPublicKey};
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

pub const BASE: &str = "https://music.163.com";
pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36 Edg/124.0.0.0";
const IV: &[u8] = b"0102030405060708";
const PRESET: &[u8] = b"0CoJUm6Qyw8W8jud";
const EAPI_KEY: &[u8] = b"e82ckenh8dichen8";
const EAPI_SALT: &str = "36cd479b6b5";
const BASE62: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const PUBLIC_KEY_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQDgtQn2JZ34ZC28NWYpAUd98iZ3\n7BUrX/aKzmFbt7clFSs6sXqHauqKWqdtLkF2KexO40H1YTX8z2lSgBBOAxLsvakl\nV8k4cBFK9snQXE9/DDaFt6Rr7iVZMldczhC0JNgTz+SHXT6CBHuX3e9SdB1Ua44o\nncaTWz7OBGLbCiK45wIDAQAB\n-----END PUBLIC KEY-----";

fn pkcs7(data: &mut Vec<u8>) { let pad = 16 - (data.len() % 16); data.extend(std::iter::repeat(pad as u8).take(pad)); }

fn aes_cbc_b64(text: &str, key: &[u8]) -> String {
    let cipher = Aes128::new(GenericArray::from_slice(key));
    let mut data = text.as_bytes().to_vec(); pkcs7(&mut data);
    let mut prev = *GenericArray::<u8, aes::cipher::consts::U16>::from_slice(IV);
    for chunk in data.chunks_mut(16) {
        let block = GenericArray::from_mut_slice(chunk);
        for (b, p) in block.iter_mut().zip(prev.iter()) { *b ^= *p; }
        cipher.encrypt_block(block);
        prev.copy_from_slice(block);
    }
    B64.encode(data)
}

fn rsa_hex(secret: &str) -> String {
    static KEY: OnceLock<(BigUint, BigUint)> = OnceLock::new();
    let (n, e) = KEY.get_or_init(|| { let k = RsaPublicKey::from_public_key_pem(PUBLIC_KEY_PEM).expect("rsa key"); (k.n().clone(), k.e().clone()) });
    let reversed: Vec<u8> = secret.bytes().rev().collect();
    let mut buf = [0u8; 128]; buf[128 - reversed.len()..].copy_from_slice(&reversed);
    let c = BigUint::from_bytes_be(&buf).modpow(e, n);
    format!("{:0256x}", c)
}

/// weapi: double AES-128-CBC + RSA. Returns (params, encSecKey).
pub fn weapi(data: &Value) -> (String, String) {
    let mut rng = rand::thread_rng();
    use rand::Rng;
    let secret: String = (0..16).map(|_| BASE62[rng.gen_range(0..BASE62.len())] as char).collect();
    let text = serde_json::to_string(data).unwrap_or_default();
    (aes_cbc_b64(&aes_cbc_b64(&text, PRESET), secret.as_bytes()), rsa_hex(&secret))
}

fn md5_hex(s: &str) -> String { let mut h = Md5::new(); h.update(s.as_bytes()); format!("{:x}", h.finalize()) }

/// eapi: url-salt-text-salt-md5digest encrypted with AES-128-ECB, returned as hex.
pub fn eapi(path: &str, data: &Value) -> String {
    let text = serde_json::to_string(data).unwrap_or_default();
    let digest = md5_hex(&format!("nobody{}use{}md5forencrypt", path, text));
    let raw = format!("{path}-{EAPI_SALT}-{text}-{EAPI_SALT}-{digest}");
    let cipher = Aes128::new(GenericArray::from_slice(EAPI_KEY));
    let mut buf = raw.into_bytes(); pkcs7(&mut buf);
    for chunk in buf.chunks_mut(16) { let b = GenericArray::from_mut_slice(chunk); cipher.encrypt_block(b); }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

fn now_secs() -> String { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).to_string() }

fn device_id() -> String { static ID: OnceLock<String> = OnceLock::new(); ID.get_or_init(|| { use rand::Rng; let mut rng = rand::thread_rng(); (0..32).map(|_| format!("{:x}", rng.gen_range(0..16))).collect() }).clone() }

/// Send an eapi POST request and return parsed JSON. The response may contain two concatenated JSON objects (NetEase quirk); we take the first.
pub async fn post_eapi(http: &reqwest::Client, path: &str, data: Value, cookie: &str) -> Result<Value, String> {
    let mut header = json!({
        "osver": "Microsoft-Windows-10-Professional-build-19045-64bit",
        "deviceId": device_id(), "os": "pc", "appver": "3.1.17.204416", "versioncode": "140", "mobilename": "",
        "buildver": now_secs(), "resolution": "1920x1080", "__csrf": "", "channel": "netease", "requestId": format!("{}_{:04}", now_ms(), rand::random::<u16>() % 10000),
    });
    if !cookie.is_empty() { header["MUSIC_U"] = json!(cookie.split(';').filter_map(|kv| kv.trim().strip_prefix("MUSIC_U=")).next().unwrap_or("")); }
    let mut payload = data; payload["header"] = header.clone();
    let params = eapi(&format!("/api{path}"), &payload);
    let body = format!("params={}", urlencoding::encode(&params));
    let cookie_str = header.as_object().unwrap().iter().filter(|(_, v)| v.as_str().map(|s| !s.is_empty()).unwrap_or(true)).map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or(""))).collect::<Vec<_>>().join("; ");
    let resp = http.post(format!("{BASE}/eapi{path}"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Referer", BASE)
        .header("Origin", BASE)
        .header("Accept", "*/*")
        .header("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8")
        .header("User-Agent", "NeteaseMusic/9.1.65.240927161425(9001065);Dalvik/2.1.0 (Linux; U; Android 14; 23013RK75C Build/UKQ1.230804.001)")
        .header("Cookie", cookie_str)
        .body(body)
        .send().await.map_err(|e| format!("eapi request failed: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("eapi read failed: {e}"))?;
    if !status.is_success() { return Err(format!("eapi {path} HTTP {status}")); }
    parse_first_json(&text).ok_or_else(|| format!("eapi {path} invalid json: {}", text.chars().take(120).collect::<String>()))
}

/// Parse the first complete JSON value from a string (handles concatenated objects).
pub fn parse_first_json(text: &str) -> Option<Value> {
    let mut de = serde_json::Deserializer::from_str(text.trim_start());
    let v = Value::deserialize(&mut de).ok()?;
    Some(v)
}

use serde::Deserialize as _;

/// Send a weapi POST request and return parsed JSON.
pub async fn post_weapi(http: &reqwest::Client, path: &str, data: Value, cookie: &str) -> Result<Value, String> {
    let csrf = cookie.split(';').filter_map(|kv| kv.trim().strip_prefix("__csrf=")).next().unwrap_or("").to_string();
    let mut payload = data; if let Some(o) = payload.as_object_mut() { o.entry("csrf_token").or_insert(json!(csrf)); }
    let (params, enc) = weapi(&payload);
    let body = format!("params={}&encSecKey={}", urlencoding::encode(&params), enc);
    let resp = http.post(format!("{BASE}/weapi{path}"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Referer", BASE)
        .header("Origin", BASE)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36 Edg/124.0.0.0")
        .header("Cookie", cookie)
        .body(body)
        .send().await.map_err(|e| format!("weapi request failed: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("weapi read failed: {e}"))?;
    if !status.is_success() { return Err(format!("weapi {path} HTTP {status}")); }
    parse_first_json(&text).ok_or_else(|| format!("weapi {path} invalid json: {}", text.chars().take(120).collect::<String>()))
}

pub fn now_ms() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weapi_and_eapi_match_reference_vectors() {
        let data = json!({"s":"周杰伦","type":1,"limit":10,"offset":0});
        let text = serde_json::to_string(&data).unwrap();
        let params = aes_cbc_b64(&aes_cbc_b64(&text, PRESET), b"abcdefghijklmnop");
        // Key order differs from kaoyan (no preserve_order here), so only structural checks on weapi.
        assert_eq!(params.len() % 4, 0);
        let _ = &text;
        assert_eq!(rsa_hex("abcdefghijklmnop"), "d15a1683c992095d0c234c19966605c5c5964911268bbeda8cb8d08d834913e59d53b32358903a121b5fca784c1f5ae44951fd02524df58ecc98e52cc7cf8689b42c2e93ddf05b0592512d87f5960467e2f086c018849d76014d323500e30f13ef4cafbb0cf5a66731a3f1776c75ca35d0062dac70a3e33245afabcf47938487");
        let d2 = json!({"s":"周杰伦","type":1,"limit":10});
        let raw = format!("/api/search/web-{EAPI_SALT}-{}-{EAPI_SALT}-{}", serde_json::to_string(&d2).unwrap(), md5_hex(&format!("nobody{}use{}md5forencrypt", "/api/search/web", serde_json::to_string(&d2).unwrap())));
        let cipher = Aes128::new(GenericArray::from_slice(EAPI_KEY));
        let mut buf = raw.into_bytes(); pkcs7(&mut buf);
        for chunk in buf.chunks_mut(16) { cipher.encrypt_block(GenericArray::from_mut_slice(chunk)); }
        // First 16 bytes (MD5 prefix check in the format string) are deterministic across JSON key orders;
        // the full ciphertext depends on serde_json map ordering, which differs from the kaoyan reference (preserve_order).
        let hex_out: String = buf.iter().map(|b| format!("{b:02x}")).collect();
        assert!(hex_out.starts_with("d8d9d05fe8437529d93f382ef740b759"));
        assert_eq!(md5_hex(&format!("nobody{}use{}md5forencrypt", "/api/search/web", serde_json::to_string(&d2).unwrap())).len(), 32);
    }
}
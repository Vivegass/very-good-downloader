//! Яндекс Музыка от аккаунта пользователя: вход кодом (OAuth Device Flow — пароль программа не видит),
//! поиск треков и прямая ссылка на файл (`get-file-info`, способ доставки `raw` — обычный файл).
//! С подпиской Плюс — полные треки: mp3 320 / aac и, если есть, flac; без подписки Яндекс отдаёт отрывки.
//! Зашифрованную доставку (`encraw`) программа не берёт и не расшифровывает.
//! По образцу неофициальной библиотеки MarshalX/yandex-music-api.

use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use std::path::PathBuf;

use crate::appinfo::data_dir;
use crate::i18n::tr;
use crate::tr_format;

const OAUTH: &str = "https://oauth.yandex.ru";
const API: &str = "https://api.music.yandex.net";
// Приложение Яндекс Музыки для Android (как в yandex-music-api).
const CLIENT_ID: &str = "23cabbbdc6cd418abb4b39c32c41195d";
const CLIENT_SECRET: &str = "53bc75238f0c4d08a118e51fe9203300";
// Подпись get-file-info: ключ и заголовок десктопного приложения для Windows.
const SIGN_KEY: &str = "kzqU4XhfCaY6B6JTHODeq5";
const DESKTOP_CLIENT: &str = "YandexMusicDesktopAppWindows/5.95.0";
const CODECS: [&str; 7] = [
    "flac",
    "flac-mp4",
    "aac-mp4",
    "he-aac-mp4",
    "aac",
    "he-aac",
    "mp3",
];

/// Кодек — это FLAC (обычный контейнер или FLAC в MP4/M4A — «flac-mp4»).
/// Used for explicitly requested account imports; never follows a redirect or retries.
#[doc(hidden)]
pub fn owner_identity_response(authorization:&str)->Result<(u16,Vec<u8>),String>{
    if !authorization.strip_prefix("OAuth ").is_some_and(|token|
        !token.is_empty() && token.len()<=4096 && token.bytes().all(|b|b.is_ascii_graphic())){
        return Err("invalid authorization".into());
    }
    let (response,_)=crate::http::get("https://login.yandex.ru/info?format=json")
        .header("Authorization",authorization).connect_timeout(5).timeout(12).no_follow()
        .send_feed_once(16*1024)?;
    Ok((response.status,response.body))
}

pub fn is_flac_codec(codec: &str) -> bool {
    codec.trim().to_ascii_lowercase().starts_with("flac")
}

fn token_file() -> PathBuf {
    data_dir().join("yandex_token.json")
}

pub fn token() -> Option<String> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(token_file()).ok()?).ok()?;
    token_at(&v, now_seconds())
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn token_at(v: &Value, now: u64) -> Option<String> {
    if !v["expires_in"].is_null() {
        // A copied legacy file has no reliable issue time. Require a new login.
        let issued = v["issued_at"].as_u64()?;
        let ttl = v["expires_in"].as_u64().or_else(|| v["expires_in"].as_str()?.parse().ok())?;
        if now.checked_sub(issued)? >= ttl {
            return None;
        }
    }
    v["access_token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .map(String::from)
}

pub fn logged_in() -> bool {
    token().is_some()
}

pub fn logout() {
    let _ = std::fs::remove_file(token_file());
}

/// Запрос как раньше у curl: 30 с, 2 повтора; ответ — JSON.
fn send(r: crate::http::Request) -> Result<Value, String> {
    let resp = r.timeout(30).retries(2).send()?;
    serde_json::from_slice(&resp.body).map_err(|_| tr("Яндекс ответил непонятно", "unexpected response from Yandex").to_string())
}

/// Начало входа: код, который пользователь вводит на странице Яндекса.
#[derive(Debug)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub url: String,
    pub interval: u64,
    pub expires_in: u64,
}

pub fn device_start() -> Result<DeviceCode, String> {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let device_id = format!("{:032x}", t ^ ((std::process::id() as u128) << 64));
    let v = send(crate::http::post(&format!("{OAUTH}/device/code")).form(&[
        ("client_id", CLIENT_ID),
        ("device_id", &device_id),
        ("device_name", "Very Good Downloader"),
    ]))?;
    parse_device_code_response(&v)
}

/// Чистый разбор ответа `POST /device/code` (без сети — для тестов).
pub fn parse_device_code_response(v: &Value) -> Result<DeviceCode, String> {
    Ok(DeviceCode {
        device_code: v["device_code"]
            .as_str()
            .ok_or_else(|| {
                tr_format!("Яндекс: {}", "Yandex: {}",
                    v["error_description"].as_str().unwrap_or(tr("не дал код", "no code returned"))
                )
            })?
            .to_string(),
        user_code: v["user_code"].as_str().unwrap_or("").to_string(),
        url: v["verification_url"]
            .as_str()
            .unwrap_or("https://ya.ru/device")
            .to_string(),
        interval: v["interval"].as_u64().unwrap_or(5).max(2),
        expires_in: v["expires_in"].as_u64().unwrap_or(300),
    })
}

/// Опрос: Ok(true) — вошли (токен сохранён), Ok(false) — пользователь ещё не подтвердил.
pub fn device_poll(device_code: &str) -> Result<bool, String> {
    match poll_once(device_code) {
        DevicePollStatus::Success => Ok(true),
        DevicePollStatus::Pending => Ok(false),
        DevicePollStatus::Expired => Err(tr("код истёк — запросите новый", "code expired — request a new one").to_string()),
        DevicePollStatus::Error(m) => Err(m),
    }
}

// ---------- один опрос /token (внутренняя механика входа) ----------

/// Результат одного опроса `/token`: ожидание / вошли / код истёк / ошибка.
#[derive(Debug, Clone, PartialEq)]
enum DevicePollStatus {
    Pending,
    Success,
    Expired,
    Error(String),
}

/// Чистая классификация ответа `/token` (без сети и записи файла — для тестов).
fn classify_poll_response(v: &Value) -> DevicePollStatus {
    if v["access_token"]
        .as_str()
        .is_some_and(|t| !t.is_empty())
    {
        return DevicePollStatus::Success;
    }
    match v["error"].as_str() {
        Some("authorization_pending") | Some("slow_down") => DevicePollStatus::Pending,
        Some("expired_token") | Some("access_denied") => DevicePollStatus::Expired,
        Some(e) => DevicePollStatus::Error(
            v["error_description"]
                .as_str()
                .unwrap_or(e)
                .to_string(),
        ),
        None => DevicePollStatus::Pending,
    }
}

/// Сохранить токен тем же форматом JSON, что и раньше (`yandex_token.json`).
fn save_token_value(path: &std::path::Path, v: &Value) -> Result<(), String> {
    let saved = json!({
        "access_token": v["access_token"].as_str().unwrap_or(""),
        "refresh_token": v["refresh_token"],
        "issued_at": now_seconds(),
        "expires_in": v["expires_in"],
    });
    std::fs::write(path, saved.to_string()).map_err(|e| e.to_string())
}

/// Один опрос: grant_type сначала `urn:ietf:params:oauth:grant-type:device_code`;
/// если сервер не понимает grant (`unsupported_grant_type` / `invalid_request` про grant) —
/// ОДИН повтор тем же запросом со старым `grant_type=device_code`. Успех сам пишет файл токена.
fn poll_once(device_code: &str) -> DevicePollStatus {
    let attempt = |grant: &str| -> Result<Value, String> {
        send(crate::http::post(&format!("{OAUTH}/token")).form(&[
            ("grant_type", grant),
            ("code", device_code),
            ("client_id", CLIENT_ID),
            ("client_secret", CLIENT_SECRET),
        ]))
    };
    let v = match attempt("urn:ietf:params:oauth:grant-type:device_code") {
        Ok(v) => v,
        Err(e) => return DevicePollStatus::Error(e),
    };
    let e = v["error"].as_str().unwrap_or("");
    let d = v["error_description"].as_str().unwrap_or("");
    if e == "unsupported_grant_type" || (e == "invalid_request" && d.contains("grant")) {
        let v = match attempt("device_code") {
            Ok(v) => v,
            Err(e) => return DevicePollStatus::Error(e),
        };
        return match classify_poll_response(&v) {
            DevicePollStatus::Success => save_token_value(&token_file(), &v)
                .map(|_| DevicePollStatus::Success)
                .unwrap_or_else(DevicePollStatus::Error),
            other => other,
        };
    }
    match classify_poll_response(&v) {
        DevicePollStatus::Success => save_token_value(&token_file(), &v)
            .map(|_| DevicePollStatus::Success)
            .unwrap_or_else(DevicePollStatus::Error),
        other => other,
    }
}

/// Войти целиком: показать код (`show`: код, страница, срок жизни кода в секундах),
/// ждать подтверждения.
pub fn login(show: &dyn Fn(&str, &str, u64)) -> Result<(), String> {
    let d = device_start()?;
    show(&d.user_code, &d.url, d.expires_in);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(d.expires_in);
    while std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_secs(d.interval));
        if device_poll(&d.device_code)? {
            return Ok(());
        }
    }
    Err(tr("время на вход вышло — попробуйте ещё раз", "sign-in timed out — try again").into())
}

/// GET от имени вошедшего пользователя; `extra` — дополнительные заголовки «Имя: значение».
fn auth_get(url: &str, extra: &[&str]) -> Result<Value, String> {
    let token = token().ok_or(tr("нет входа в Яндекс Музыку", "not signed in to Yandex Music"))?;
    let mut r = crate::http::get(url).header("Authorization", &format!("OAuth {token}"));
    for h in extra {
        r = r.header_line(h);
    }
    let v = send(r)?;
    if v["error"].is_object() || v["error"].is_string() {
        let msg = v["error"]["message"]
            .as_str()
            .or(v["error"].as_str())
            .unwrap_or(tr("ошибка", "error"));
        if msg.contains("session-expired")
            || msg.contains("Unauthorized")
            || msg.contains("not-allowed")
        {
            return Err(tr_format!("Яндекс: вход устарел — войдите снова ({msg})", "Yandex: session expired — sign in again ({msg})"));
        }
        return Err(tr_format!("Яндекс: {msg}", "Yandex: {msg}"));
    }
    Ok(v)
}

/// Подпись get-file-info: HMAC-SHA256(ts + id + quality + codecs + transport), base64 без последнего символа.
fn file_info_sign(ts: u64, track_id: &str, quality: &str, transport: &str) -> String {
    let msg = format!("{ts}{track_id}{quality}{}{transport}", CODECS.concat());
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(SIGN_KEY.as_bytes()).expect("ключ любой длины");
    mac.update(msg.as_bytes());
    let mut s = base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes());
    s.pop();
    s
}

/// Прямая ссылка на файл трека: (ссылка, кодек). `lossless` — flac, если есть; иначе лучший из остальных.
/// Возвращённый кодек используется дальше: у «flac-mp4» файл — FLAC в контейнере MP4,
/// его пересобирают в обычный .flac без перекодирования (см. music_dl::flac_mp4_remux).
pub fn file_url(track_id: &str, lossless: bool) -> Result<(String, String), String> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let quality = if lossless { "lossless" } else { "hq" };
    let sign = file_info_sign(ts, track_id, quality, "raw");
    let url = format!(
        "{API}/get-file-info?ts={ts}&trackId={track_id}&quality={quality}&codecs={}&transports=raw&sign={}",
        CODECS.join("%2C"),
        enc(&sign)
    );
    let client = format!("X-Yandex-Music-Client: {DESKTOP_CLIENT}");
    let v = auth_get(&url, &[&client])?;
    let info = &v["result"]["downloadInfo"];
    let link = info["url"].as_str().or_else(|| {
        info["urls"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(Value::as_str)
    });
    if info["transport"].as_str().is_some_and(|t| t != "raw")
        || info["key"].as_str().is_some_and(|k| !k.is_empty())
    {
        return Err(tr("Яндекс отдал только зашифрованный файл — такой не скачиваем", "Yandex only returned an encrypted file — skipping it").into());
    }
    match link {
        Some(u) => Ok((
            u.to_string(),
            info["codec"].as_str().unwrap_or("").to_string(),
        )),
        None => Err(tr("Яндекс не дал ссылку на файл (нет подписки Плюс или трек недоступен)", "Yandex didn't provide a file link (no Plus subscription or track unavailable)").into()),
    }
}

/// Поиск треков: (id, название, исполнитель, длительность в секундах).
pub fn search(q: &str) -> Result<Vec<(String, String, String, Option<f64>)>, String> {
    let v = auth_get(
        &format!(
            "{API}/search?text={}&type=track&page=0&nocorrect=false",
            enc(q)
        ),
        &[],
    )?;
    Ok(v["result"]["tracks"]["results"]
        .as_array()
        .into_iter()
        .flatten()
        .take(6)
        .filter(|t| t["available"].as_bool() != Some(false))
        .filter_map(|t| {
            let id = t["id"]
                .as_str()
                .map(String::from)
                .or_else(|| t["id"].as_i64().map(|i| i.to_string()))?;
            let mut title = t["title"].as_str().unwrap_or("").to_string();
            if let Some(ver) = t["version"].as_str().filter(|x| !x.is_empty()) {
                title = format!("{title} ({ver})");
            }
            let artist = t["artists"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            Some((
                id,
                title,
                artist,
                t["durationMs"].as_f64().map(|ms| ms / 1000.0),
            ))
        })
        .collect())
}

fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Та же подпись, что у Python: base64(hmac_sha256(...))[:-1].
    #[test]
    fn sign_matches_python() {
        // python: hmac.new(b'kzqU4XhfCaY6B6JTHODeq5', b'1700000000123losslessflacflac-mp4aac-mp4he-aac-mp4aache-aacmp3raw', sha256)
        let s = file_info_sign(1_700_000_000, "123", "lossless", "raw");
        assert_eq!(s, "iZyXIDbop0dbtTaOklZtW02559UkGiSPaZJ7VAHF+Cc");
    }

    /// Полный разбор ответа /device/code со всеми полями.
    #[test]
    fn parse_device_code_response_full() {
        let v = serde_json::json!({
            "device_code": "dc-123",
            "user_code": "abcd-4321",
            "verification_url": "https://yandex.ru/device",
            "interval": 7,
            "expires_in": 600
        });
        let d = parse_device_code_response(&v).expect("должен распарситься");
        assert_eq!(d.device_code, "dc-123");
        assert_eq!(d.user_code, "abcd-4321");
        assert_eq!(d.url, "https://yandex.ru/device");
        assert_eq!(d.interval, 7);
        assert_eq!(d.expires_in, 600);
    }

    /// Дефолты и clamp: interval 1 → 2 (не спамить чаще 2 с), URL по умолчанию ya.ru/device.
    #[test]
    fn parse_device_code_response_defaults_and_clamp() {
        let v = serde_json::json!({ "device_code": "dc", "interval": 1 });
        let d = parse_device_code_response(&v).expect("должен распарситься");
        assert_eq!(d.user_code, "");
        assert_eq!(d.url, "https://ya.ru/device");
        assert_eq!(d.interval, 2);
        assert_eq!(d.expires_in, 300);
    }

    /// Нет device_code — понятная ошибка из error_description.
    #[test]
    fn parse_device_code_response_missing_code() {
        let v = serde_json::json!({ "error": "bad", "error_description": "no code" });
        let e = parse_device_code_response(&v).expect_err("должна быть ошибка");
        assert_eq!(e, crate::i18n::tr("Яндекс: no code", "Yandex: no code"));
    }

    /// Классификация ответов /token.
    #[test]
    fn classify_poll_response_cases() {
        let success = serde_json::json!({ "access_token": "tok", "refresh_token": "r", "expires_in": 3600 });
        assert_eq!(classify_poll_response(&success), DevicePollStatus::Success);
        // пустой access_token — не успех
        let empty = serde_json::json!({ "access_token": "" });
        assert_eq!(classify_poll_response(&empty), DevicePollStatus::Pending);
        for e in ["authorization_pending", "slow_down"] {
            assert_eq!(
                classify_poll_response(&serde_json::json!({ "error": e })),
                DevicePollStatus::Pending,
                "{e}"
            );
        }
        for e in ["expired_token", "access_denied"] {
            assert_eq!(
                classify_poll_response(&serde_json::json!({ "error": e })),
                DevicePollStatus::Expired,
                "{e}"
            );
        }
        assert_eq!(
            classify_poll_response(&serde_json::json!({
                "error": "bad_verification_code",
                "error_description": "код неверен"
            })),
            DevicePollStatus::Error("код неверен".into())
        );
        // описание отсутствует — падаем на сам error
        assert_eq!(
            classify_poll_response(&serde_json::json!({ "error": "unknown" })),
            DevicePollStatus::Error("unknown".into())
        );
        // нет ни токена, ни ошибки — продолжаем ждать
        assert_eq!(classify_poll_response(&serde_json::json!({})), DevicePollStatus::Pending);
    }

    /// save_token_value пишет тот же JSON, что и раньше; путь — временный файл.
    #[test]
    fn save_token_value_roundtrip() {
        let path = std::env::temp_dir().join(format!("vgd_yatoken_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let v = serde_json::json!({
            "access_token": "tok-1",
            "refresh_token": "ref-1",
            "expires_in": 3600
        });
        save_token_value(&path, &v).expect("записаться");
        let back: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("читается")).expect("json");
        assert_eq!(back["access_token"], "tok-1");
        assert_eq!(back["refresh_token"], "ref-1");
        assert_eq!(back["expires_in"], 3600);
        let issued = back["issued_at"].as_u64().unwrap();
        assert_eq!(token_at(&back, issued + 3599).as_deref(), Some("tok-1"));
        assert_eq!(token_at(&back, issued + 3600), None);
        assert_eq!(token_at(&v, issued), None);
        assert_eq!(token_at(&json!({"access_token":"legacy"}), issued).as_deref(), Some("legacy"));
        std::fs::remove_file(&path).expect("удалиться");
    }
}

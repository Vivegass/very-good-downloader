//! LAN bridge (телефон ↔ ПК): токены, парный код, QR-данные и зашифрованный sync bundle.
//!
//! * `POST /pair` принимает одноразовый код с ограниченным сроком (TTL 120 с), сжигает его и
//!   выдаёт новый долгоживущий `paired_token` (сохраняется в settings.json).
//! * `GET /lan/sync-bundle` — куки аккаунтов и секретные настройки ПК в конверте
//!   `{"v":1,"nonce":base64,"ciphertext":base64}`: AES-256-GCM, ключ = SHA256(paired_token),
//!   случайный 12-байтный nonce, AAD = `vgd-lan-sync-v1`. Расшифровывает телефон.
//! * QR: компактный URI `vgd://pair?d=<base64url-no-pad JSON>` — системная камера
//!   телефона распознаёт его как deep link в своё приложение (сырой JSON камера
//!   показывает как «приложение не найдено»). Внутри JSON — прежний контракт
//!   `{"type":"vgd-lan-v1","ips":[…],"port":38517,"one_time_code":"…","device_name":"…"}`;
//!   матрица рисуется egui Painter'ом, без PNG и сети (`gui::lan_qr`).

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::Engine as _;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::net::{IpAddr, ToSocketAddrs, UdpSocket};
use crate::i18n::tr;

pub const PORT: u16 = crate::ipc::PORT;
/// Срок жизни одноразового кода пары, секунд.
pub const PAIR_TTL_SECS: u64 = 120;
/// AAD конверта sync bundle (у телефона должен совпасть байт в байт).
pub const SYNC_AAD: &[u8] = b"vgd-lan-sync-v1";
/// `type` в QR и в (будущих) версиях формата bundle.
pub const QR_TYPE: &str = "vgd-lan-v1";

// ---------- токены ----------

/// Новый токен/код: 32 байта из ОС-случайности → hex. Один формат для paired token и кодов.
pub fn new_token() -> String {
    let mut b = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rng(), &mut b);
    hex::encode(b)
}

/// Сравнение секретов за постоянное время (не зависит от длины и места первого различия).
pub fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= (x ^ y) as usize;
    }
    diff == 0
}

// ---------- одноразовый код пары ----------

/// Активные коды пары: `код → (unix-секунды появления, ttl)`.
pub type PairCodes = Vec<(String, u64)>;

/// Создать новый одноразовый код и убрать просроченные. `now` — unix-секунды.
pub fn new_pair_code(codes: &mut PairCodes, now: u64) -> String {
    codes.retain(|(_, at)| now.saturating_sub(*at) < PAIR_TTL_SECS);
    let code = new_token();
    codes.push((code.clone(), now));
    code
}

/// Проверить код: живой и не использованный. Успех — код сгорает (одноразовый).
pub fn take_pair_code(codes: &mut PairCodes, code: &str, now: u64) -> bool {
    let ok = codes
        .iter()
        .any(|(c, at)| ct_eq(c, code) && now.saturating_sub(*at) < PAIR_TTL_SECS);
    if ok {
        codes.retain(|(c, _)| !ct_eq(c, code));
    }
    ok
}

// ---------- sync bundle ----------

/// Настройки, которые переезжают с ПК на телефон (точно по контракту).
pub const SYNC_SETTINGS: &[&str] = &[
    "deezer_arl",
    "zvuk_token",
    "netease_music_u",
    "slsk_username",
    "slsk_password",
    "slsk_listen_port",
    "torznab_url",
    "torznab_api_key",
    "p2p_socks",
    "music_order",
    "custom_source_priority",
    "vk_search",
    "yandex_acc",
    "ytm_acc",
    "sc_acc",
    "bc_acc",
    // Telegram: только предпочтения источника. Ни сессия, ни api_id/hash, ни БД сюда не входят.
    "telegram_channels_enabled",
    "telegram_bot_enabled",
    "telegram_custom_channels",
];

/// Файлы в папке данных, которые переезжают (куки аккаунтов, токен Яндекса и состояние VK).
pub const SYNC_FILES: &[&str] = &[
    "accounts/youtube.txt",
    "accounts/soundcloud.txt",
    "accounts/bandcamp.txt",
    "yandex_token.json",
    "vk_state.json",
];

/// Содержимое bundle до шифрования из уже загруженных настроек: без чтения живого
/// `%APPDATA%`, поэтому тесты передают свой `Settings` и временную папку данных.
/// Ничего постороннего: lan_* токены, spotify_secret, telegram api_id/hash и прочие
/// ключи/файлы сюда не попадают.
pub fn bundle_plaintext_with(
    data_dir: &std::path::Path,
    saved_settings: &crate::settings::Settings,
) -> Value {
    let mut settings = serde_json::Map::new();
    let saved = serde_json::to_value(saved_settings)
        .unwrap_or_else(|_| Value::Object(serde_json::Map::new()));
    let all = saved.as_object().cloned().unwrap_or_default();
    for k in SYNC_SETTINGS {
        if let Some(v) = all.get(*k) {
            settings.insert((*k).to_string(), v.clone());
        }
    }
    let mut files = serde_json::Map::new();
    for name in SYNC_FILES {
        let path = data_dir.join(name.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Ok(text) = std::fs::read_to_string(&path) {
            files.insert((*name).to_string(), Value::String(text));
        }
    }
    serde_json::json!({ "v": 1, "settings": Value::Object(settings), "files": Value::Object(files) })
}

/// Живой вариант для IPC: настройки с диска + whitelisted файлы из папки данных.
pub fn bundle_plaintext(data_dir: &std::path::Path) -> Value {
    bundle_plaintext_with(data_dir, &crate::settings::Settings::load())
}

/// Ключ bundle: SHA256(paired_token в UTF-8).
pub fn sync_key(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

/// Конверт `{"v":1,"nonce":base64,"ciphertext":base64}`: AES-256-GCM, случайный 12-байтный nonce,
/// AAD = `vgd-lan-sync-v1`.
pub fn seal(token: &str, plaintext: &[u8]) -> Result<String, &'static str> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&sync_key(token)));
    let mut nonce = [0u8; 12];
    rand::RngCore::fill_bytes(&mut rand::rng(), &mut nonce);
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad: SYNC_AAD,
            },
        )
        .map_err(|_| tr("не удалось зашифровать", "encryption failed"))?;
    let b64 = base64::engine::general_purpose::STANDARD;
    Ok(serde_json::json!({
        "v": 1,
        "nonce": b64.encode(nonce),
        "ciphertext": b64.encode(ciphertext),
    })
    .to_string())
}

/// Расшифровка (roundtrip-тесты и проверка формата телефона): tag неверный → ошибка.
pub fn open(token: &str, envelope: &str) -> Result<Vec<u8>, &'static str> {
    let v: Value = serde_json::from_str(envelope).map_err(|_| tr("не json", "not json"))?;
    if v["v"].as_u64() != Some(1) {
        return Err(tr("неизвестная версия", "unknown version"));
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let nonce = b64
        .decode(v["nonce"].as_str().unwrap_or(""))
        .map_err(|_| tr("nonce: не base64", "nonce: not base64"))?;
    if nonce.len() != 12 {
        return Err(tr("nonce: не 12 байт", "nonce: expected 12 bytes"));
    }
    let ciphertext = b64
        .decode(v["ciphertext"].as_str().unwrap_or(""))
        .map_err(|_| tr("ciphertext: не base64", "ciphertext: not base64"))?;
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&sync_key(token)));
    cipher
        .decrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &ciphertext,
                aad: SYNC_AAD,
            },
        )
        .map_err(|_| tr("неверный tag или ключ", "invalid tag or key"))
}

// ---------- адреса ПК для QR ----------

/// Локальные IPv4-адреса интерфейсов, через которые телефон видит ПК. Rust без внешних
/// крейтов интерфейсы не перечисляет, поэтому два приёма: UDP-подключение к внешнему адресу
/// выбирает адрес активного интерфейса (ничего не отправляет), а разрешение имени компьютера
/// отдаёт адреса остальных интерфейсов.
pub fn lan_ips() -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |ip: IpAddr| {
        if let IpAddr::V4(v4) = ip {
            let s = v4.to_string();
            if !s.starts_with("127.") && !out.contains(&s) {
                out.push(s);
            }
        }
    };
    for dest in ["8.8.8.8:80", "1.1.1.1:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(dest).is_ok() {
                if let Ok(local) = sock.local_addr() {
                    push(local.ip());
                }
            }
        }
    }
    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_default();
    if !host.is_empty() {
        if let Ok(addrs) = (host, 0u16).to_socket_addrs() {
            for a in addrs {
                push(a.ip());
            }
        }
    }
    out
}

/// Имя ПК для QR (`device_name`): из настроек или hostname.
pub fn device_name() -> String {
    let s = crate::settings::Settings::load();
    let n = s.lan_device_name.trim();
    if !n.is_empty() {
        return n.to_string();
    }
    default_device_name()
}

pub fn default_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .map(|n| n.trim().to_string())
        .ok()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| tr("ПК", "pc").into())
}

/// Данные для QR (`{"type":"vgd-lan-v1",…}`). `one_time_code` — свежий код от UI.
/// Это внутренний формат: в сам QR кодируется URI (см. [`qr_uri`]), сырой JSON
/// системная камера телефона не умеет открывать как ссылку приложения.
pub fn qr_json(ips: &[String], one_time_code: &str) -> String {
    serde_json::json!({
        "type": QR_TYPE,
        "ips": ips,
        "port": PORT,
        "one_time_code": one_time_code,
        "device_name": device_name(),
    })
    .to_string()
}

/// Что реально кодируется в QR: `vgd://pair?d=<base64url_no_pad_json>`.
/// Системная камера Android/iOS открывает такую строку как deep link
/// установленного приложения (intent-filter со схемой `vgd`, host `pair`),
/// а не пишет «не удалось найти это приложение на устройстве».
pub fn qr_uri(ips: &[String], one_time_code: &str) -> String {
    let json = qr_json(ips, one_time_code);
    let d = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json.as_bytes());
    format!("vgd://pair?d={d}")
}

/// Обратное преобразование [`qr_uri`] → исходный JSON (для UI и тестов).
/// Лишний хвост после значения `d` (`&…`, `#…`) и паддинг на входе допустимы.
pub fn qr_json_from_uri(uri: &str) -> Option<String> {
    let d = uri.split("?d=").nth(1)?;
    let d = d.split(['&', '#']).next()?.trim().trim_end_matches('=');
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(d)
        .ok()?;
    String::from_utf8(bytes).ok()
}

/// Телефон может назвать ПК своим именем в `POST /pair` — в журнал, без секретов.
pub fn short_device(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .take(40)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_hex() {
        let a = new_token();
        let b = new_token();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn ct_eq_constant_behaviour() {
        assert!(ct_eq("abc", "abc"));
        assert!(ct_eq("", ""));
        assert!(!ct_eq("abc", "abd"));
        assert!(!ct_eq("abc", "abcd"));
        assert!(!ct_eq("abc", ""));
        assert!(!ct_eq("", "abc"));
    }

    #[test]
    fn pair_code_ttl_and_one_time() {
        let mut codes = PairCodes::new();
        let a = new_pair_code(&mut codes, 1000);
        assert!(take_pair_code(&mut codes, &a, 1000 + PAIR_TTL_SECS - 1));
        // Сгорел после первого успеха.
        assert!(!take_pair_code(&mut codes, &a, 1001));
        // Просроченные убираются при создании нового.
        let b = new_pair_code(&mut codes, 1000);
        assert!(take_pair_code(&mut codes, &b, 999));
        let c = new_pair_code(&mut codes, 1000 + PAIR_TTL_SECS);
        assert!(!codes.iter().any(|(x, _)| x == &a));
        assert!(!codes.iter().any(|(x, _)| x == &b));
        // Неверный код не сжигает живой.
        assert!(!take_pair_code(&mut codes, &new_token(), 1100));
        assert!(take_pair_code(&mut codes, &c, 1000 + PAIR_TTL_SECS + 1));
        // Ровно на границе TTL — уже просрочен.
        let d = new_pair_code(&mut codes, 2000);
        assert!(!take_pair_code(&mut codes, &d, 2000 + PAIR_TTL_SECS));
        assert!(take_pair_code(&mut codes, &d, 2000 + PAIR_TTL_SECS - 1));
    }

    #[test]
    fn sync_envelope_roundtrip_and_tamper() {
        let token = new_token();
        let plain = br#"{"v":1,"settings":{"p2p_socks":"x"},"files":{}}"#;
        let env = seal(&token, plain).unwrap();
        let v: Value = serde_json::from_str(&env).unwrap();
        assert_eq!(v["v"], 1);
        assert_eq!(
            base64::engine::general_purpose::STANDARD
                .decode(v["nonce"].as_str().unwrap())
                .unwrap()
                .len(),
            12
        );
        assert_eq!(open(&token, &env).unwrap(), plain);
        // Другой ключ — tag не сходится.
        assert!(open(&new_token(), &env).is_err());
        // Подмена байта в ciphertext — tag не сходится.
        let mut v: Value = serde_json::from_str(&env).unwrap();
        let b64 = base64::engine::general_purpose::STANDARD;
        let mut ct = b64.decode(v["ciphertext"].as_str().unwrap()).unwrap();
        ct[0] ^= 0x01;
        v["ciphertext"] = Value::String(b64.encode(&ct));
        assert!(open(&token, &v.to_string()).is_err());
        // Не json и не та версия.
        assert!(open(&token, "{").is_err());
        assert!(open(&token, r#"{"v":2,"nonce":"","ciphertext":""}"#).is_err());
    }

    #[test]
    fn bundle_only_whitelisted_keys() {
        let dir = std::env::temp_dir().join(format!("vgd-lan-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("accounts")).unwrap();
        std::fs::write(dir.join("accounts/youtube.txt"), "cookies").unwrap();
        std::fs::write(dir.join("accounts/bandcamp.txt"), "cookies").unwrap();
        std::fs::write(dir.join("accounts/extra.txt"), "посторонний").unwrap();
        std::fs::write(dir.join("yandex_token.json"), "{}").unwrap();
        std::fs::write(dir.join("spotify_secret.txt"), "не входить").unwrap();
        // Изолированно: свой Settings, без чтения живого %APPDATA%.
        let v = bundle_plaintext_with(&dir, &crate::settings::Settings::default());
        let s = v["settings"].as_object().unwrap();
        // Только whitelisted ключи, что есть в Settings на этой сборке (поля W1/W7 появятся
        // при merge — их имена уже в SYNC_SETTINGS, лишних ключей быть не должно ни когда).
        let all = serde_json::to_value(crate::settings::Settings::default())
            .unwrap_or_default()
            .as_object()
            .cloned()
            .unwrap_or_default();
        let expected: std::collections::HashSet<&str> = SYNC_SETTINGS
            .iter()
            .copied()
            .filter(|k| all.contains_key(*k))
            .collect();
        let got: std::collections::HashSet<&str> = s.keys().map(String::as_str).collect();
        assert_eq!(
            got, expected,
            "в bundle попало что-то лишнее или не хватает"
        );
        // lan_* и посторонние секреты не попадают никогда.
        assert!(!got.iter().any(|k| k.starts_with("lan_")));
        assert!(!got.contains("spotify_secret"));
        assert!(!got.contains("spotify_id"));
        let f = v["files"].as_object().unwrap();
        assert_eq!(f.keys().len(), 3);
        assert_eq!(f["accounts/youtube.txt"], "cookies");
        assert_eq!(f["accounts/bandcamp.txt"], "cookies");
        assert_eq!(f["yandex_token.json"], "{}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bundle_plaintext_is_sealable() {
        let token = new_token();
        let dir = std::env::temp_dir().join(format!("vgd-lan-seal-{}", std::process::id()));
        let plain = serde_json::to_vec(&bundle_plaintext_with(
            &dir,
            &crate::settings::Settings::default(),
        ))
        .unwrap();
        let env = seal(&token, &plain).unwrap();
        let back = open(&token, &env).unwrap();
        assert_eq!(back, plain);
    }

    #[test]
    fn telegram_lan_exports_preferences_only() {
        let dir = std::env::temp_dir().join(format!("vgd-lan-tg-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = crate::settings::Settings::default();
        s.telegram_channels_enabled = false;
        s.telegram_bot_enabled = true;
        s.telegram_custom_channels = vec!["@my_archive".into(), "@second".into()];
        // Интеграционные секреты: в bundle им нельзя попадать никогда.
        s.telegram_api_id = Some(123456);
        s.telegram_api_hash = "api-hash-secret".into();
        s.lan_paired_token = "pair-token-secret".into();
        let v = bundle_plaintext_with(&dir, &s);
        let st = v["settings"].as_object().unwrap();
        // Предпочтения источника уходят со своими значениями.
        assert_eq!(st["telegram_channels_enabled"], false);
        assert_eq!(st["telegram_bot_enabled"], true);
        assert_eq!(
            st["telegram_custom_channels"],
            serde_json::json!(["@my_archive", "@second"])
        );
        // Ровно три telegram-ключа: без api_id/hash и любых session-полей.
        let mut tg: Vec<&str> = st
            .keys()
            .map(String::as_str)
            .filter(|k| k.starts_with("telegram"))
            .collect();
        tg.sort_unstable();
        assert_eq!(
            tg,
            [
                "telegram_bot_enabled",
                "telegram_channels_enabled",
                "telegram_custom_channels"
            ]
        );
        assert!(!st.contains_key("telegram_api_id"));
        assert!(!st.contains_key("telegram_api_hash"));
        assert!(!st.contains_key("lan_paired_token"));
        let text = v.to_string();
        assert!(!text.contains("api-hash-secret"), "{text}");
        assert!(!text.contains("pair-token-secret"), "{text}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn telegram_lan_session_never_exported() {
        let dir = std::env::temp_dir().join(format!("vgd-lan-tg-session-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("accounts")).unwrap();
        std::fs::write(dir.join("accounts/youtube.txt"), "cookies").unwrap();
        // Сессия Telegram, её временные варианты и SQLite-БД с WAL/SHM:
        // ни один из этих файлов не whitelisted.
        for name in [
            "telegram.session",
            "telegram.session.tmp",
            "telegram.session-journal",
            "telegram.session.tmp-wal",
            "telegram.db",
            "telegram.db-wal",
            "telegram.db-shm",
        ] {
            std::fs::write(dir.join(name), "session-secret").unwrap();
        }
        let mut s = crate::settings::Settings::default();
        s.telegram_api_id = Some(777);
        s.telegram_api_hash = "hash-secret".into();
        s.telegram_custom_channels = vec!["@archive".into()];
        let v = bundle_plaintext_with(&dir, &s);
        let files = v["files"].as_object().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files["accounts/youtube.txt"], "cookies");
        assert!(!files.keys().any(|k| k.contains("telegram")));
        let st = v["settings"].as_object().unwrap();
        assert!(!st.contains_key("telegram_api_id"));
        assert!(!st.contains_key("telegram_api_hash"));
        let text = v.to_string();
        for bad in [
            "telegram.session",
            "telegram.db",
            "session-secret",
            "hash-secret",
        ] {
            assert!(!text.contains(bad), "{bad} leaked: {text}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn qr_json_exact_shape() {
        let code = new_token();
        let v: Value = serde_json::from_str(&qr_json(&["192.168.1.5".into()], &code)).unwrap();
        assert_eq!(v["type"], QR_TYPE);
        assert_eq!(v["port"], PORT as u64);
        assert_eq!(v["one_time_code"], code.as_str());
        assert_eq!(v["ips"], serde_json::json!(["192.168.1.5"]));
        assert!(v["device_name"].as_str().unwrap().len() > 0);
        assert!(v.as_object().unwrap().keys().len() == 5);
    }

    #[test]
    fn qr_uri_wraps_json_for_system_camera() {
        let code = new_token();
        let ips = vec!["192.168.1.5".to_string()];
        let uri = qr_uri(&ips, &code);
        // Deep link, который системная камера открывает приложением, а не сырой JSON.
        assert!(uri.starts_with("vgd://pair?d="), "{uri}");
        assert!(!uri.contains('{'), "в QR не должно быть сырого JSON: {uri}");
        assert!(
            !uri.split("?d=").nth(1).unwrap().contains('='),
            "base64url без паддинга: {uri}"
        );
        // Обратно: тот же JSON, что раньше лежал в QR напрямую.
        let back = qr_json_from_uri(&uri).expect("uri разбирается");
        assert_eq!(back, qr_json(&ips, &code));
        let v: Value = serde_json::from_str(&back).unwrap();
        assert_eq!(v["one_time_code"], code.as_str());
        // Хвосты после d= терпимы; мусор — нет.
        assert_eq!(
            qr_json_from_uri(&format!("{uri}&extra=1")).unwrap(),
            qr_json(&ips, &code)
        );
        assert!(qr_json_from_uri("vgd://pair?d=%%%").is_none());
        assert!(qr_json_from_uri("vgd://pair").is_none());
    }

    #[test]
    fn device_name_is_short_and_clean() {
        assert_eq!(short_device("телефон Олега\n"), "телефон Олега");
        assert_eq!(short_device("<script>x;'/"), "scriptx");
        assert_eq!(short_device("").len(), 0);
        assert!(short_device(&"a".repeat(200)).chars().count() <= 40);
    }
}

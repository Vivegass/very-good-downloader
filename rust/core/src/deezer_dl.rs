//! Deezer: скачивание треков без потерь (FLAC через Blowfish-CBC «stripe»-шифрование)
//! с автоматическим пулом публичных ARL-токенов.
//!
//! Модуль пока самостоятельный: его ещё не подключили к музыкальной загрузке
//! (`downloader/music_dl.rs`) и настройкам — другой спринт правит их файлы.
//! Снаружи нужны только: [`ArlPool`] (токены), [`Query`] + [`download`] (поиск и скачивание),
//! [`track_key`] / [`StreamDecryptor`] (расшифровка потока).
//!
//! Как это работает:
//! 1. Ключ трека — MD5(sng_id) в hex: первые 16 знаков ⊕ последние 16 ⊕ секрет `g4el58wc0zvf9na1`.
//! 2. Файл порезан на куски по 2048 байт; каждый третий (`индекс % 3 == 0`, только если ровно
//!    2048 байт) зашифрован Blowfish-CBC с IV `00 01 02 03 04 05 06 07`, остальные — открытые.
//! 3. ARL-токены (192 hex-знака) программа сама находит в общедоступных списках (rentry и
//!    зеркала, список меняется через [`ArlPool::set_feeds`]), проверяет через
//!    `deezer.getUserData` (gw-light) и держит рабочие в `<папка данных>/deezer_arls.json`;
//!    протухшие (> 12 ч) перепроверяются, мёртвые (квота, авторизация) выбрасываются, а
//!    скачивание на ходу переходит на следующий токен.
//!
//! Криптография — свои компактные MD5 и Blowfish в закрытом подмодуле [`crypto`]: ни OpenSSL,
//! ни новых крейтов в Cargo.toml (важно для сборки Android), и всё покрыто тестами на
//! стандартных векторах.

use serde_json::{json, Value};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::appinfo::data_dir;
use crate::i18n::tr;
use crate::tr_format;

const GW: &str = "https://www.deezer.com/ajax/gw-light.php";
const MEDIA: &str = "https://media.deezer.com/v1/get_url";
const API: &str = "https://api.deezer.com";
/// Браузерный User-Agent (как в music.rs и http.rs).
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36";
/// Откуда брать публичные ARL: известный список сообщества и его зеркала.
const FEEDS: [&str; 3] = [
    "https://rentry.co/firehawk52/raw",
    "https://rentry.co/firehawk52",
    // Telegram-канал Firehawk (веб-зеркало): свежие ARL в последних постах; мёртвые
    // отбрасывает валидация. Сайт firehawk52.com за Cloudflare-челленджем и автоматике недоступен.
    "https://t.me/s/deezerarls",
];

/// Как часто ходить в фиды за новыми ARL, даже если рабочих lossless-токенов так и нет:
/// без этого каждый трек в lossless-формате заново ждал бы отказы недоступных фидов.
const SCRAPE_INTERVAL_SECS: u64 = 10 * 60;

/// Свой список фидов ARL вместо публичных: `VGD_DEEZER_FEEDS` (через запятую).
/// Задана — Deezer считается подключённым пользователем (см. `accounts::active`).
pub const ENV_FEEDS: &str = "VGD_DEEZER_FEEDS";

/// Свои фиды ARL заданы в окружении (каскад ждёт таймаутов публичных фидов только тогда).
pub fn custom_feed_set() -> bool {
    std::env::var(ENV_FEEDS)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

// ---------- криптография ----------

mod crypto {
    //! Компактные свои MD5 (RFC 1321) и Blowfish: без сторонних крейтов, чтобы сборка
    //! Android не тянула ни OpenSSL, ни новые пакеты. P/S-массивы Blowfish —
    //! стандартные (шестнадцатеричные знаки π), проверяются тестами на векторах.

    use std::sync::OnceLock;

    // ---------- MD5 ----------

    /// T_i = floor(2^32 · |sin(i + 1)|) — константы из RFC 1321, считаются на месте.
    fn k() -> &'static [u32; 64] {
        static K: OnceLock<[u32; 64]> = OnceLock::new();
        K.get_or_init(|| {
            let mut t = [0u32; 64];
            for (i, v) in t.iter_mut().enumerate() {
                *v = (((i + 1) as f64).sin().abs() * 4294967296.0) as u32;
            }
            t
        })
    }

    /// Сдвиги по раундам: [7,12,17,22], [5,9,14,20], [4,11,16,23], [6,10,15,21].
    const R: [[u32; 4]; 4] = [
        [7, 12, 17, 22],
        [5, 9, 14, 20],
        [4, 11, 16, 23],
        [6, 10, 15, 21],
    ];

    /// MD5 целиком (младший порядок байтов везде, как в RFC 1321).
    pub fn md5(data: &[u8]) -> [u8; 16] {
        let k = k();
        let mut h = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
        let mut msg = data.to_vec();
        msg.push(0x80);
        while msg.len() % 64 != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_le_bytes());
        for block in msg.chunks_exact(64) {
            let mut m = [0u32; 16];
            for (i, w) in m.iter_mut().enumerate() {
                *w = u32::from_le_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
            }
            let (mut a, mut b, mut c, mut d) = (h[0], h[1], h[2], h[3]);
            for i in 0..64 {
                let (f, g) = match i {
                    0..=15 => ((b & c) | (!b & d), i),
                    16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                    32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                    _ => (c ^ (b | !d), (7 * i) % 16),
                };
                let sum = a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(m[g]);
                let nb = b.wrapping_add(sum.rotate_left(R[i / 16][i % 4]));
                (a, b, c, d) = (d, nb, b, c);
            }
            h[0] = h[0].wrapping_add(a);
            h[1] = h[1].wrapping_add(b);
            h[2] = h[2].wrapping_add(c);
            h[3] = h[3].wrapping_add(d);
        }
        let mut out = [0u8; 16];
        for (i, w) in h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        out
    }

    /// Байты в нижний hex.
    pub fn hex(b: &[u8]) -> String {
        let mut s = String::with_capacity(b.len() * 2);
        for x in b {
            s.push_str(&format!("{x:02x}"));
        }
        s
    }

    // ---------- Blowfish ----------

    /// P-массив и S-блоки (видны тестам для проверки опорных значений π).
    pub(super) mod consts {
        #![allow(clippy::unreadable_literal)]
        /// P-массив Blowfish: шестнадцатеричные знаки π после запятой.
        pub const P: [u32; 18] = [
            0x243f6a88, 0x85a308d3, 0x13198a2e, 0x03707344, 0xa4093822, 0x299f31d0, 0x082efa98,
            0xec4e6c89, 0x452821e6, 0x38d01377, 0xbe5466cf, 0x34e90c6c, 0xc0ac29b7, 0xc97c50dd,
            0x3f84d5b5, 0xb5470917, 0x9216d5d9, 0x8979fb1b,
        ];

        /// S-блоки Blowfish: продолжение тех же знаков π.
        pub const S: [[u32; 256]; 4] = [
            [
                0xd1310ba6, 0x98dfb5ac, 0x2ffd72db, 0xd01adfb7, 0xb8e1afed, 0x6a267e96, 0xba7c9045,
                0xf12c7f99, 0x24a19947, 0xb3916cf7, 0x0801f2e2, 0x858efc16, 0x636920d8, 0x71574e69,
                0xa458fea3, 0xf4933d7e, 0x0d95748f, 0x728eb658, 0x718bcd58, 0x82154aee, 0x7b54a41d,
                0xc25a59b5, 0x9c30d539, 0x2af26013, 0xc5d1b023, 0x286085f0, 0xca417918, 0xb8db38ef,
                0x8e79dcb0, 0x603a180e, 0x6c9e0e8b, 0xb01e8a3e, 0xd71577c1, 0xbd314b27, 0x78af2fda,
                0x55605c60, 0xe65525f3, 0xaa55ab94, 0x57489862, 0x63e81440, 0x55ca396a, 0x2aab10b6,
                0xb4cc5c34, 0x1141e8ce, 0xa15486af, 0x7c72e993, 0xb3ee1411, 0x636fbc2a, 0x2ba9c55d,
                0x741831f6, 0xce5c3e16, 0x9b87931e, 0xafd6ba33, 0x6c24cf5c, 0x7a325381, 0x28958677,
                0x3b8f4898, 0x6b4bb9af, 0xc4bfe81b, 0x66282193, 0x61d809cc, 0xfb21a991, 0x487cac60,
                0x5dec8032, 0xef845d5d, 0xe98575b1, 0xdc262302, 0xeb651b88, 0x23893e81, 0xd396acc5,
                0x0f6d6ff3, 0x83f44239, 0x2e0b4482, 0xa4842004, 0x69c8f04a, 0x9e1f9b5e, 0x21c66842,
                0xf6e96c9a, 0x670c9c61, 0xabd388f0, 0x6a51a0d2, 0xd8542f68, 0x960fa728, 0xab5133a3,
                0x6eef0b6c, 0x137a3be4, 0xba3bf050, 0x7efb2a98, 0xa1f1651d, 0x39af0176, 0x66ca593e,
                0x82430e88, 0x8cee8619, 0x456f9fb4, 0x7d84a5c3, 0x3b8b5ebe, 0xe06f75d8, 0x85c12073,
                0x401a449f, 0x56c16aa6, 0x4ed3aa62, 0x363f7706, 0x1bfedf72, 0x429b023d, 0x37d0d724,
                0xd00a1248, 0xdb0fead3, 0x49f1c09b, 0x075372c9, 0x80991b7b, 0x25d479d8, 0xf6e8def7,
                0xe3fe501a, 0xb6794c3b, 0x976ce0bd, 0x04c006ba, 0xc1a94fb6, 0x409f60c4, 0x5e5c9ec2,
                0x196a2463, 0x68fb6faf, 0x3e6c53b5, 0x1339b2eb, 0x3b52ec6f, 0x6dfc511f, 0x9b30952c,
                0xcc814544, 0xaf5ebd09, 0xbee3d004, 0xde334afd, 0x660f2807, 0x192e4bb3, 0xc0cba857,
                0x45c8740f, 0xd20b5f39, 0xb9d3fbdb, 0x5579c0bd, 0x1a60320a, 0xd6a100c6, 0x402c7279,
                0x679f25fe, 0xfb1fa3cc, 0x8ea5e9f8, 0xdb3222f8, 0x3c7516df, 0xfd616b15, 0x2f501ec8,
                0xad0552ab, 0x323db5fa, 0xfd238760, 0x53317b48, 0x3e00df82, 0x9e5c57bb, 0xca6f8ca0,
                0x1a87562e, 0xdf1769db, 0xd542a8f6, 0x287effc3, 0xac6732c6, 0x8c4f5573, 0x695b27b0,
                0xbbca58c8, 0xe1ffa35d, 0xb8f011a0, 0x10fa3d98, 0xfd2183b8, 0x4afcb56c, 0x2dd1d35b,
                0x9a53e479, 0xb6f84565, 0xd28e49bc, 0x4bfb9790, 0xe1ddf2da, 0xa4cb7e33, 0x62fb1341,
                0xcee4c6e8, 0xef20cada, 0x36774c01, 0xd07e9efe, 0x2bf11fb4, 0x95dbda4d, 0xae909198,
                0xeaad8e71, 0x6b93d5a0, 0xd08ed1d0, 0xafc725e0, 0x8e3c5b2f, 0x8e7594b7, 0x8ff6e2fb,
                0xf2122b64, 0x8888b812, 0x900df01c, 0x4fad5ea0, 0x688fc31c, 0xd1cff191, 0xb3a8c1ad,
                0x2f2f2218, 0xbe0e1777, 0xea752dfe, 0x8b021fa1, 0xe5a0cc0f, 0xb56f74e8, 0x18acf3d6,
                0xce89e299, 0xb4a84fe0, 0xfd13e0b7, 0x7cc43b81, 0xd2ada8d9, 0x165fa266, 0x80957705,
                0x93cc7314, 0x211a1477, 0xe6ad2065, 0x77b5fa86, 0xc75442f5, 0xfb9d35cf, 0xebcdaf0c,
                0x7b3e89a0, 0xd6411bd3, 0xae1e7e49, 0x00250e2d, 0x2071b35e, 0x226800bb, 0x57b8e0af,
                0x2464369b, 0xf009b91e, 0x5563911d, 0x59dfa6aa, 0x78c14389, 0xd95a537f, 0x207d5ba2,
                0x02e5b9c5, 0x83260376, 0x6295cfa9, 0x11c81968, 0x4e734a41, 0xb3472dca, 0x7b14a94a,
                0x1b510052, 0x9a532915, 0xd60f573f, 0xbc9bc6e4, 0x2b60a476, 0x81e67400, 0x08ba6fb5,
                0x571be91f, 0xf296ec6b, 0x2a0dd915, 0xb6636521, 0xe7b9f9b6, 0xff34052e, 0xc5855664,
                0x53b02d5d, 0xa99f8fa1, 0x08ba4799, 0x6e85076a,
            ],
            [
                0x4b7a70e9, 0xb5b32944, 0xdb75092e, 0xc4192623, 0xad6ea6b0, 0x49a7df7d, 0x9cee60b8,
                0x8fedb266, 0xecaa8c71, 0x699a17ff, 0x5664526c, 0xc2b19ee1, 0x193602a5, 0x75094c29,
                0xa0591340, 0xe4183a3e, 0x3f54989a, 0x5b429d65, 0x6b8fe4d6, 0x99f73fd6, 0xa1d29c07,
                0xefe830f5, 0x4d2d38e6, 0xf0255dc1, 0x4cdd2086, 0x8470eb26, 0x6382e9c6, 0x021ecc5e,
                0x09686b3f, 0x3ebaefc9, 0x3c971814, 0x6b6a70a1, 0x687f3584, 0x52a0e286, 0xb79c5305,
                0xaa500737, 0x3e07841c, 0x7fdeae5c, 0x8e7d44ec, 0x5716f2b8, 0xb03ada37, 0xf0500c0d,
                0xf01c1f04, 0x0200b3ff, 0xae0cf51a, 0x3cb574b2, 0x25837a58, 0xdc0921bd, 0xd19113f9,
                0x7ca92ff6, 0x94324773, 0x22f54701, 0x3ae5e581, 0x37c2dadc, 0xc8b57634, 0x9af3dda7,
                0xa9446146, 0x0fd0030e, 0xecc8c73e, 0xa4751e41, 0xe238cd99, 0x3bea0e2f, 0x3280bba1,
                0x183eb331, 0x4e548b38, 0x4f6db908, 0x6f420d03, 0xf60a04bf, 0x2cb81290, 0x24977c79,
                0x5679b072, 0xbcaf89af, 0xde9a771f, 0xd9930810, 0xb38bae12, 0xdccf3f2e, 0x5512721f,
                0x2e6b7124, 0x501adde6, 0x9f84cd87, 0x7a584718, 0x7408da17, 0xbc9f9abc, 0xe94b7d8c,
                0xec7aec3a, 0xdb851dfa, 0x63094366, 0xc464c3d2, 0xef1c1847, 0x3215d908, 0xdd433b37,
                0x24c2ba16, 0x12a14d43, 0x2a65c451, 0x50940002, 0x133ae4dd, 0x71dff89e, 0x10314e55,
                0x81ac77d6, 0x5f11199b, 0x043556f1, 0xd7a3c76b, 0x3c11183b, 0x5924a509, 0xf28fe6ed,
                0x97f1fbfa, 0x9ebabf2c, 0x1e153c6e, 0x86e34570, 0xeae96fb1, 0x860e5e0a, 0x5a3e2ab3,
                0x771fe71c, 0x4e3d06fa, 0x2965dcb9, 0x99e71d0f, 0x803e89d6, 0x5266c825, 0x2e4cc978,
                0x9c10b36a, 0xc6150eba, 0x94e2ea78, 0xa5fc3c53, 0x1e0a2df4, 0xf2f74ea7, 0x361d2b3d,
                0x1939260f, 0x19c27960, 0x5223a708, 0xf71312b6, 0xebadfe6e, 0xeac31f66, 0xe3bc4595,
                0xa67bc883, 0xb17f37d1, 0x018cff28, 0xc332ddef, 0xbe6c5aa5, 0x65582185, 0x68ab9802,
                0xeecea50f, 0xdb2f953b, 0x2aef7dad, 0x5b6e2f84, 0x1521b628, 0x29076170, 0xecdd4775,
                0x619f1510, 0x13cca830, 0xeb61bd96, 0x0334fe1e, 0xaa0363cf, 0xb5735c90, 0x4c70a239,
                0xd59e9e0b, 0xcbaade14, 0xeecc86bc, 0x60622ca7, 0x9cab5cab, 0xb2f3846e, 0x648b1eaf,
                0x19bdf0ca, 0xa02369b9, 0x655abb50, 0x40685a32, 0x3c2ab4b3, 0x319ee9d5, 0xc021b8f7,
                0x9b540b19, 0x875fa099, 0x95f7997e, 0x623d7da8, 0xf837889a, 0x97e32d77, 0x11ed935f,
                0x16681281, 0x0e358829, 0xc7e61fd6, 0x96dedfa1, 0x7858ba99, 0x57f584a5, 0x1b227263,
                0x9b83c3ff, 0x1ac24696, 0xcdb30aeb, 0x532e3054, 0x8fd948e4, 0x6dbc3128, 0x58ebf2ef,
                0x34c6ffea, 0xfe28ed61, 0xee7c3c73, 0x5d4a14d9, 0xe864b7e3, 0x42105d14, 0x203e13e0,
                0x45eee2b6, 0xa3aaabea, 0xdb6c4f15, 0xfacb4fd0, 0xc742f442, 0xef6abbb5, 0x654f3b1d,
                0x41cd2105, 0xd81e799e, 0x86854dc7, 0xe44b476a, 0x3d816250, 0xcf62a1f2, 0x5b8d2646,
                0xfc8883a0, 0xc1c7b6a3, 0x7f1524c3, 0x69cb7492, 0x47848a0b, 0x5692b285, 0x095bbf00,
                0xad19489d, 0x1462b174, 0x23820e00, 0x58428d2a, 0x0c55f5ea, 0x1dadf43e, 0x233f7061,
                0x3372f092, 0x8d937e41, 0xd65fecf1, 0x6c223bdb, 0x7cde3759, 0xcbee7460, 0x4085f2a7,
                0xce77326e, 0xa6078084, 0x19f8509e, 0xe8efd855, 0x61d99735, 0xa969a7aa, 0xc50c06c2,
                0x5a04abfc, 0x800bcadc, 0x9e447a2e, 0xc3453484, 0xfdd56705, 0x0e1e9ec9, 0xdb73dbd3,
                0x105588cd, 0x675fda79, 0xe3674340, 0xc5c43465, 0x713e38d8, 0x3d28f89e, 0xf16dff20,
                0x153e21e7, 0x8fb03d4a, 0xe6e39f2b, 0xdb83adf7,
            ],
            [
                0xe93d5a68, 0x948140f7, 0xf64c261c, 0x94692934, 0x411520f7, 0x7602d4f7, 0xbcf46b2e,
                0xd4a20068, 0xd4082471, 0x3320f46a, 0x43b7d4b7, 0x500061af, 0x1e39f62e, 0x97244546,
                0x14214f74, 0xbf8b8840, 0x4d95fc1d, 0x96b591af, 0x70f4ddd3, 0x66a02f45, 0xbfbc09ec,
                0x03bd9785, 0x7fac6dd0, 0x31cb8504, 0x96eb27b3, 0x55fd3941, 0xda2547e6, 0xabca0a9a,
                0x28507825, 0x530429f4, 0x0a2c86da, 0xe9b66dfb, 0x68dc1462, 0xd7486900, 0x680ec0a4,
                0x27a18dee, 0x4f3ffea2, 0xe887ad8c, 0xb58ce006, 0x7af4d6b6, 0xaace1e7c, 0xd3375fec,
                0xce78a399, 0x406b2a42, 0x20fe9e35, 0xd9f385b9, 0xee39d7ab, 0x3b124e8b, 0x1dc9faf7,
                0x4b6d1856, 0x26a36631, 0xeae397b2, 0x3a6efa74, 0xdd5b4332, 0x6841e7f7, 0xca7820fb,
                0xfb0af54e, 0xd8feb397, 0x454056ac, 0xba489527, 0x55533a3a, 0x20838d87, 0xfe6ba9b7,
                0xd096954b, 0x55a867bc, 0xa1159a58, 0xcca92963, 0x99e1db33, 0xa62a4a56, 0x3f3125f9,
                0x5ef47e1c, 0x9029317c, 0xfdf8e802, 0x04272f70, 0x80bb155c, 0x05282ce3, 0x95c11548,
                0xe4c66d22, 0x48c1133f, 0xc70f86dc, 0x07f9c9ee, 0x41041f0f, 0x404779a4, 0x5d886e17,
                0x325f51eb, 0xd59bc0d1, 0xf2bcc18f, 0x41113564, 0x257b7834, 0x602a9c60, 0xdff8e8a3,
                0x1f636c1b, 0x0e12b4c2, 0x02e1329e, 0xaf664fd1, 0xcad18115, 0x6b2395e0, 0x333e92e1,
                0x3b240b62, 0xeebeb922, 0x85b2a20e, 0xe6ba0d99, 0xde720c8c, 0x2da2f728, 0xd0127845,
                0x95b794fd, 0x647d0862, 0xe7ccf5f0, 0x5449a36f, 0x877d48fa, 0xc39dfd27, 0xf33e8d1e,
                0x0a476341, 0x992eff74, 0x3a6f6eab, 0xf4f8fd37, 0xa812dc60, 0xa1ebddf8, 0x991be14c,
                0xdb6e6b0d, 0xc67b5510, 0x6d672c37, 0x2765d43b, 0xdcd0e804, 0xf1290dc7, 0xcc00ffa3,
                0xb5390f92, 0x690fed0b, 0x667b9ffb, 0xcedb7d9c, 0xa091cf0b, 0xd9155ea3, 0xbb132f88,
                0x515bad24, 0x7b9479bf, 0x763bd6eb, 0x37392eb3, 0xcc115979, 0x8026e297, 0xf42e312d,
                0x6842ada7, 0xc66a2b3b, 0x12754ccc, 0x782ef11c, 0x6a124237, 0xb79251e7, 0x06a1bbe6,
                0x4bfb6350, 0x1a6b1018, 0x11caedfa, 0x3d25bdd8, 0xe2e1c3c9, 0x44421659, 0x0a121386,
                0xd90cec6e, 0xd5abea2a, 0x64af674e, 0xda86a85f, 0xbebfe988, 0x64e4c3fe, 0x9dbc8057,
                0xf0f7c086, 0x60787bf8, 0x6003604d, 0xd1fd8346, 0xf6381fb0, 0x7745ae04, 0xd736fccc,
                0x83426b33, 0xf01eab71, 0xb0804187, 0x3c005e5f, 0x77a057be, 0xbde8ae24, 0x55464299,
                0xbf582e61, 0x4e58f48f, 0xf2ddfda2, 0xf474ef38, 0x8789bdc2, 0x5366f9c3, 0xc8b38e74,
                0xb475f255, 0x46fcd9b9, 0x7aeb2661, 0x8b1ddf84, 0x846a0e79, 0x915f95e2, 0x466e598e,
                0x20b45770, 0x8cd55591, 0xc902de4c, 0xb90bace1, 0xbb8205d0, 0x11a86248, 0x7574a99e,
                0xb77f19b6, 0xe0a9dc09, 0x662d09a1, 0xc4324633, 0xe85a1f02, 0x09f0be8c, 0x4a99a025,
                0x1d6efe10, 0x1ab93d1d, 0x0ba5a4df, 0xa186f20f, 0x2868f169, 0xdcb7da83, 0x573906fe,
                0xa1e2ce9b, 0x4fcd7f52, 0x50115e01, 0xa70683fa, 0xa002b5c4, 0x0de6d027, 0x9af88c27,
                0x773f8641, 0xc3604c06, 0x61a806b5, 0xf0177a28, 0xc0f586e0, 0x006058aa, 0x30dc7d62,
                0x11e69ed7, 0x2338ea63, 0x53c2dd94, 0xc2c21634, 0xbbcbee56, 0x90bcb6de, 0xebfc7da1,
                0xce591d76, 0x6f05e409, 0x4b7c0188, 0x39720a3d, 0x7c927c24, 0x86e3725f, 0x724d9db9,
                0x1ac15bb4, 0xd39eb8fc, 0xed545578, 0x08fca5b5, 0xd83d7cd3, 0x4dad0fc4, 0x1e50ef5e,
                0xb161e6f8, 0xa28514d9, 0x6c51133c, 0x6fd5c7e7, 0x56e14ec4, 0x362abfce, 0xddc6c837,
                0xd79a3234, 0x92638212, 0x670efa8e, 0x406000e0,
            ],
            [
                0x3a39ce37, 0xd3faf5cf, 0xabc27737, 0x5ac52d1b, 0x5cb0679e, 0x4fa33742, 0xd3822740,
                0x99bc9bbe, 0xd5118e9d, 0xbf0f7315, 0xd62d1c7e, 0xc700c47b, 0xb78c1b6b, 0x21a19045,
                0xb26eb1be, 0x6a366eb4, 0x5748ab2f, 0xbc946e79, 0xc6a376d2, 0x6549c2c8, 0x530ff8ee,
                0x468dde7d, 0xd5730a1d, 0x4cd04dc6, 0x2939bbdb, 0xa9ba4650, 0xac9526e8, 0xbe5ee304,
                0xa1fad5f0, 0x6a2d519a, 0x63ef8ce2, 0x9a86ee22, 0xc089c2b8, 0x43242ef6, 0xa51e03aa,
                0x9cf2d0a4, 0x83c061ba, 0x9be96a4d, 0x8fe51550, 0xba645bd6, 0x2826a2f9, 0xa73a3ae1,
                0x4ba99586, 0xef5562e9, 0xc72fefd3, 0xf752f7da, 0x3f046f69, 0x77fa0a59, 0x80e4a915,
                0x87b08601, 0x9b09e6ad, 0x3b3ee593, 0xe990fd5a, 0x9e34d797, 0x2cf0b7d9, 0x022b8b51,
                0x96d5ac3a, 0x017da67d, 0xd1cf3ed6, 0x7c7d2d28, 0x1f9f25cf, 0xadf2b89b, 0x5ad6b472,
                0x5a88f54c, 0xe029ac71, 0xe019a5e6, 0x47b0acfd, 0xed93fa9b, 0xe8d3c48d, 0x283b57cc,
                0xf8d56629, 0x79132e28, 0x785f0191, 0xed756055, 0xf7960e44, 0xe3d35e8c, 0x15056dd4,
                0x88f46dba, 0x03a16125, 0x0564f0bd, 0xc3eb9e15, 0x3c9057a2, 0x97271aec, 0xa93a072a,
                0x1b3f6d9b, 0x1e6321f5, 0xf59c66fb, 0x26dcf319, 0x7533d928, 0xb155fdf5, 0x03563482,
                0x8aba3cbb, 0x28517711, 0xc20ad9f8, 0xabcc5167, 0xccad925f, 0x4de81751, 0x3830dc8e,
                0x379d5862, 0x9320f991, 0xea7a90c2, 0xfb3e7bce, 0x5121ce64, 0x774fbe32, 0xa8b6e37e,
                0xc3293d46, 0x48de5369, 0x6413e680, 0xa2ae0810, 0xdd6db224, 0x69852dfd, 0x09072166,
                0xb39a460a, 0x6445c0dd, 0x586cdecf, 0x1c20c8ae, 0x5bbef7dd, 0x1b588d40, 0xccd2017f,
                0x6bb4e3bb, 0xdda26a7e, 0x3a59ff45, 0x3e350a44, 0xbcb4cdd5, 0x72eacea8, 0xfa6484bb,
                0x8d6612ae, 0xbf3c6f47, 0xd29be463, 0x542f5d9e, 0xaec2771b, 0xf64e6370, 0x740e0d8d,
                0xe75b1357, 0xf8721671, 0xaf537d5d, 0x4040cb08, 0x4eb4e2cc, 0x34d2466a, 0x0115af84,
                0xe1b00428, 0x95983a1d, 0x06b89fb4, 0xce6ea048, 0x6f3f3b82, 0x3520ab82, 0x011a1d4b,
                0x277227f8, 0x611560b1, 0xe7933fdc, 0xbb3a792b, 0x344525bd, 0xa08839e1, 0x51ce794b,
                0x2f32c9b7, 0xa01fbac9, 0xe01cc87e, 0xbcc7d1f6, 0xcf0111c3, 0xa1e8aac7, 0x1a908749,
                0xd44fbd9a, 0xd0dadecb, 0xd50ada38, 0x0339c32a, 0xc6913667, 0x8df9317c, 0xe0b12b4f,
                0xf79e59b7, 0x43f5bb3a, 0xf2d519ff, 0x27d9459c, 0xbf97222c, 0x15e6fc2a, 0x0f91fc71,
                0x9b941525, 0xfae59361, 0xceb69ceb, 0xc2a86459, 0x12baa8d1, 0xb6c1075e, 0xe3056a0c,
                0x10d25065, 0xcb03a442, 0xe0ec6e0e, 0x1698db3b, 0x4c98a0be, 0x3278e964, 0x9f1f9532,
                0xe0d392df, 0xd3a0342b, 0x8971f21e, 0x1b0a7441, 0x4ba3348c, 0xc5be7120, 0xc37632d8,
                0xdf359f8d, 0x9b992f2e, 0xe60b6f47, 0x0fe3f11d, 0xe54cda54, 0x1edad891, 0xce6279cf,
                0xcd3e7e6f, 0x1618b166, 0xfd2c1d05, 0x848fd2c5, 0xf6fb2299, 0xf523f357, 0xa6327623,
                0x93a83531, 0x56cccd02, 0xacf08162, 0x5a75ebb5, 0x6e163697, 0x88d273cc, 0xde966292,
                0x81b949d0, 0x4c50901b, 0x71c65614, 0xe6c6c7bd, 0x327a140a, 0x45e1d006, 0xc3f27b9a,
                0xc9aa53fd, 0x62a80f00, 0xbb25bfe2, 0x35bdd2f6, 0x71126905, 0xb2040222, 0xb6cbcf7c,
                0xcd769c2b, 0x53113ec0, 0x1640e3d3, 0x38abbd60, 0x2547adf0, 0xba38209c, 0xf746ce76,
                0x77afa1c5, 0x20756060, 0x85cbfe4e, 0x8ae88dd8, 0x7aaaf9b0, 0x4cf9aa7e, 0x1948c25c,
                0x02fb8a8c, 0x01c36ae4, 0xd6ebe1f9, 0x90d4f869, 0xa65cdea0, 0x3f09252d, 0xc208e69f,
                0xb74e6132, 0xce77e25b, 0x578fdfe3, 0x3ac372e6,
            ],
        ];
    }

    /// Blowfish: ключ любой длины до 56 байт, блок 8 байт.
    pub struct Blowfish {
        p: [u32; 18],
        s: [[u32; 256]; 4],
    }

    impl Blowfish {
        /// Развёртывание ключа, как в описании алгоритма: P и S прогоняются через шифрование.
        pub fn new(key: &[u8]) -> Self {
            let key: &[u8] = if key.is_empty() { &[0] } else { key };
            let mut bf = Blowfish {
                p: consts::P,
                s: consts::S,
            };
            let mut j = 0usize;
            for i in 0..18 {
                let mut w = 0u32;
                for _ in 0..4 {
                    w = (w << 8) | u32::from(key[j]);
                    j = (j + 1) % key.len();
                }
                bf.p[i] ^= w;
            }
            let (mut l, mut r) = (0u32, 0u32);
            for i in (0..18).step_by(2) {
                bf.encrypt_block(&mut l, &mut r);
                bf.p[i] = l;
                bf.p[i + 1] = r;
            }
            for box_ in 0..4 {
                for i in (0..256).step_by(2) {
                    bf.encrypt_block(&mut l, &mut r);
                    bf.s[box_][i] = l;
                    bf.s[box_][i + 1] = r;
                }
            }
            bf
        }

        fn f(&self, x: u32) -> u32 {
            let a = (x >> 24) as usize;
            let b = ((x >> 16) & 0xff) as usize;
            let c = ((x >> 8) & 0xff) as usize;
            let d = (x & 0xff) as usize;
            ((self.s[0][a].wrapping_add(self.s[1][b])) ^ self.s[2][c]).wrapping_add(self.s[3][d])
        }

        /// Один блок ECB-шифрованием.
        pub fn encrypt_block(&self, l: &mut u32, r: &mut u32) {
            let (mut a, mut b) = (*l, *r);
            for i in 0..16 {
                a ^= self.p[i];
                b ^= self.f(a);
                std::mem::swap(&mut a, &mut b);
            }
            std::mem::swap(&mut a, &mut b);
            b ^= self.p[16];
            a ^= self.p[17];
            *l = a;
            *r = b;
        }

        /// Один блок ECB-расшифровкой (P в обратном порядке).
        pub fn decrypt_block(&self, l: &mut u32, r: &mut u32) {
            let (mut a, mut b) = (*l, *r);
            for i in (2..=17).rev() {
                a ^= self.p[i];
                b ^= self.f(a);
                std::mem::swap(&mut a, &mut b);
            }
            std::mem::swap(&mut a, &mut b);
            b ^= self.p[1];
            a ^= self.p[0];
            *l = a;
            *r = b;
        }
    }

    /// Blowfish-CBC: шифрует `data` на месте (длина кратна 8). Нужен только тестам.
    #[cfg(test)]
    pub fn cbc_encrypt(key: &[u8], iv: &[u8; 8], data: &mut [u8]) {
        let bf = Blowfish::new(key);
        let mut prev = *iv;
        for block in data.chunks_exact_mut(8) {
            for (x, p) in block.iter_mut().zip(prev.iter()) {
                *x ^= p;
            }
            let (mut l, mut r) = (
                u32::from_be_bytes(block[0..4].try_into().unwrap()),
                u32::from_be_bytes(block[4..8].try_into().unwrap()),
            );
            bf.encrypt_block(&mut l, &mut r);
            block[..4].copy_from_slice(&l.to_be_bytes());
            block[4..].copy_from_slice(&r.to_be_bytes());
            prev.copy_from_slice(block);
        }
    }

    /// Blowfish-CBC: расшифровывает `data` на месте (длина кратна 8).
    pub fn cbc_decrypt(key: &[u8], iv: &[u8; 8], data: &mut [u8]) {
        let bf = Blowfish::new(key);
        let mut prev = *iv;
        for block in data.chunks_exact_mut(8) {
            let cipher: [u8; 8] = block.try_into().unwrap();
            let (mut l, mut r) = (
                u32::from_be_bytes(cipher[0..4].try_into().unwrap()),
                u32::from_be_bytes(cipher[4..8].try_into().unwrap()),
            );
            bf.decrypt_block(&mut l, &mut r);
            let pl = l ^ u32::from_be_bytes(prev[0..4].try_into().unwrap());
            let pr = r ^ u32::from_be_bytes(prev[4..8].try_into().unwrap());
            block[..4].copy_from_slice(&pl.to_be_bytes());
            block[4..].copy_from_slice(&pr.to_be_bytes());
            prev = cipher;
        }
    }
}

// ---------- ключ трека и расшифровка потока ----------

/// Секрет для вывода ключа трека — стандартный для Deezer.
const SECRET: &[u8; 16] = b"g4el58wc0zvf9na1";

/// Размер куска потока Deezer.
pub const CHUNK: usize = 2048;

/// IV расшифровки каждого зашифрованного куска.
pub const CHUNK_IV: [u8; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// Ключ расшифровки трека: MD5(sng_id) в hex — первые 16 знаков ⊕ последние 16 ⊕ секрет.
pub fn track_key(sng_id: i64) -> [u8; 16] {
    let hex = crypto::hex(&crypto::md5(sng_id.to_string().as_bytes()));
    let h = hex.as_bytes();
    let mut key = [0u8; 16];
    for i in 0..16 {
        key[i] = h[i] ^ h[i + 16] ^ SECRET[i];
    }
    key
}

/// Расшифровщик потока Deezer: поток порезан на куски по [`CHUNK`] байт, каждый третий
/// (`индекс % 3 == 0`, только если ровно 2048 байт) зашифрован Blowfish-CBC с [`CHUNK_IV`],
/// остальные куски — открытые. Куски подаются по порядку с начала файла.
pub struct StreamDecryptor {
    key: [u8; 16],
    index: u64,
}

impl StreamDecryptor {
    pub fn new(key: [u8; 16]) -> Self {
        StreamDecryptor { key, index: 0 }
    }

    /// Расшифровать очередной кусок на месте (частичный последний кусок не трогаем).
    pub fn chunk(&mut self, data: &mut [u8]) {
        let i = self.index;
        self.index += 1;
        if i % 3 == 0 && data.len() == CHUNK {
            crypto::cbc_decrypt(&self.key, &CHUNK_IV, data);
        }
    }
}

// ---------- ARL: поиск, проверка, пул ----------

/// Похоже ли на ARL: 192 шестнадцатеричных знака.
pub fn is_arl(s: &str) -> bool {
    s.len() == 192 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Вытащить ARL-токены из сырого текста (HTML, Markdown, JSON — без разницы):
/// ровно 192 hex-знака подряд, без повторов, в нижнем регистре.
pub fn extract_arls(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let (mut start, mut len) = (0usize, 0usize);
    for (i, b) in text.as_bytes().iter().enumerate() {
        if b.is_ascii_hexdigit() {
            if len == 0 {
                start = i;
            }
            len += 1;
        } else {
            take_arl(&mut out, text, start, len);
            len = 0;
        }
    }
    take_arl(&mut out, text, start, len);
    out
}

fn take_arl(out: &mut Vec<String>, text: &str, start: usize, len: usize) {
    if len == 192 {
        let t = text[start..start + 192].to_ascii_lowercase();
        if !out.contains(&t) {
            out.push(t);
        }
    }
}

/// Проверенный рабочий токен со всем нужным для скачивания.
#[derive(Clone, Debug)]
pub struct Credentials {
    pub arl: String,
    /// api_token из `checkForm` — для последующих вызовов gw-light
    pub api_token: String,
    pub license_token: String,
    pub country: String,
    /// аккаунт умеет стримить lossless (can_stream_lossless / web_lossless / mobile_lossless)
    pub lossless: bool,
}

/// Ошибка операции с токеном: [`Failover::Dead`] — менять токен,
/// [`Failover::Transient`] — дело не в токене (сеть, формат недоступен).
pub enum Failover<T> {
    Ok(T),
    Dead(String),
    Transient(String),
}

/// Один ARL в кеше пула.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Entry {
    arl: String,
    #[serde(default)]
    added: u64,
    /// последняя успешная проверка (unix-время, секунды)
    #[serde(default)]
    last_checked: u64,
    #[serde(default)]
    lossless: bool,
    #[serde(default)]
    country: String,
    #[serde(default)]
    api_token: String,
    #[serde(default)]
    license_token: String,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Cache {
    version: u32,
    #[serde(default)]
    arls: Vec<Entry>,
}

fn load(path: &Path) -> Vec<Entry> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Cache>(&text)
        .map(|c| c.arls)
        .unwrap_or_default()
}

impl Credentials {
    fn from_entry(e: &Entry) -> Self {
        Credentials {
            arl: e.arl.clone(),
            api_token: e.api_token.clone(),
            license_token: e.license_token.clone(),
            country: e.country.clone(),
            lossless: e.lossless,
        }
    }
}

/// Пул публичных ARL-токенов: сам находит в фидах, проверяет, кеширует и обновляет.
/// Пользователю ничего вручную искать не надо — токены появляются сами.
pub struct ArlPool {
    cache: PathBuf,
    feeds: Vec<String>,
    /// через сколько секунд перепроверять токены (12 ч)
    ttl: u64,
    entries: Mutex<Vec<Entry>>,
    /// когда последний раз ходили в фиды за новыми ARL (даже безуспешно)
    scraped_at: Mutex<u64>,
}

impl Default for ArlPool {
    fn default() -> Self {
        Self::new()
    }
}

/// Общий пул на процесс: кеш проверенных ARL переиспользуется между треками.
pub fn global() -> &'static ArlPool {
    static POOL: std::sync::OnceLock<ArlPool> = std::sync::OnceLock::new();
    POOL.get_or_init(ArlPool::new)
}

impl ArlPool {
    /// Пул с кешем в общей папке данных программы.
    pub fn new() -> Self {
        let mut pool = Self::with_cache_dir(&data_dir());
        // Свой список фидов ARL (`VGD_DEEZER_FEEDS` через запятую) — истина, публичные
        // не трогаем (как `VGD_LOSSLESS_GATEWAYS` и `VGD_NETEASE_GATEWAYS`).
        if let Ok(env) = std::env::var(ENV_FEEDS) {
            let feeds: Vec<String> = env
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            if !feeds.is_empty() {
                pool.set_feeds(feeds);
            }
        }
        pool
    }

    /// Пул с кешем в своей папке (для тестов и разных профилей).
    pub fn with_cache_dir(dir: &Path) -> Self {
        let cache = dir.join("deezer_arls.json");
        ArlPool {
            entries: Mutex::new(load(&cache)),
            feeds: FEEDS.iter().map(|s| (*s).to_string()).collect(),
            ttl: 12 * 3600,
            scraped_at: Mutex::new(0),
            cache,
        }
    }

    /// Заменить источники ARL (например, свой зеркальный список текст/Markdown/JSON).
    pub fn set_feeds(&mut self, feeds: Vec<String>) {
        self.feeds = feeds;
    }

    /// Через сколько часов перепроверять токены (по умолчанию 12).
    pub fn set_ttl_hours(&mut self, hours: u64) {
        self.ttl = hours.max(1) * 3600;
    }

    /// Сколько токенов сейчас в пуле (без сети).
    pub fn count(&self) -> usize {
        self.lock().len()
    }

    /// Проверенные токены, лучшие первыми: умеющие lossless — первыми, потом свежее
    /// проверенные. Протухшие (> ttl) перепроверяются, мёртвые выбрасываются; если пусто —
    /// пул сам ищет токены в фидах.
    pub fn credentials(&self, lossless: bool) -> Result<Vec<Credentials>, String> {
        let mut entries = self.lock();
        let mut changed = self.revalidate(&mut entries, false);
        changed |= self.scrape_into(&mut entries, lossless);
        if changed {
            self.save(&entries);
        }
        entries.sort_by(|a, b| {
            b.lossless
                .cmp(&a.lossless)
                .then(b.last_checked.cmp(&a.last_checked))
        });
        let out: Vec<Credentials> = entries.iter().map(Credentials::from_entry).collect();
        drop(entries);
        if out.is_empty() {
            Err(tr("Deezer: рабочих ARL-токенов нет — не удалось найти публичные (можно задать свой источник через set_feeds)", "Deezer: no working ARL tokens — couldn't find public tokens (set a custom feed with set_feeds)").into())
        } else {
            Ok(out)
        }
    }

    /// Проверить все токены прямо сейчас (по кнопке «обновить») и найти новые, если пусто.
    pub fn refresh(&self) -> Result<usize, String> {
        let mut entries = self.lock();
        let mut changed = self.revalidate(&mut entries, true);
        changed |= self.scrape_into(&mut entries, false);
        if changed {
            self.save(&entries);
        }
        Ok(entries.len())
    }

    /// ARL не сработал (квота, авторизация) — выбросить; в следующий раз пул найдёт новый.
    pub fn mark_dead(&self, arl: &str) {
        let mut entries = self.lock();
        let before = entries.len();
        entries.retain(|e| e.arl != arl);
        if entries.len() != before {
            self.save(&entries);
        }
    }

    /// ARL отработал — обновить время проверки.
    pub fn mark_ok(&self, arl: &str) {
        let mut entries = self.lock();
        if let Some(e) = entries.iter_mut().find(|e| e.arl == arl) {
            e.last_checked = now();
            self.save(&entries);
        }
    }

    /// Добавить свой ARL вручную (проверяется перед сохранением) — не обязательно,
    /// пул и сам ищет публичные.
    pub fn add_arl(&self, arl: &str) -> Result<(), String> {
        let c = validate_arl(arl)?;
        let mut entries = self.lock();
        if !entries.iter().any(|e| e.arl == c.arl) {
            entries.push(Entry {
                arl: c.arl.clone(),
                added: now(),
                last_checked: now(),
                lossless: c.lossless,
                country: c.country.clone(),
                api_token: c.api_token.clone(),
                license_token: c.license_token.clone(),
            });
            self.save(&entries);
        }
        Ok(())
    }

    /// Есть ли токен уже в пуле (сравнение в нормализованном виде).
    pub fn contains(&self, arl: &str) -> bool {
        let arl = arl.trim().to_ascii_lowercase();
        self.lock().iter().any(|e| e.arl == arl)
    }

    /// Прогнать `op` по токенам по порядку: мёртвые выбрасываются на ходу и пробуется
    /// следующий, успех — ранний выход.
    pub fn try_each<T>(
        &self,
        lossless: bool,
        mut op: impl FnMut(&Credentials) -> Failover<T>,
    ) -> Result<T, String> {
        let creds = self.credentials(lossless)?;
        let mut err: Option<String> = None;
        for c in &creds {
            match op(c) {
                Failover::Ok(v) => {
                    self.mark_ok(&c.arl);
                    return Ok(v);
                }
                Failover::Dead(e) => {
                    self.mark_dead(&c.arl);
                    err.get_or_insert(tr_format!("ARL не работает: {e}", "ARL token didn't work: {e}"));
                }
                Failover::Transient(e) => {
                    err.get_or_insert(e);
                }
            }
        }
        Err(err.unwrap_or_else(|| tr("Deezer: ни один ARL не сработал", "Deezer: none of the ARL tokens worked").into()))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, entries: &[Entry]) {
        if let Some(dir) = self.cache.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&Cache {
            version: 1,
            arls: entries.to_vec(),
        }) {
            let _ = std::fs::write(&self.cache, text);
        }
    }

    /// Перепроверить протухшие (> ttl) токены; мёртвые — вон (но не при сетевом сбое).
    fn revalidate(&self, entries: &mut Vec<Entry>, force: bool) -> bool {
        let now = now();
        let take = if force { usize::MAX } else { 4 };
        let stale: Vec<String> = entries
            .iter()
            .filter(|e| force || now.saturating_sub(e.last_checked) > self.ttl)
            .map(|e| e.arl.clone())
            .take(take)
            .collect();
        let changed = !stale.is_empty();
        for arl in stale {
            match validate_arl(&arl) {
                Ok(c) => {
                    if let Some(e) = entries.iter_mut().find(|e| e.arl == arl) {
                        e.last_checked = now;
                        e.lossless = c.lossless;
                        e.country = c.country.clone();
                        e.api_token = c.api_token.clone();
                        e.license_token = c.license_token.clone();
                    }
                }
                Err(e) if crate::net::is_network_error(&e) => {}
                Err(_) => entries.retain(|e| e.arl != arl),
            }
        }
        changed
    }

    /// Искать токены в фидах, пока рабочих не наберётся два (или попытки кончатся).
    /// Не чаще раза в `SCRAPE_INTERVAL_SECS`: неудачный заход (фиды лежат, lossless нет)
    /// не должен повторяться на каждом треке.
    fn scrape_into(&self, entries: &mut Vec<Entry>, lossless: bool) -> bool {
        if !(entries.is_empty() || (lossless && !entries.iter().any(|e| e.lossless))) {
            return false;
        }
        {
            let mut at = self.scraped_at.lock().unwrap_or_else(|e| e.into_inner());
            if now().saturating_sub(*at) < SCRAPE_INTERVAL_SECS {
                return false;
            }
            *at = now();
        }
        let known: Vec<String> = entries.iter().map(|e| e.arl.clone()).collect();
        let mut tried = 0usize;
        let mut changed = false;
        'feeds: for feed in &self.feeds {
            let text = crate::http::get(feed)
                .ua(UA)
                .timeout(40)
                .retries(2)
                .text()
                .unwrap_or_default();
            for arl in extract_arls(&text) {
                if tried >= 8 || good_count(entries, lossless) >= 2 {
                    break 'feeds;
                }
                if known.contains(&arl) || entries.iter().any(|e| e.arl == arl) {
                    continue;
                }
                tried += 1;
                if let Ok(c) = validate_arl(&arl) {
                    entries.push(Entry {
                        arl,
                        added: now(),
                        last_checked: now(),
                        lossless: c.lossless,
                        country: c.country.clone(),
                        api_token: c.api_token.clone(),
                        license_token: c.license_token.clone(),
                    });
                    changed = true;
                }
            }
        }
        changed
    }
}

fn good_count(entries: &[Entry], lossless: bool) -> usize {
    entries.iter().filter(|e| !lossless || e.lossless).count()
}

/// Текущее unix-время в секундах.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Проверить ARL через Deezer (`gw-light.php` → `deezer.getUserData`): живой ли токен,
/// страна, api_token (`checkForm`), license_token и умеет ли аккаунт lossless.
pub fn validate_arl(arl: &str) -> Result<Credentials, String> {
    let arl = arl.trim().to_ascii_lowercase();
    if !is_arl(&arl) {
        return Err(tr("не похоже на ARL (нужно 192 шестнадцатеричных знака)", "invalid ARL (expected 192 hex characters)").into());
    }
    let url = format!("{GW}?method=deezer.getUserData&input=3&api_version=1.0&api_token=null");
    let body = json!({
        "method": "deezer.getUserData",
        "args": [],
        "api_version": "1.0",
        "api_token": "null",
    });
    let (status, v) = post_json(&url, body, &[("Cookie", format!("arl={arl}"))])?;
    if status == 401 || status == 403 {
        return Err(tr_format!("Deezer отклонил токен ({status})", "Deezer rejected the token ({status})"));
    }
    let res = &v["results"];
    let user_id = res["USER"]["USER_ID"]
        .as_i64()
        .or_else(|| res["USER"]["USER_ID"].as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(0);
    if user_id == 0 {
        return Err(tr("токен не входит в аккаунт", "token didn't sign in").into());
    }
    let license = res["USER"]["OPTIONS"]["license_token"]
        .as_str()
        .or_else(|| res["USER"]["license_token"].as_str())
        .unwrap_or("");
    if license.is_empty() {
        return Err(tr("в ответе нет license_token", "response is missing license_token").into());
    }
    let opts = &res["USER"]["OPTIONS"];
    let lossless = [
        "can_stream_lossless",
        "web_lossless",
        "mobile_lossless",
        "lossless",
    ]
    .iter()
    .any(|k| opts.get(*k).and_then(Value::as_bool) == Some(true));
    Ok(Credentials {
        arl,
        api_token: res["checkForm"].as_str().unwrap_or("").to_string(),
        license_token: license.to_string(),
        country: res["COUNTRY"].as_str().unwrap_or("").to_string(),
        lossless,
    })
}

// ---------- HTTP ----------

/// Клиент как в http.rs: rustls, редиректы, прокси из окружения, общий лимит времени.
fn agent(timeout: u64) -> Result<ureq::Agent, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .max_redirects(10)
        .save_redirect_history(false)
        .proxy(ureq::Proxy::try_from_env())
        .build();
    Ok(config.into())
}

/// Текст ошибки ureq в стиле http.rs (префикс «сеть:» ставится снаружи).
fn ureq_err(e: &ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => tr("время ожидания вышло", "timed out").into(),
        ureq::Error::HostNotFound => tr("не удалось найти хост", "failed to resolve host").into(),
        ureq::Error::Io(io) => io.to_string(),
        other => other.to_string(),
    }
}

/// POST с JSON-телом: (код, JSON). Код не проверяется — 4xx разбирается по месту.
fn post_json(url: &str, body: Value, headers: &[(&str, String)]) -> Result<(u16, Value), String> {
    let agent = agent(45)?;
    let mut req = agent
        .post(url)
        .header("User-Agent", UA)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/plain, */*")
        .header("Accept-Language", "en-US,en;q=0.5");
    for (k, v) in headers {
        req = req.header(*k, v.as_str());
    }
    let bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    let mut resp = req
        .send(bytes.as_slice())
        .map_err(|e| tr_format!("сеть: {}", "network: {}", ureq_err(&e)))?;
    let status = resp.status().as_u16();
    let mut text = String::new();
    resp.body_mut()
        .with_config()
        .limit(u64::MAX)
        .reader()
        .read_to_string(&mut text)
        .map_err(|e| tr_format!("сеть: {e}", "network: {e}"))?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| tr_format!("Deezer ответил непонятно ({}): {}", "unexpected Deezer response ({}): {}", status, cut(&text)))?;
    Ok((status, v))
}

/// Открытый API Deezer (api.deezer.com, без ключей): поиск и сведения о треке.
fn api_get(url: &str) -> Result<Value, String> {
    let text = crate::http::get(url).ua(UA).timeout(40).retries(3).text()?;
    serde_json::from_str(&text)
        .map_err(|_| tr_format!("непонятный ответ от {}", "unexpected response from {}", crate::http::host(url)))
}

/// Начало ответа для сообщения об ошибке (до 120 знаков, без управляющих символов).
fn cut(s: &str) -> String {
    s.chars()
        .take(120)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// %XX-кодирование для строк запроса (как в music.rs::qenc и yandex_acc.rs::enc).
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

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

// ---------- поиск трека ----------

/// Что искать: номер трека (sng_id), ISRC или «исполнитель + название».
#[derive(Clone, Debug)]
pub enum Query {
    Id(i64),
    Isrc(String),
    Search { artist: String, title: String },
}

impl Query {
    /// Поиск «исполнитель — название» одним выражением.
    pub fn search(artist: &str, title: &str) -> Self {
        Query::Search {
            artist: artist.into(),
            title: title.into(),
        }
    }
}

/// sng_id и, если удалось, исполнитель с названием.
fn resolve_id(q: &Query) -> Result<(i64, String, String), String> {
    match q {
        Query::Id(id) if *id > 0 => Ok((*id, String::new(), String::new())),
        Query::Id(_) => Err(tr("Deezer: неверный номер трека", "Deezer: invalid track ID").into()),
        Query::Isrc(isrc) => {
            let isrc = isrc.trim().to_ascii_uppercase().replace('-', "");
            if isrc.len() != 12 || !isrc.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(tr("Deezer: не похоже на ISRC (12 знаков)", "Deezer: invalid ISRC (12 characters)").into());
            }
            let v = api_get(&format!("{API}/track/isrc:{isrc}"))?;
            if v.get("id").and_then(Value::as_i64).is_none() {
                return Err(tr_format!("Deezer: трек с ISRC {isrc} не найден", "Deezer: track with ISRC {isrc} not found"));
            }
            Ok((
                v["id"].as_i64().unwrap(),
                s(&v["artist"], "name"),
                s(&v, "title"),
            ))
        }
        Query::Search { artist, title } => {
            let q = format!("{artist} {title}");
            if q.trim().is_empty() {
                return Err(tr("Deezer: пустой поиск", "Deezer: empty search").into());
            }
            let v = api_get(&format!("{API}/search?q={}&limit=1", enc(&q)))?;
            let t = v["data"]
                .as_array()
                .and_then(|a| a.first())
                .ok_or(tr("Deezer: по поиску ничего не нашлось", "Deezer: no match for search"))?;
            Ok((
                t["id"].as_i64().unwrap_or(0),
                s(&t["artist"], "name"),
                s(&t, "title"),
            ))
        }
    }
}

// ---------- ссылка на файл и скачивание ----------

/// Ошибка получения ссылки: [`MediaFail::Dead`] — токен/права умерли (менять ARL),
/// [`MediaFail::Try`] — формат недоступен (пробовать другой формат).
enum MediaFail {
    Dead(String),
    Try(String),
}

/// Ссылка на файл трека: (url, cipher, реальный формат).
fn media_url(
    c: &Credentials,
    sng_id: i64,
    format: &str,
) -> Result<(String, String, String), MediaFail> {
    let body = json!({
        "license_token": c.license_token,
        "payload": { "sng_id": sng_id, "format": format },
        "part": "mp3-crypto-v4",
    });
    let (status, v) = post_json(MEDIA, body, &[]).map_err(MediaFail::Try)?;
    if status == 401 || status == 403 {
        return Err(MediaFail::Dead(tr_format!("media отклонил токен ({status})", "media rejected the token ({status})")));
    }
    if let Some(errs) = v["errors"].as_array().filter(|e| !e.is_empty()) {
        let msg = errs[0]["message"].as_str().unwrap_or(tr("ошибка media", "media error"));
        let code = errs[0]["code"].as_i64().unwrap_or(0);
        let low = msg.to_ascii_lowercase();
        if code == 2002
            || low.contains("quota")
            || low.contains("unauthor")
            || low.contains("expire")
            || low.contains("invalid")
        {
            return Err(MediaFail::Dead(tr_format!("media: {msg} (код {code})", "media: {msg} (code {code})")));
        }
        return Err(MediaFail::Try(tr_format!("media: {msg} (код {code})", "media: {msg} (code {code})")));
    }
    let data = v["data"]
        .as_array()
        .ok_or(MediaFail::Try(tr("media: пустой ответ", "media: empty response").into()))?;
    let media = data
        .first()
        .and_then(|d| d["media"].as_array())
        .and_then(|m| m.first())
        .ok_or(MediaFail::Try(tr("формат не выдаётся", "format unavailable").into()))?;
    let cipher = media["cipher"].as_str().unwrap_or("").to_string();
    let actual = media["format"].as_str().unwrap_or(format).to_string();
    let url = media["sources"]
        .as_array()
        .and_then(|srcs| {
            srcs.iter()
                .find_map(|x| x["url"].as_str().filter(|u| !u.is_empty()))
        })
        .ok_or(MediaFail::Try(tr("в ответе нет ссылки на файл", "no file link in response").into()))?
        .to_string();
    Ok((url, cipher, actual))
}

/// Что получилось.
#[derive(Clone, Debug)]
pub struct Downloaded {
    pub path: PathBuf,
    pub sng_id: i64,
    /// «FLAC» / «MP3_320» / «MP3_128» — что реально выдал Deezer
    pub format: String,
    pub artist: String,
    pub title: String,
    /// байт
    pub size: u64,
}

/// Найти трек и скачать: FLAC без потерь, если `lossless` и пул умеет, иначе MP3 320
/// (потом MP3 128). `queries` пробуются по порядку (ISRC, затем поиск). `target` —
/// путь файла (расширение подставится по формату) или папка
/// («Исполнитель - Название.ext»). Расшифровка идёт на ходу, по кускам.
pub fn download(
    queries: &[Query],
    target: &Path,
    lossless: bool,
    log: &dyn Fn(String),
) -> Result<Downloaded, String> {
    let pool = ArlPool::new();
    download_with(&pool, queries, target, lossless, log)
}

/// То же с общим пулом (пул кешируется между задачами).
pub fn download_with(
    pool: &ArlPool,
    queries: &[Query],
    target: &Path,
    lossless: bool,
    log: &dyn Fn(String),
) -> Result<Downloaded, String> {
    let formats: [&str; 2] = if lossless {
        ["FLAC", "MP3_320"]
    } else {
        ["MP3_320", "MP3_128"]
    };
    let mut last_err = String::new();
    let mut shown: Option<i64> = None;
    for q in queries {
        let (sng_id, mut artist, mut title) = match resolve_id(q) {
            Ok(found) => found,
            Err(e) => {
                // Этот запрос не нашёл трек — пробуем следующий (поиск вместо ISRC).
                last_err = e;
                continue;
            }
        };
        if title.is_empty() {
            if let Ok(v) = api_get(&format!("{API}/track/{sng_id}")) {
                artist = s(&v["artist"], "name");
                title = s(&v, "title");
            }
        }
        // ISRC и поиск дают один и тот же трек: лог «качаю» — один раз на sng_id,
        // иначе в журнале появляются дубли (на другом языке после смены языка UI).
        if shown != Some(sng_id) {
            log(tr_format!("Deezer: качаю {sng_id} — {} ({})", "Deezer: downloading {sng_id} — {} ({})",
                display(&artist, &title),
                if lossless { "lossless" } else { "mp3" }
            ));
            shown = Some(sng_id);
        }
        let key = track_key(sng_id);
        let base = target_path(target, &artist, &title);
        let mut attempt_err: Option<String> = None;
        let result = pool.try_each(lossless, |c| {
            for fmt in formats {
                log(tr_format!("Deezer: запрашиваю {fmt} ({})…", "Deezer: requesting {fmt} ({})…",
                    display(&artist, &title)
                ));
                match media_url(c, sng_id, fmt) {
                    Err(MediaFail::Dead(e)) => return Failover::Dead(e),
                    Err(MediaFail::Try(e)) => {
                        attempt_err = Some(e);
                    }
                    Ok((url, cipher, actual)) => {
                        match fetch_decrypt(&url, &cipher, &actual, &base, &key) {
                            Ok((path, size)) => {
                                log(tr_format!("Deezer: готово — {} ({actual})", "Deezer: done — {} ({actual})",
                                    display(&artist, &title)
                                ));
                                return Failover::Ok(Downloaded {
                                    path,
                                    sng_id,
                                    format: actual,
                                    artist: artist.clone(),
                                    title: title.clone(),
                                    size,
                                });
                            }
                            Err(e) => attempt_err = Some(e),
                        }
                    }
                }
            }
            Failover::Transient(
                attempt_err.clone()
                    .unwrap_or_else(|| tr("ни один формат не выдался", "none of the formats were available").into()),
            )
        });
        match result {
            Ok(downloaded) => return Ok(downloaded),
            Err(e) => {
                last_err = e;
                // Пул без токенов (мёртвые фиды) не изменится от другого запроса —
                // дальше по списку не идём: без повтора таймаутов и дублей лога.
                if pool.count() == 0 {
                    break;
                }
            }
        }
    }
    Err(last_err)
}

/// GET потока в файл по кускам; `dec` расшифровывает каждый кусок (None — писать как есть).
fn stream_to_file(
    url: &str,
    out: &Path,
    mut dec: Option<&mut StreamDecryptor>,
) -> Result<u64, String> {
    let agent = agent(1800)?;
    let mut resp = agent
        .get(url)
        .header("User-Agent", UA)
        .call()
        .map_err(|e| tr_format!("сеть: {}", "network: {}", ureq_err(&e)))?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(tr_format!("сеть: файл отдал код {status}", "network: file request returned {status}"));
    }
    let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
    let mut f = BufWriter::new(std::fs::File::create(out).map_err(|e| e.to_string())?);
    let mut buf = vec![0u8; CHUNK];
    let mut total = 0u64;
    loop {
        let mut n = 0usize;
        while n < buf.len() {
            match reader.read(&mut buf[n..]) {
                Ok(0) => break,
                Ok(r) => n += r,
                Err(e) => return Err(tr_format!("сеть: {e}", "network: {e}")),
            }
        }
        if n == 0 {
            break;
        }
        let chunk = &mut buf[..n];
        if let Some(d) = dec.as_deref_mut() {
            d.chunk(chunk);
        }
        f.write_all(chunk).map_err(|e| e.to_string())?;
        total += n as u64;
    }
    f.flush().map_err(|e| e.to_string())?;
    Ok(total)
}

/// Скачать и расшифровать на ходу: каждый третий кусок по 2048 байт — Blowfish-CBC.
/// Возвращает (путь, байт); файл сначала пишется в `.part`, потом переименовывается.
fn fetch_decrypt(
    url: &str,
    cipher: &str,
    format: &str,
    base: &Path,
    key: &[u8; 16],
) -> Result<(PathBuf, u64), String> {
    let ext = if format.eq_ignore_ascii_case("FLAC") {
        "flac"
    } else {
        "mp3"
    };
    let out = base.with_extension(ext);
    let part = PathBuf::from(format!("{}.part", out.display()));
    if let Some(dir) = out.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let striped = cipher.eq_ignore_ascii_case("BF_CBC_STRIPE");
    let mut dec = StreamDecryptor::new(*key);
    let use_dec: Option<&mut StreamDecryptor> = if striped { Some(&mut dec) } else { None };
    if let Err(e) = stream_to_file(url, &part, use_dec) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    // файл должен быть не пустой и похож на звук
    let size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        let _ = std::fs::remove_file(&part);
        return Err(tr("Deezer: пришёл пустой файл", "Deezer: received an empty file").into());
    }
    if let Err(e) = check_magic(&part, ext) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, &out).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        e.to_string()
    })?;
    Ok((out, size))
}

/// Первые байты должны быть «fLaC» (flac) или ID3/синхробайтом (mp3) — иначе файл мусор.
fn check_magic(path: &Path, ext: &str) -> Result<(), String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut head = [0u8; 4];
    let n = f.read(&mut head).unwrap_or(0);
    let ok = match ext {
        "flac" => n >= 4 && &head[..4] == b"fLaC",
        _ => {
            (n >= 3 && &head[..3] == b"ID3")
                || (n >= 2 && head[0] == 0xFF && (head[1] & 0xE0) == 0xE0)
        }
    };
    if ok {
        Ok(())
    } else {
        Err(tr("Deezer: файл не похож на звук — расшифровка не удалась", "Deezer: file doesn't look like audio — decryption failed").into())
    }
}

fn display(artist: &str, title: &str) -> String {
    match (artist.is_empty(), title.is_empty()) {
        (false, false) => format!("{artist} — {title}"),
        (true, false) => title.to_string(),
        (false, true) => artist.to_string(),
        (true, true) => tr("трек", "track").into(),
    }
}

/// Куда писать: у файла расширение ставится по формату; папка — «Исполнитель - Название».
fn target_path(target: &Path, artist: &str, title: &str) -> PathBuf {
    if target.is_dir() {
        let mut name = format!("{artist} - {title}");
        if name.trim().chars().all(|c| c == '-' || c.is_whitespace()) {
            name = "track".into();
        }
        target.join(safe_name(&name))
    } else {
        target.to_path_buf()
    }
}

/// Имя файла без запрещённых знаков.
fn safe_name(name: &str) -> String {
    let collapsed: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let joined = collapsed.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed: &str = joined.trim_matches(|c: char| c == '.' || c == ' ');
    let mut s: String = trimmed.chars().take(180).collect();
    if s.trim().is_empty() {
        s = "track".into();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- MD5 и ключ трека ----------

    /// Векторы RFC 1321.
    #[test]
    fn md5_rfc1321_vectors() {
        let cases: [(&str, &str); 7] = [
            ("", "d41d8cd98f00b204e9800998ecf8427e"),
            ("a", "0cc175b9c0f1b6a831c399e269772661"),
            ("abc", "900150983cd24fb0d6963f7d28e17f72"),
            ("message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
            (
                "abcdefghijklmnopqrstuvwxyz",
                "c3fcd3d76192e4007dfb496cca67e13b",
            ),
            (
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
                "d174ab98d277d9f5a5611c2c9f419d9f",
            ),
            (
                "12345678901234567890123456789012345678901234567890123456789012345678901234567890",
                "57edf4a22be3c955ac49da2e2107b67a",
            ),
        ];
        for (text, want) in cases {
            assert_eq!(crypto::hex(&crypto::md5(text.as_bytes())), want, "{text}");
        }
    }

    /// Ключ трека сверён с независимым расчётом (MD5 + xor с секретом).
    #[test]
    fn track_key_known_answers() {
        let cases: [(i64, [u8; 16]); 4] = [
            (
                3135556,
                [
                    0x6c, 0x6c, 0x66, 0x6b, 0x39, 0x66, 0x2c, 0x37, 0x65, 0x25, 0x75, 0x60, 0x3c,
                    0x64, 0x34, 0x39,
                ],
            ),
            (
                0,
                [
                    0x32, 0x64, 0x63, 0x3f, 0x63, 0x6e, 0x29, 0x6e, 0x6f, 0x76, 0x2a, 0x64, 0x39,
                    0x6f, 0x60, 0x36,
                ],
            ),
            (
                -100,
                [
                    0x3b, 0x6f, 0x3f, 0x68, 0x69, 0x6b, 0x77, 0x67, 0x65, 0x25, 0x27, 0x6a, 0x69,
                    0x3a, 0x35, 0x6e,
                ],
            ),
            (
                777,
                [
                    0x60, 0x63, 0x35, 0x69, 0x30, 0x62, 0x27, 0x37, 0x6d, 0x26, 0x26, 0x61, 0x6e,
                    0x3d, 0x62, 0x30,
                ],
            ),
        ];
        for (id, want) in cases {
            assert_eq!(track_key(id), want, "sng_id {id}");
        }
    }

    // ---------- Blowfish ----------

    /// Стандартные векторы алгоритма (Шнайер) — если хоть один элемент таблицы сбит, упадут.
    #[test]
    fn blowfish_known_answers() {
        let bf = crypto::Blowfish::new(&[0u8; 8]);
        let (mut l, mut r) = (0u32, 0u32);
        bf.encrypt_block(&mut l, &mut r);
        assert_eq!((l, r), (0x4ef99745, 0x6198dd78));
        bf.decrypt_block(&mut l, &mut r);
        assert_eq!((l, r), (0, 0));

        let bf = crypto::Blowfish::new(&[0xffu8; 8]);
        let (mut l, mut r) = (0xffffffffu32, 0xffffffffu32);
        bf.encrypt_block(&mut l, &mut r);
        assert_eq!((l, r), (0x51866fd5, 0xb85ecb8a));

        // P-массив и S-блоки начинаются с одних и тех же знаков π
        assert_eq!(crypto::consts::P[0], 0x243f_6a88);
        assert_eq!(crypto::consts::S[0][0], 0xd131_0ba6);
        assert_eq!(crypto::consts::S[3][255], 0x3ac3_72e6);
    }

    #[test]
    fn cbc_roundtrip() {
        for len in [8usize, 16, 24, 2048] {
            let key = track_key(len as i64);
            let data: Vec<u8> = (0..len).map(|i| (i * 31 % 253) as u8).collect();
            let mut enc = data.clone();
            crypto::cbc_encrypt(&key, &CHUNK_IV, &mut enc);
            assert_ne!(enc, data, "длина {len}");
            crypto::cbc_decrypt(&key, &CHUNK_IV, &mut enc);
            assert_eq!(enc, data, "длина {len}");
        }
    }

    // ---------- расшифровка потока ----------

    /// «Сервер» шифрует каждый третий кусок по 2048, «клиент» расшифровывает — круг сходится.
    #[test]
    fn stripe_roundtrip() {
        let key = track_key(3135556);
        let mut plain = Vec::new();
        let mut stream = Vec::new();
        for i in 0..7 {
            let len = if i == 6 { 1000 } else { CHUNK };
            let chunk: Vec<u8> = (0..len).map(|j| ((i * 37 + j) % 251) as u8).collect();
            plain.extend_from_slice(&chunk);
            let mut c = chunk.clone();
            if i % 3 == 0 && c.len() == CHUNK {
                crypto::cbc_encrypt(&key, &CHUNK_IV, &mut c);
            }
            stream.extend_from_slice(&c);
        }
        assert_ne!(plain, stream);
        let mut dec = StreamDecryptor::new(key);
        let mut out = Vec::new();
        for piece in stream.chunks(CHUNK) {
            let mut p = piece.to_vec();
            dec.chunk(&mut p);
            out.extend_from_slice(&p);
        }
        assert_eq!(out, plain);
    }

    /// Частичный последний кусок на «шифровом» месте остаётся открытым.
    #[test]
    fn stripe_skips_short_final_chunk() {
        let key = track_key(7);
        let mut data = vec![0u8; CHUNK - 8];
        for (i, x) in data.iter_mut().enumerate() {
            *x = (i % 251) as u8;
        }
        let before = data.clone();
        StreamDecryptor::new(key).chunk(&mut data);
        assert_eq!(data, before);
    }

    // ---------- ARL ----------

    #[test]
    fn arl_shape_and_extraction() {
        assert!(is_arl(&"a".repeat(192)));
        assert!(is_arl(&"F".repeat(192)));
        assert!(!is_arl(&"a".repeat(191)));
        assert!(!is_arl(&"a".repeat(193)));
        assert!(!is_arl(&"g".repeat(192)));
        assert!(!is_arl(""));

        let a = "a".repeat(192);
        let b = "f".repeat(192);
        let text = format!(
            "текст <code>{}</code> …\n* токен: {a}\n- короткий: {}\n- длинный: {}\n- не hex: {}\n\"arl\": \"{a}\"",
            b.to_uppercase(),
            "9".repeat(191),
            "3".repeat(193),
            "g".repeat(192),
        );
        assert_eq!(extract_arls(&text), vec![b, a]);
    }

    #[test]
    fn arl_from_json_feed() {
        let a = "5".repeat(192);
        let feed = format!(
            "{{\"arls\":[{{\"arl\":\"{a}\"}},\"garbage\",{{\"x\":\"{}\"}}]}}",
            "c".repeat(64)
        );
        assert_eq!(extract_arls(&feed), vec![a]);
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vgd-dz-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    impl ArlPool {
        /// Тестовый токен: сразу проверенный (без сети).
        fn seed(&self, arl: &str, lossless: bool) {
            let mut entries = self.lock();
            if entries.iter().any(|e| e.arl == arl) {
                return;
            }
            entries.push(Entry {
                arl: arl.into(),
                added: now(),
                last_checked: now(),
                lossless,
                country: "RU".into(),
                api_token: "tok".into(),
                license_token: "lic".into(),
            });
            self.save(&entries);
        }
    }

    /// Первый токен умер — пул переходит на следующий и выбрасывает мёртвый.
    #[test]
    fn pool_failover_and_eviction() {
        let dir = temp_dir("failover");
        let pool = ArlPool::with_cache_dir(&dir);
        let a = "a".repeat(192);
        let b = "b".repeat(192);
        pool.seed(&a, true);
        pool.seed(&b, true);
        let mut used: Vec<char> = Vec::new();
        let r = pool.try_each(true, |c| {
            used.push(c.arl.chars().next().unwrap());
            if c.arl.starts_with('a') {
                Failover::Dead("QuotaExceeded".into())
            } else {
                Failover::Ok(7u32)
            }
        });
        assert_eq!(r.unwrap(), 7);
        assert_eq!(used, vec!['a', 'b']);
        // мёртвый токен выброшен из пула и из файла кеша
        assert!(pool.credentials(false).unwrap().iter().all(|c| c.arl != a));
        let text = std::fs::read_to_string(dir.join("deezer_arls.json")).unwrap();
        assert!(!text.contains(&a) && text.contains(&b));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Умеющие lossless идут первыми.
    #[test]
    fn pool_ranks_lossless_first() {
        let dir = temp_dir("rank");
        let pool = ArlPool::with_cache_dir(&dir);
        let free = "c".repeat(192);
        let pro = "d".repeat(192);
        pool.seed(&free, false);
        pool.seed(&pro, true);
        let creds = pool.credentials(true).unwrap();
        assert_eq!(creds.len(), 2);
        assert_eq!(creds[0].arl, pro);
        assert_eq!(creds[1].arl, free);
        assert!(creds[0].lossless && !creds[1].lossless);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Кеш переживает «перезапуск»: новый пул читает файл старого.
    #[test]
    fn pool_cache_survives_restart() {
        let dir = temp_dir("cache");
        {
            let pool = ArlPool::with_cache_dir(&dir);
            let e = "e".repeat(192);
            pool.seed(&e, true);
        }
        let pool2 = ArlPool::with_cache_dir(&dir);
        assert_eq!(pool2.count(), 1);
        let creds = pool2.credentials(false).unwrap();
        assert_eq!(creds.len(), 1);
        assert!(creds[0].lossless);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- прочее ----------

    #[test]
    fn names_and_target() {
        assert_eq!(safe_name("AC/DC: Back in Black?"), "AC DC Back in Black");
        assert_eq!(safe_name("   "), "track");
        let dir = temp_dir("target");
        let p = target_path(&dir, "Daft Punk", "One More Time");
        assert_eq!(p, dir.join("Daft Punk - One More Time"));
        let p = target_path(&dir.join("x"), "a", "b");
        assert_eq!(p, dir.join("x"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

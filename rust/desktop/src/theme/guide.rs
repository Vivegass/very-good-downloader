//! Инструкция «КАК СДЕЛАТЬ ТЕМУ.html» с картинками — встроена в программу и кладётся в папку тем
//! (при запуске окна и по кнопке «папка тем»). Обновляется, если версия в программе новее;
//! файлы тем пользователя не трогаются — пишутся только файлы инструкции.
//!
//! Исходники — `rust/assets/theme-guide/`, список файлов — `guide_files.rs` (собирается скриптом вместе со скриншотами).

use std::path::Path;
/// Версия инструкции: увеличить, когда меняются её файлы.
pub const VERSION: &str = "2";
/// Папка с картинками внутри папки тем (имя на диске не переводим: старые папки должны читаться).
pub const DIR: &str = "инструкция";
pub const HTML: &str = "КАК СДЕЛАТЬ ТЕМУ.html";
const MARKER: &str = "версия.txt";

include!("guide_files.rs");

/// Положить инструкцию в папку тем, если её нет или она старее. true — файлы записаны.
pub fn ensure(dir: &Path) -> std::io::Result<bool> {
    let marker = dir.join(DIR).join(MARKER);
    if std::fs::read_to_string(&marker)
        .map(|v| v.trim() == VERSION)
        .unwrap_or(false)
        && dir.join(HTML).is_file()
    {
        return Ok(false);
    }
    for (rel, bytes) in FILES {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(p, bytes)?;
    }
    std::fs::write(marker, VERSION)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_guide_once_and_keeps_user_files() {
        let dir = std::env::temp_dir().join(format!("vgd-guide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("моя.json"), "{}").unwrap();
        assert!(ensure(&dir).unwrap());
        assert!(dir.join(HTML).is_file());
        assert!(FILES.iter().all(|(rel, _)| dir.join(rel).is_file()));
        assert!(!ensure(&dir).unwrap(), "второй раз — ничего не пишется");
        // версия старее — обновляется, тема пользователя на месте
        std::fs::write(dir.join(DIR).join(MARKER), "0").unwrap();
        assert!(ensure(&dir).unwrap());
        assert_eq!(std::fs::read_to_string(dir.join("моя.json")).unwrap(), "{}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn html_links_only_existing_images() {
        let html = FILES
            .iter()
            .find(|(r, _)| *r == HTML)
            .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
            .expect("html");
        for part in html.split("src=\"").skip(1) {
            let src = &part[..part.find('"').unwrap()];
            assert!(
                FILES.iter().any(|(r, _)| r.replace('\\', "/") == src),
                "нет картинки {src}"
            );
        }
    }

    /// Достать JSON из блока инструкции по его id (снимая HTML-экранирование).
    fn example_json(html: &str, id: &str) -> String {
        let marker = format!("id=\"{id}\"");
        let after = &html[html.find(&marker).expect("пример с таким id")..];
        let open = after.find("<code>").expect("открытие code") + "<code>".len();
        let close = after[open..].find("</code>").expect("закрытие code") + open;
        after[open..close]
            .trim()
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    }

    #[test]
    fn theme_v2_guide_examples_load_in() {
        use crate::theme::{
            load_in, DividerStyle, RowStyle, StatusStyle, TextCase, TextureFilter,
        };

        let html = FILES
            .iter()
            .find(|(r, _)| *r == HTML)
            .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
            .expect("html");
        let portal_json = example_json(&html, "guide-portal");
        let pixel_json = example_json(&html, "guide-pixel");
        // каждый пример обязан быть настоящим JSON, а не заглушкой
        serde_json::from_str::<serde_json::Value>(&portal_json).expect("портал: JSON");
        serde_json::from_str::<serde_json::Value>(&pixel_json).expect("пиксель: JSON");

        let dir = std::env::temp_dir().join(format!(
            "vgd-guide-v2-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let portal = dir.join("portal");
        let pixel = dir.join("pixel-rpg");
        std::fs::create_dir_all(portal.join("assets")).unwrap();
        std::fs::write(portal.join("theme.json"), &portal_json).unwrap();
        // пиксельному примеру нужны файлы, на которые он ссылается
        for rel in [
            "assets/fonts/pixel.ttf",
            "assets/fonts/pixel-bold.ttf",
            "assets/frames/card.png",
            "assets/art/mascot.png",
            "assets/art/ornament.png",
            "assets/art/divider.png",
        ] {
            let path = pixel.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"test placeholder").unwrap();
        }
        std::fs::write(pixel.join("theme.json"), &pixel_json).unwrap();

        let portal = load_in(&dir, "pack:portal").expect("пример «портал» загружается");
        let pixel = load_in(&dir, "pack:pixel-rpg").expect("пример «пиксель» загружается");

        let pv2 = portal
            .theme
            .desktop_v2
            .as_ref()
            .expect("у портала есть desktop_v2");
        assert_eq!(
            pv2.typography.as_ref().and_then(|t| t.text_case),
            Some(TextCase::Sentence),
            "регистр подписей"
        );
        assert_eq!(
            pv2.controls.as_ref().and_then(|c| c.status_style),
            Some(StatusStyle::Pill),
            "статусы-плашки"
        );
        assert_eq!(
            pv2.rows.as_ref().and_then(|r| r.row_style),
            Some(RowStyle::Card),
            "строки-карточки"
        );
        assert_eq!(
            pv2.window_background
                .as_ref()
                .and_then(|w| w.gradient.as_ref())
                .and_then(|g| g.colors.as_ref())
                .map(Vec::len),
            Some(3),
            "градиент из трёх цветов"
        );
        assert!(
            pv2.surfaces
                .as_ref()
                .and_then(|s| s.card.as_ref())
                .and_then(|c| c.shadow.as_ref())
                .is_some(),
            "тень карточки"
        );

        let xv2 = pixel
            .theme
            .desktop_v2
            .as_ref()
            .expect("у пикселя есть desktop_v2");
        assert_eq!(
            xv2.typography.as_ref().and_then(|t| t.pixel_snap),
            Some(true),
            "pixel_snap"
        );
        assert_eq!(
            xv2.assets.as_ref().and_then(|a| a.texture_filter),
            Some(TextureFilter::Nearest),
            "nearest"
        );
        assert_eq!(
            xv2.assets
                .as_ref()
                .and_then(|a| a.header_mascot.as_ref())
                .map(|p| p.as_str()),
            Some("art/mascot.png"),
            "спрайт шапки"
        );
        assert_eq!(
            xv2.dividers.as_ref().and_then(|d| d.divider_style),
            Some(DividerStyle::Ornament),
            "разделитель-орнамент"
        );
        let slice = xv2
            .surfaces
            .as_ref()
            .and_then(|s| s.card.as_ref())
            .and_then(|c| c.frame_9slice.as_ref())
            .expect("9-slice карточки");
        assert_eq!(slice.insets, Some([8, 8, 8, 8]), "отступы TRBL");
        assert_eq!(slice.scale, Some(2.0), "масштаб 9-slice");

        // примеры разные: ключи одного не могут молча игнорироваться в другом
        assert_ne!(
            pv2.typography.as_ref().and_then(|t| t.text_case),
            xv2.typography.as_ref().and_then(|t| t.text_case),
        );
        assert_ne!(
            pv2.assets.as_ref().and_then(|a| a.texture_filter),
            xv2.assets.as_ref().and_then(|a| a.texture_filter),
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}

// SoundCloud: кнопка ↓ в ряду «Like / Repost / Share / Copy Link» — у страницы трека/плейлиста,
// у каждого трека в списках и в ленте. Звук программа берёт прямо с SoundCloud.
// Витринные разделы (stream, feed, you, charts, search, discover…) без трека кнопок не получают
// и в программу не отправляются — только карточки со своим permalink.
//
// Если на странице в гидратации (`__sc_hydration`) у трека есть открытое превью
// (`preview_mp3_128_url` или `media.transcodings` progressive/snipped), оно уходит
// в программу полем `preview_url` элемента vgdlist: это готовый эталон для сверки
// по звуку (шаг 1 каскада fingerprint), когда FLAC придётся искать в других местах.
// Нет превью в гидратации — как раньше, просто ссылка: программа развернёт её сама,
// а эталон при необходимости доберёт лениво нативным потоком SoundCloud.

(() => {
  const clean = (href) => {
    try {
      const u = new URL(href, location.origin);
      return u.origin + u.pathname;
    } catch {
      return href;
    }
  };

  /** Витринные разделы SoundCloud (нет трека/сета/профиля): кнопку на самой странице
   *  не рисуем и её URL в программу не отправляем — только карточки со своим permalink. */
  function isShowcase() {
    const first = (location.pathname || "").split("?")[0].split("/").filter(Boolean)[0] || "";
    return (
      !first ||
      ["discover", "stream", "feed", "you", "charts", "search", "settings", "messages", "notifications", "upload", "pro", "pages"].includes(first.toLowerCase())
    );
  }

  /** Ссылка для группы кнопок: трек в списке, элемент ленты или сама страница. */
  function urlFor(group) {
    const item = group.closest(".trackList__item, .soundList__item, .searchList__item, .compactTrackList__item, .systemPlaylistTrackList__item");
    if (item) {
      const a =
        item.querySelector("a.trackItem__trackTitle, a.soundTitle__title, a.compactTrackListItem__trackTitle") ||
        item.querySelector("a[href*='/'][href]:not([href='']):not([href^='http'])");
      if (a) return clean(a.getAttribute("href"));
    }
    // Ссылка страницы — только если это страница трека/сета/профиля; витрину не отправляем.
    return isShowcase() ? null : clean(location.href);
  }

  // ---------- гидратация страницы: превью треков без лишних запросов ----------

  /** Данные `__sc_hydration`: в MAIN-мире — `window.__sc_hydration`, из content
   *  script виден скрипт страницы с той же JSON-строкой (её и разбираем). */
  function hydrationData() {
    try {
      if (window.__sc_hydration) return window.__sc_hydration;
    } catch {}
    const el = [...document.querySelectorAll("script")].find(
      (s) => /hydration/i.test(s.id || "") && s.textContent && s.textContent.trim().length > 2
    );
    if (!el) return null;
    try {
      return JSON.parse(el.textContent.trim());
    } catch {
      return null;
    }
  }

  /** Обход JSON гидратации с колбэком на каждом объекте (глубина — разумная). */
  function walk(node, fn, depth) {
    if (!node || typeof node !== "object" || depth > 14) return;
    if (!Array.isArray(node)) fn(node);
    const vals = Array.isArray(node) ? node : Object.values(node);
    for (const v of vals) walk(v, fn, depth + 1);
  }

  /** Прямое превью трека: сначала `preview_mp3_128_url`, затем transcodings —
   *  snipped (короткий отрывок), затем progressive, затем любой URL транскодинга. */
  function previewOf(track) {
    const direct = track.preview_mp3_128_url || track.preview_url;
    if (typeof direct === "string" && direct.startsWith("http")) return direct;
    const list = track.media && Array.isArray(track.media.transcodings) ? track.media.transcodings : [];
    const pick =
      list.find((t) => t && t.snipped && t.url) ||
      list.find((t) => t && t.format && t.format.protocol === "progressive" && t.url) ||
      list.find((t) => t && t.url);
    return pick && typeof pick.url === "string" && pick.url.startsWith("http") ? pick.url : undefined;
  }

  /** Похож ли объект гидратации на трек (а не на плейлист/пользователя): есть
   *  медиа или превью, название и ссылка/автор; плейлисты — контейнеры, не треки. */
  function isTrackObj(o) {
    if (!o || Array.isArray(o) || Array.isArray(o.tracks)) return false;
    const hasMedia = (o.media && Array.isArray(o.media.transcodings)) || o.preview_mp3_128_url || o.preview_url;
    return !!hasMedia && !!(o.title || o.permalink_url);
  }

  /** Объект гидратации → элемент vgdlist (поля, которые читает ядро: id, title,
   *  artist, duration, cover, url, preview_url). Duration в API — миллисекунды. */
  function trackPayload(t, fallbackUrl) {
    const url = clean(t.permalink_url || t.permalink || fallbackUrl || "");
    const title = (t.title || "").trim();
    if (!title && !url) return null;
    const rawDur = +t.duration || 0;
    const duration = rawDur > 6000 ? Math.round(rawDur / 1000) : rawDur || undefined;
    const cover = (t.artwork_url || "").replace("-large", "-t500x500");
    return {
      id: t.id != null ? String(t.id) : url,
      title,
      artist: (t.user && (t.user.username || t.user.permalink)) || t.username || "",
      duration,
      cover: cover.startsWith("http") ? cover : undefined,
      url: url.startsWith("http") ? url : undefined,
      preview_url: previewOf(t),
    };
  }

  /** Все треки гидратации страницы (без дублей по URL/id). */
  function hydrationTracks(data) {
    const out = [];
    const seen = new Set();
    walk(data, (o) => {
      if (!isTrackObj(o)) return;
      const p = trackPayload(o);
      if (!p || !(p.title || p.url)) return;
      const k = (p.url || p.id || "").toLowerCase();
      if (k && !seen.has(k)) {
        seen.add(k);
        out.push(p);
      }
    }, 0);
    return out;
  }

  /** Плейлист из гидратации целиком — только если число его треков заведомо
   *  совпадает с `track_count` (иначе страница показала лишь первую порцию и
   *  лучше отдать список программе по ссылке, где yt-dlp развернёт его весь). */
  function hydrationPlaylist(data) {
    let found = null;
    walk(data, (o) => {
      if (found) return;
      const total = o.track_count != null ? o.track_count : o.tracks_count;
      if (Array.isArray(o.tracks) && o.tracks.length && total != null && o.tracks[0] && typeof o.tracks[0] === "object") {
        const tracks = o.tracks.map((t) => (t && typeof t === "object" ? trackPayload(t) : null)).filter(Boolean);
        if (tracks.length >= total && tracks.length) found = { tracks: tracks.slice(0, total), title: o.title || "" };
      }
    }, 0);
    return found;
  }

  /** Отправка кнопки: превью из гидратации в `preview_url`, нет его — прежний URL. */
  function send(group, btn) {
    const url = urlFor(group);
    if (!url) return; // витрина — отправлять нечего
    const isSet = /\/sets\//.test(url);
    const data = hydrationData();
    if (data) {
      if (isSet) {
        const pl = hydrationPlaylist(data);
        if (pl) {
          return VGD.sendTracks(pl.title || "SoundCloud", "SoundCloud", pl.tracks, btn);
        }
      } else {
        const same = (a, b) => clean(a).replace(/\/$/, "") === clean(b).replace(/\/$/, "");
        const tracks = hydrationTracks(data);
        const t = tracks.find((x) => x.url && same(x.url, url)) || null;
        if (t && t.preview_url) {
          return VGD.sendTracks(t.title || url, "SoundCloud", [{ ...t, url: t.url || url }], btn);
        }
      }
    }
    VGD.sendUrl(url, btn, isSet ? VGD.t("плейлист", "playlist") : VGD.t("трек", "track"));
  }

  function place() {
    document.querySelectorAll(".soundActions .sc-button-group").forEach((g) => {
      if (g.querySelector(".vgd-sc")) return;
      const url = urlFor(g);
      if (!url) return; // витрина без карточки трека — кнопка не нужна
      const size = g.classList.contains("sc-button-group-medium") ? "sc-button-medium" : "sc-button-small";
      const isSet = /\/sets\//.test(url);
      const b = VGD.button(`vgd-sc sc-button sc-button-secondary sc-button-icon ${size}`, isSet ? VGD.t("Скачать плейлист в Very Good Downloader", "Download playlist with Very Good Downloader") : VGD.t("Скачать в Very Good Downloader", "Download with Very Good Downloader"), (btn) =>
        send(g, btn)
      );
      const copy = g.querySelector(".sc-button-copylink, .sc-button-share");
      if (copy) copy.insertAdjacentElement("afterend", b);
      else g.appendChild(b);
    });
  }

  VGD.every(place);
})();

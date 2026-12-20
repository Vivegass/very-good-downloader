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
  function urlFor(group, raw = false) {
    const item = group.closest(".trackList__item, .soundList__item, .searchList__item, .compactTrackList__item, .systemPlaylistTrackList__item");
    if (item) {
      const a =
        item.querySelector("a.trackItem__trackTitle, a.soundTitle__title, a.compactTrackListItem__trackTitle") ||
        item.querySelector("a[href*='/'][href]:not([href='']):not([href^='http'])");
      if (a) return raw ? a.getAttribute("href") : clean(a.getAttribute("href"));
    }
    // Ссылка страницы — только если это страница трека/сета/профиля; витрину не отправляем.
    return isShowcase() ? null : raw ? location.href : clean(location.href);
  }

  // ---------- гидратация страницы: превью треков без лишних запросов ----------

  /** Данные `__sc_hydration`: в MAIN-мире — `window.__sc_hydration`, из content
   *  script виден скрипт страницы с той же JSON-строкой (её и разбираем). */
  function hydrationData() {
    try {
      if (window.__sc_hydration) return window.__sc_hydration;
    } catch {}
    for (const script of document.querySelectorAll("script:not([src])")) {
      const text = script.textContent.trim();
      const match = /^window\.__sc_hydration\s*=\s*(\[.*\]);?$/s.exec(text);
      if (!match && !/hydration/i.test(script.id)) continue;
      try { return JSON.parse(match ? match[1] : text); } catch {}
    }
    return null;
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
    return !!(hasMedia || o.kind === "track") && !!o.title && !!o.permalink_url;
  }

  /** Объект гидратации → элемент vgdlist (поля, которые читает ядро: id, title,
   *  artist, duration, cover, url, preview_url). Duration в API — миллисекунды. */
  // Keep the original URL until the Player branch can check for secret sharing.
  function publicPermalink(href, isSet) {
    if (typeof href !== "string" || !href) return false;
    try {
      const url = new URL(href, location.origin);
      if (url.protocol !== "https:" || url.port || url.username || url.password ||
          !["soundcloud.com", "www.soundcloud.com", "m.soundcloud.com"].includes(url.hostname) ||
          [...url.searchParams.keys()].some(key => key.toLowerCase() === "secret_token")) return false;
      const path = isSet ? /^\/[\w-]+\/sets\/[\w-]+\/?$/ : /^\/[\w-]+\/[\w-]+\/?$/;
      return path.test(url.pathname);
    } catch { return false; }
  }

  function publicMetadata(row, isSet) {
    return row.sharing !== "private" && row.is_private !== true && !row.secret_token &&
      publicPermalink(row.permalink_url, isSet);
  }

  function trackPayload(t, fallbackUrl) {
    const url = t.permalink_url ? clean(t.permalink_url) : fallbackUrl;
    const title = typeof t.title === "string" ? t.title.trim() : "";
    if (!title) return null;
    const durationMs = Number.isSafeInteger(t.duration) && t.duration > 0 ? t.duration : undefined;
    const cover = (t.artwork_url || "").replace("-large", "-t500x500");
    const item = {
      id: t.id != null ? String(t.id) : url,
      title,
      artist: (t.user && (t.user.username || t.user.permalink)) || t.username || "",
      metadata_artist: t.publisher_metadata?.artist,
      durationMs,
      duration: durationMs ? Math.round(durationMs / 1000) : undefined,
      cover: cover.startsWith("http") ? cover : undefined,
      url: url?.startsWith("http") ? url : undefined,
      preview_url: previewOf(t),
    };
    // These are observations for Player only, not part of the old VGD list.
    Object.defineProperty(item, "_playerContext", { value: {
      isrc: t.isrc ?? t.publisher_metadata?.isrc,
      favorite: t.user_favorite === true,
      public: publicMetadata(t, false),
    } });
    return item;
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

  const same = (a, b) => clean(a).replace(/\/$/, "") === clean(b).replace(/\/$/, "");

  function hydrationPlaylist(data, url) {
    let found = null;
    walk(data, (o) => {
      if (found || !Array.isArray(o.tracks) || !o.permalink_url || !same(o.permalink_url, url)) return;
      const tracks = [], positions = [];
      o.tracks.forEach((t, i) => {
        const track = t && trackPayload(t);
        if (track) { tracks.push(track); positions.push(i); }
      });
      const total = o.track_count ?? o.tracks_count;
      const reportedTotal = Number.isSafeInteger(total) && total >= o.tracks.length ? total : undefined;
      if (tracks.length) found = { tracks, positions, reportedTotal, title: o.title, collectionId: o.id == null ? undefined : String(o.id), public: publicMetadata(o, true) };
    }, 0);
    return found;
  }

  function offer(btn, url, list, isSet, permalink) {
    VGD.chooseTarget(btn, target => {
      const { tracks, positions, reportedTotal, collectionId } = list;
      if (target === "vgd" && (isSet ? tracks.length !== reportedTotal : !tracks[0].preview_url)) {
        return VGD.sendUrl(url, btn, isSet ? VGD.t("плейлист", "playlist") : VGD.t("трек", "track"));
      }
      const options = { target, positions, reportedTotal, collectionId };
      let items;
      if (target === "player") {
        options.observedAt = new Date().toISOString();
        options.observedLikes = false;
        if (!publicPermalink(permalink, isSet) || (isSet && !list.public)) {
          return VGD.toast(VGD.t("В Player можно отправлять только открытые ссылки SoundCloud", "Only public SoundCloud links can be sent to Player"), "err");
        }
        options.positions = [];
        items = tracks.flatMap((track, index) => {
          const context = track._playerContext;
          if (!context?.public) return [];
          options.positions.push(positions?.[index] ?? index);
          // Playlist hydration may default user_favorite to false; do not infer
          // a reaction from it, or use track creation as a placement/repost date.
          const liked = !isSet && context?.favorite === true;
          if (liked) options.observedLikes = true;
          return [{ ...track, isrc: context.isrc, affinity: liked ? "like" : undefined }];
        });
        if (!items.length) return VGD.toast(VGD.t("Нет открытых треков для предпросмотра в Player", "No public tracks to preview in Player"), "err");
      } else {
        items = tracks.map(({ metadata_artist, durationMs, ...track }) => track);
      }
      VGD.sendTracks(list.title || "SoundCloud", "SoundCloud", items, btn, undefined, options);
    });
  }

  function send(group, btn) {
    const permalink = urlFor(group, true);
    const url = permalink && clean(permalink);
    if (!url) return; // витрина — отправлять нечего
    const isSet = /\/sets\//.test(url);
    const data = hydrationData();
    if (data) {
      if (isSet) {
        const pl = hydrationPlaylist(data, url);
        if (pl) return offer(btn, url, pl, true, permalink);
      } else {
        const tracks = hydrationTracks(data);
        const t = tracks.find((x) => x.url && same(x.url, url)) || null;
        if (t) return offer(btn, url, { title: t.title, tracks: [t], reportedTotal: 1 }, false, permalink);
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
      const b = VGD.button(`vgd-sc sc-button sc-button-secondary sc-button-icon ${size}`, VGD.t("Передать музыку", "Send music"), (btn) =>
        send(g, btn)
      );
      const copy = g.querySelector(".sc-button-copylink, .sc-button-share");
      if (copy) copy.insertAdjacentElement("afterend", b);
      else g.appendChild(b);
    });
  }

  VGD.every(place);
})();

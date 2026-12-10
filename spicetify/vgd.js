// NAME: Very Good Downloader
// AUTHOR: Very Good Downloader
// DESCRIPTION: Кнопки «скачать» в приложении Spotify: трек, плейлист любой длины, альбом, исполнитель,
// «Любимые треки», текущий трек. Всё уходит в очередь программы Very Good Downloader.
//
// Расширение Spicetify. Список треков собирается внутри клиента (GraphQL / Platform API), поэтому
// ограничения «первые 100 треков» нет. Связь с программой — http://127.0.0.1:38517 (как у расширения
// браузера); если программа закрыта — запускаем её ссылкой vgd:// (в фоне, без окна) и ждём ответа порта.
// Итог («скачано» / ошибка) узнаём по GET /status?t=<номер заявки>.

(async function vgd() {
  // Расширение может загрузиться дважды (поставлено и программой, и из Marketplace, или записано в
  // настройках Spicetify два раза) — тогда кнопок и пунктов меню было бы по две.
  if (window.__vgdLoaded) return;
  window.__vgdLoaded = true;
  while (!window.Spicetify?.showNotification || !Spicetify.Platform || !Spicetify.URI) {
    await new Promise((r) => setTimeout(r, 300));
  }
  const S = Spicetify;
  const APP = "http://127.0.0.1:38517";
  const DOWNLOAD_URL = "https://github.com/Vivegass/very-good-downloader/releases/latest";
  // Язык: поле "lang" из GET /status работающей программы, иначе локаль Spotify/браузера.
  let lang = ((S.Locale && S.Locale.getLocale && S.Locale.getLocale()) || navigator.language || "en")
    .toLowerCase()
    .startsWith("ru")
    ? "ru"
    : "en";
  const t = (ru, en) => (lang === "ru" ? ru : en);
  fetch(APP + "/status", { headers: { "X-VGD": "1" } })
    .then((r) => (r.ok ? r.json() : null))
    .then((j) => {
      if (j && (j.lang === "ru" || j.lang === "en")) lang = j.lang;
    })
    .catch(() => {});
  const NAME = t("Скачать в Very Good Downloader", "Download with Very Good Downloader");
  const PAGE = 50;
  const ROW_SELECTOR = '[data-testid="tracklist-row"], [role="row"][aria-rowindex], .main-trackList-trackListRow';
  const ARROW =
    '<svg role="img" height="16" width="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" ' +
    'stroke-linecap="round" stroke-linejoin="round"><path d="M12 4.5v10m0 0-4-4m4 4 4-4M5.5 19h13"/></svg>';

  const say = (text, err) => S.showNotification(text, !!err, err ? 6000 : 3500);
  const first = (...v) => v.find((x) => typeof x === "string" && x.trim())?.trim() || "";
  const num = (v) => (typeof v === "number" && isFinite(v) ? v : typeof v === "string" && v && isFinite(+v) ? +v : undefined);
  const idOf = (uri) => (uri || "").split(":").pop();
  const typeOf = (uri) => {
    try {
      return S.URI.fromString(uri).type;
    } catch {
      return "";
    }
  };
  const T = S.URI.Type;
  const isTrack = (u) => typeOf(u) === T.TRACK;
  const isPlaylist = (u) => [T.PLAYLIST, T.PLAYLIST_V2].includes(typeOf(u));
  const isAlbum = (u) => typeOf(u) === T.ALBUM;
  const isArtist = (u) => typeOf(u) === T.ARTIST;
  const isLiked = (u) => typeOf(u) === T.COLLECTION || /:collection(:tracks)?$/.test(u || "");
  const artistNames = (items) =>
    (Array.isArray(items) ? items : []).map((a) => first(a?.profile?.name, a?.name, a?.title)).filter(Boolean);
  // Обложка для программы: spotify:image:<hex> → https://i.scdn.co/image/<hex>,
  // мелкие размеры (300px, 64px) заменяем на 640px.
  const coverUrl = (cover) => {
    if (typeof cover !== "string" || !cover.trim()) return undefined;
    let url = cover.trim();
    const m = /^spotify:image:([0-9a-f]{32}(?:[0-9a-f]{8})?)$/i.exec(url);
    if (m) url = "https://i.scdn.co/image/" + m[1];
    if (/^https?:\/\/i\.scdn\.co\/image\//i.test(url)) {
      url = url.replace("ab67616d00001e02", "ab67616d0000b273").replace("ab67616d00004851", "ab67616d0000b273");
    }
    return url;
  };
  const imageSources = (value) => {
    if (Array.isArray(value)) return value.flatMap(imageSources);
    if (typeof value === "string") return [value];
    if (!value || typeof value !== "object") return [];
    if (typeof value.url === "string") return [value];
    return [];
  };
  const bestImage = (...values) => {
    const sources = values.flatMap(imageSources);
    sources.sort((a, b) => (num(b?.maxWidth ?? b?.width) || 0) - (num(a?.maxWidth ?? a?.width) || 0));
    return sources.map((image) => coverUrl(typeof image === "string" ? image : image.url)).find(Boolean);
  };
  const releaseYear = (...values) => {
    for (const value of values) {
      const raw = value?.isoString || value?.date || value?.year || value;
      const match = /^(\d{4})/.exec(String(raw || ""));
      if (match) return +match[1];
    }
    return undefined;
  };
  const trackNumber = (value) => {
    const n = num(value?.trackNumber ?? value?.track_number);
    return Number.isInteger(n) && n > 0 ? n : undefined;
  };
  const isrcOf = (value) => first(value?.externalIds?.isrc, value?.external_ids?.isrc, value?.isrc);
  const albumCover = (trackData, albumData) =>
    bestImage(trackData?.visualIdentity?.image, trackData?.coverArt?.sources, trackData?.albumOfTrack?.coverArt?.sources,
      trackData?.album?.images, albumData?.visualIdentity?.image, albumData?.coverArt?.sources, albumData?.images);

  // spotify:local:artist:album:title:seconds — метаданные могут быть только в самом URI.
  const localMetadata = (uri) => {
    if (!/^spotify:local:/i.test(uri || "")) return {};
    const parts = uri.split(":").slice(2);
    const decode = (value) => {
      try {
        return decodeURIComponent(value || "");
      } catch {
        return value || "";
      }
    };
    const seconds = num(parts[3]);
    return {
      artist: decode(parts[0]),
      album: decode(parts[1]),
      title: decode(parts[2]),
      ms: seconds === undefined ? undefined : seconds * 1000,
    };
  };

  /** Трек в формате списка программы (как у расширения браузера). */
  const track = (uri, title, artist, album, ms, cover, idx, preview, extra = {}) =>
    title ? { id: /^spotify:track:/i.test(uri || "") ? idOf(uri) : "", title, artist: artist || "", album: album || "", duration: ms ? Math.round(ms / 1000) : undefined, cover: coverUrl(cover), idx, preview_url: typeof preview === "string" && preview.startsWith("http") ? preview : undefined, year: releaseYear(extra.releaseDate, extra.release_date, extra.year), track_number: trackNumber(extra), isrc: isrcOf(extra) || undefined } : null;

  // ---------- связь с программой ----------

  async function post(body) {
    const r = await fetch(APP + "/add", {
      method: "POST",
      headers: { "X-VGD": "1", "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    if (!r.ok) throw new Error("HTTP " + r.status);
    return r.json();
  }

  async function alive() {
    try {
      const c = new AbortController();
      setTimeout(() => c.abort(), 1500);
      return (await fetch(APP + "/ping", { headers: { "X-VGD": "1" }, signal: c.signal })).ok;
    } catch {
      return false;
    }
  }

  /** Программа закрыта — запускаем её через протокол vgd:// (она стартует в фоне, без окна)
   *  и ждём, пока ответит порт: обычно это доли секунды, ждём не больше 12 с. */
  async function launch() {
    say(t("Запускаю Very Good Downloader в фоне…", "Starting Very Good Downloader in the background…"));
    const open = (fn) => {
      try {
        fn();
      } catch {}
    };
    // Какой способ сработает в клиенте Spotify, зависит от версии — пробуем все (вторая копия программы
    // не откроется: лишние запуски просто отдают ссылки первой и выходят).
    open(() => {
      const a = document.createElement("a");
      a.href = "vgd://add";
      a.style.display = "none";
      document.body.appendChild(a);
      a.click();
      setTimeout(() => a.remove(), 1000);
    });
    open(() => {
      const f = document.createElement("iframe");
      f.style.display = "none";
      f.src = "vgd://add";
      document.body.appendChild(f);
      setTimeout(() => f.remove(), 5000);
    });
    open(() => window.open("vgd://add"));
    for (let i = 0; i < 40; i++) {
      await new Promise((r) => setTimeout(r, 300));
      if (await alive()) return true;
    }
    return false;
  }

  async function status(ticket) {
    try {
      const r = await fetch(APP + "/status?t=" + ticket, { headers: { "X-VGD": "1" } });
      return r.ok ? await r.json() : null;
    } catch {
      return null;
    }
  }

  /** Следим за заявкой, пока не скачается (до 3 часов), и сообщаем итог. */
  async function watch(ticket, what) {
    const end = Date.now() + 3 * 3600 * 1000;
    let misses = 0;
    while (Date.now() < end) {
      await new Promise((r) => setTimeout(r, 3000));
      const s = await status(ticket);
      if (!s || s.state === "unknown") {
        // Программу закрыли — молча перестаём следить.
        if (++misses >= 5) return;
        continue;
      }
      misses = 0;
      if (s.state === "done") return say(`${what} — ${t("скачано ✓", "downloaded ✓")}` + (s.text ? " (" + s.text + ")" : ""));
      if (s.state === "error") return say(`${what} — ${t("не скачалось: ", "download failed: ")}` + (s.text || t("ошибка", "Error")), true);
    }
  }

  function openDownloadPage() {
    say(t("Very Good Downloader не установлен или не запустился — открываю страницу установки", "Very Good Downloader isn't installed or didn't start — opening the install page"), true);
    let opened = false;
    try {
      const w = window.open(DOWNLOAD_URL, "_blank", "noopener,noreferrer");
      if (w) {
        w.opener = null;
        opened = true;
      }
    } catch {}
    // В некоторых версиях CEF window.open заблокирован: обычная внешняя ссылка всё ещё сработает.
    if (opened) return;
    const a = document.createElement("a");
    a.href = DOWNLOAD_URL;
    a.target = "_blank";
    a.rel = "noopener noreferrer";
    a.style.display = "none";
    document.body.appendChild(a);
    a.click();
    setTimeout(() => a.remove(), 1000);
  }

  async function send(body, what) {
    try {
      if (!(await alive()) && !(await launch())) {
        openDownloadPage();
        return;
      }
      const r = await post(body);
      say(`${what} — ${t("в очереди Very Good Downloader", "queued in Very Good Downloader")}`);
      if (r?.ticket) watch(r.ticket, what);
    } catch (e) {
      say(t("Не удалось отправить в программу: ", "Couldn't send to the app: ") + (e?.message || e), true);
    }
  }

  const sendList = (name, tracks, what) => {
    const list = tracks.filter(Boolean);
    if (!list.length) return say(t("Не нашёл треков для скачивания", "No tracks found to download"), true);
    return send({ name, service: "Spotify", tracks: list }, `${what}: ${list.length} трек(ов)`);
  };

  // ---------- сведения о треках ----------

  const gql = (name, vars) => {
    const def = S.GraphQL?.Definitions?.[name];
    if (!def) return Promise.reject(new Error("нет " + name));
    return S.GraphQL.Request(def, { locale: S.Locale?.getLocale?.() || "", ...vars });
  };

  /** Один трек: из плеера (если играет), иначе GraphQL, иначе Web API клиента. */
  async function trackInfo(uri) {
    const it = S.Player?.data?.item;
    if (it?.uri === uri) {
      const m = it.metadata || {};
      return track(uri, first(it.name, m.title), artistNames(it.artists).join(", ") || m.artist_name, first(it.album?.name, m.album_title),
        it.duration?.milliseconds || num(m.duration), bestImage(it.album?.visualIdentity?.image, it.album?.coverArt?.sources, it.album?.images, m.image_xlarge_url, m.image_large_url, m.image_url), undefined,
        first(m.preview_url, it.preview_url, it.preview?.url), {
          ...(it.album || {}), ...m, trackNumber: it.trackNumber ?? m.track_number,
          externalIds: it.externalIds || m.externalIds, releaseDate: it.album?.releaseDate || m.releaseDate,
        });
    }
    try {
      const r = await gql("getTrack", { uri });
      const t = r?.data?.trackUnion;
      if (t?.name) {
        return track(uri, t.name, artistNames(t.firstArtist?.items?.concat(t.otherArtists?.items || []) || t.artists?.items).join(", "),
          t.albumOfTrack?.name, t.duration?.totalMilliseconds, albumCover(t), undefined,
          first(t.preview?.url, t.previewUrl, t.preview_url, t.audioPreview?.url), {
            ...t, ...(t.albumOfTrack || {}), releaseDate: t.albumOfTrack?.date || t.albumOfTrack?.releaseDate,
          });
      }
    } catch {}
    const t = await S.CosmosAsync.get("https://api.spotify.com/v1/tracks/" + idOf(uri));
    return track(uri, t?.name, artistNames(t?.artists).join(", "), t?.album?.name, t?.duration_ms, albumCover(t), undefined,
      first(t?.preview_url, t?.preview?.url, t?.audioPreview?.url), { ...t, ...(t?.album || {}) });
  }

  async function tracksInfo(uris) {
    const out = [];
    // Web API: по 50 за раз — быстро для многих выделенных треков.
    for (let i = 0; i < uris.length; i += 50) {
      const part = uris.slice(i, i + 50);
      try {
        const r = await S.CosmosAsync.get("https://api.spotify.com/v1/tracks?ids=" + part.map(idOf).join(","));
        r.tracks.forEach((t, k) =>
          out.push(t && track(part[k], t.name, artistNames(t.artists).join(", "), t.album?.name, t.duration_ms, albumCover(t), undefined,
            first(t.preview_url, t.preview?.url), { ...t, ...(t.album || {}) })));
      } catch {
        for (const u of part) out.push(await trackInfo(u).catch(() => null));
      }
    }
    return out;
  }

  /** Плейлист целиком: GraphQL постранично → Platform PlaylistAPI → Web API. */
  async function playlist(uri) {
    try {
      const tracks = [];
      let name = "", offset = 0, total;
      while (total === undefined || offset < total) {
        const r = await gql("fetchPlaylistContents", { uri, offset, limit: PAGE });
        if (r?.errors) throw new Error("GraphQL");
        const c = r?.data?.playlistV2?.content;
        const items = c?.items || [];
        // Общий размер читаем из сырого ответа до отбрасывания элементов без названия.
        total = c?.unfilteredTotalLength ?? c?.totalLength ?? c?.totalCount ?? (offset + items.length);
        for (const [itemIndex, it] of items.entries()) {
          const d = it?.itemV2?.data || it?.itemV3?.data;
          const local = localMetadata(d?.uri);
          const title = first(d?.name, d?.identityTrait?.name, local.title);
          const item = track(d?.uri, title,
            first(artistNames(d?.artists?.items || d?.identityTrait?.contributors?.items).join(", "), local.artist),
            first(d?.albumOfTrack?.name, d?.identityTrait?.contentHierarchyParent?.identityTrait?.name, local.album),
            d?.trackDuration?.totalMilliseconds ?? d?.duration?.totalMilliseconds ?? local.ms,
            albumCover(d), offset + itemIndex + 1,
            // Отрывок трека, если GraphQL его отдал (иначе доберёт программа в music.rs::spotify_list_backfill).
            first(d?.preview?.url, d?.previewUrl, d?.preview_url, d?.audioPreview?.url), {
              ...d, ...(d?.albumOfTrack || {}), releaseDate: d?.albumOfTrack?.date || d?.albumOfTrack?.releaseDate,
            });
          if (item) tracks.push(item);
        }
        if (!items.length) break;
        offset += items.length;
      }
      if (offset === 0) throw new Error("пусто");
      try {
        name = (await gql("fetchPlaylistMetadata", { uri }))?.data?.playlistV2?.name || "";
      } catch {}
      return { name: name || (await playlistName(uri)), tracks, total: total ?? tracks.length };
    } catch {}
    const api = S.Platform.PlaylistAPI;
    if (api?.getContents) {
      try {
        const meta = api.getMetadata ? await api.getMetadata(uri).catch(() => null) : null;
        const c = await api.getContents(uri, { limit: 100000, offset: 0 });
        const total = c?.unfilteredTotalLength ?? c?.totalLength ?? c?.totalCount ?? c?.total ?? (c?.items || []).length;
        const tracks = (c?.items || [])
          .map((i, k) => {
            const local = localMetadata(i?.uri);
            return track(i?.uri, first(i?.name, local.title),
              first(artistNames(i?.artists).join(", "), local.artist), first(i?.album?.name, local.album),
              i?.duration?.milliseconds ?? i?.duration_ms ?? local.ms, albumCover(i), k + 1,
              first(i?.preview?.url, i?.preview_url, i?.audioPreview?.url), { ...i, ...(i?.album || {}) });
          })
          .filter(Boolean);
        if (tracks.length) return { name: meta?.name || (await playlistName(uri)), tracks, total };
      } catch {}
    }
    // Последний вариант — Web API от имени клиента (по 100, сколько угодно страниц).
    const tracks = [];
    let url = `https://api.spotify.com/v1/playlists/${idOf(uri)}/tracks?limit=100`;
    let offset = 0, total = 0;
    while (url) {
      const r = await S.CosmosAsync.get(url);
      const items = r?.items || [];
      total = r?.total ?? total;
      for (const [itemIndex, it] of items.entries()) {
        const t = it?.track;
        const local = localMetadata(t?.uri);
        const item = track(t?.uri, first(t?.name, local.title),
          first(artistNames(t?.artists).join(", "), local.artist), first(t?.album?.name, local.album),
          t?.duration_ms ?? local.ms, albumCover(t), offset + itemIndex + 1,
          first(t?.preview_url, t?.preview?.url), { ...t, ...(t?.album || {}) });
        if (item) tracks.push(item);
      }
      offset += items.length;
      url = r?.next;
    }
    return { name: await playlistName(uri), tracks, total: total || tracks.length };
  }

  async function playlistName(uri) {
    try {
      return (await S.CosmosAsync.get(`https://api.spotify.com/v1/playlists/${idOf(uri)}?fields=name`))?.name || "Spotify";
    } catch {
      return document.querySelector("h1")?.textContent?.trim() || "Spotify";
    }
  }

  /** «Любимые треки»: LibraryAPI → Web API /me/tracks. */
  async function liked() {
    const lib = S.Platform.LibraryAPI;
    if (lib?.getTracks) {
      try {
        const r = await lib.getTracks({ limit: -1, offset: 0, sort: { field: "ADDED_AT", order: "DESC" } });
        const items = r?.items || [];
        if (items.length) {
          return items
            .filter((i) => isTrack(i.uri))
            .map((i, k) => track(i.uri, i.name, artistNames(i.artists).join(", "), i.album?.name, i.duration?.milliseconds, bestImage(i.album?.images), k + 1));
        }
      } catch {}
    }
    const tracks = [];
    let url = "https://api.spotify.com/v1/me/tracks?limit=50";
    while (url) {
      const r = await S.CosmosAsync.get(url);
      for (const it of r?.items || []) {
        const t = it?.track;
        if (t?.uri) tracks.push(track(t.uri, t.name, artistNames(t.artists).join(", "), t.album?.name, t.duration_ms, albumCover(t), tracks.length + 1,
            first(t.preview_url, t.preview?.url), { ...t, ...(t.album || {}) }));
      }
      url = r?.next;
    }
    return tracks;
  }

  /** Альбом: GraphQL → Platform AlbumAPI → Web API клиента (все страницы). */
  async function album(uri) {
    const result = (a, items) => {
      const name = a?.name || t("Альбом", "Album");
      const cover = bestImage(a?.visualIdentity?.image, a?.coverArt?.sources, a?.images);
      const albumArtists = artistNames(a?.artists?.items || a?.artists).join(", ");
      return {
        name,
        total: a?.tracksV2?.unfilteredTotalLength ?? a?.tracksV2?.totalLength ?? a?.tracksV2?.totalCount ??
          a?.tracks?.unfilteredTotalLength ?? a?.tracks?.totalLength ?? a?.tracks?.totalCount ?? a?.tracks?.total ?? items.length,
        tracks: items.map((it, k) => {
          const t = it?.track || it?.itemV2?.data || it?.itemV3?.data || it;
          const local = localMetadata(t?.uri);
          const artists = first(artistNames(t?.artists?.items || t?.artists || t?.identityTrait?.contributors?.items).join(", "), local.artist, albumArtists);
          return track(t?.uri, first(t?.name, local.title), artists, name,
            t?.duration?.totalMilliseconds ?? t?.trackDuration?.totalMilliseconds ?? t?.duration_ms ?? local.ms,
            bestImage(albumCover(t, a), cover), k + 1, first(t?.preview?.url, t?.previewUrl, t?.preview_url, t?.audioPreview?.url), {
              ...t, releaseDate: a?.date || a?.releaseDate || t?.releaseDate,
            });
        }).filter(Boolean),
      };
    };

    try {
      const items = [];
      let a, offset = 0, total;
      while (total === undefined || offset < total) {
        const r = await gql("getAlbum", { uri, offset, limit: PAGE });
        if (r?.errors) throw new Error("GraphQL");
        a = r?.data?.albumUnion || r?.data?.albumV2 || r?.data?.album;
        const c = a?.tracksV2 || a?.tracks;
        const part = c?.items || [];
        if (!a || !part.length) break;
        items.push(...part);
        total = c?.unfilteredTotalLength ?? c?.totalLength ?? c?.totalCount ?? (offset + part.length);
        offset += part.length;
      }
      if (items.length) return result(a, items);
    } catch {}

    try {
      const api = S.Platform.AlbumAPI;
      const a = api?.getAlbum ? await api.getAlbum(uri) : null;
      if (a) {
        const items = [...(a.tracks?.items || (Array.isArray(a.tracks) ? a.tracks : []) || [])];
        let offset = items.length;
        const total = a.tracks?.unfilteredTotalLength ?? a.tracks?.totalLength ?? a.tracks?.totalCount ?? a.tracks?.total ?? offset;
        while (api?.getTracks && offset < total) {
          const r = await api.getTracks(uri, { offset, limit: PAGE });
          const part = r?.items || [];
          if (!part.length) break;
          items.push(...part);
          offset += part.length;
        }
        if (items.length) return result(a, items);
      }
    } catch {}

    const a = await S.CosmosAsync.get("https://api.spotify.com/v1/albums/" + idOf(uri));
    const items = [...(a?.tracks?.items || [])];
    let url = a?.tracks?.next;
    while (url) {
      const r = await S.CosmosAsync.get(url);
      items.push(...(r?.items || []));
      url = r?.next;
    }
    return result(a, items);
  }

  // ---------- действия ----------

  async function download(uris, contextUri) {
    uris = (uris || []).filter(Boolean);
    const u = uris[0] || contextUri;
    try {
      if (uris.length > 1 && uris.every(isTrack)) {
        say(t(`Собираю ${uris.length} трек(ов)…`, `Collecting ${uris.length} track(s)…`));
        return sendList(t("Spotify — выбранные треки", "Spotify — selected tracks"), await tracksInfo(uris), t("Выбранные треки", "Selected tracks"));
      }
      if (isTrack(u)) {
        const info = await trackInfo(u).catch(() => null);
        // Один трек — списком из одного (с тегами и обложкой) или ссылкой, если сведения не получили.
        return info ? sendList(info.title, [info], `${info.artist} — ${info.title}`) : send({ url: "https://open.spotify.com/track/" + idOf(u) }, t("Трек", "Track"));
      }
      if (isPlaylist(u)) {
        say(t("Собираю плейлист…", "Collecting playlist tracks…"));
        const p = await playlist(u).catch(() => ({ name: document.querySelector("h1")?.textContent.trim() || t("Плейлист", "Playlist"), tracks: [] }));
        return sendList(p.name, await completeList(p.tracks, p.total), `«${p.name}»`);
      }
      if (isAlbum(u)) {
        say(t("Собираю альбом…", "Collecting album tracks…"));
        try {
          const a = await album(u);
          return sendList(a.name, await completeList(a.tracks, a.total), `«${a.name}»`);
        } catch {
          const name = document.querySelector("h1")?.textContent.trim() || t("Альбом", "Album");
          const tracks = await collectDomTracks();
          return tracks.length ? sendList(name, tracks, `«${name}»`) : send({ url: "https://open.spotify.com/album/" + idOf(u) }, t("Альбом", "Album"));
        }
      }
      if (isArtist(u)) {
        // Дискография — программа соберёт её сама (альбомы, EP, синглы по годам).
        return send({ url: "https://open.spotify.com/artist/" + idOf(u) }, t("Дискография", "Discography"));
      }
      if (isLiked(u)) {
        say(t("Собираю «Любимые треки»…", "Collecting «Liked Songs»…"));
        return sendList(t("Любимые треки", "Liked Songs"), await liked(), t("«Любимые треки»", "«Liked Songs»"));
      }
      say(t("Это нельзя скачать", "This item can't be downloaded"), true);
    } catch (e) {
      say(t("Ошибка: ", "Error: ") + (e?.message || e), true);
    }
  }

  // Меню правой кнопки: трек(и), плейлист, альбом, исполнитель, «Любимые треки».
  const can = (uris, _uids, ctx) => {
    const u = uris?.[0] || ctx;
    return !!u && (isTrack(u) || isPlaylist(u) || isAlbum(u) || isArtist(u) || isLiked(u));
  };
  try {
    if (S.ContextMenu?.Item) new S.ContextMenu.Item(NAME, (uris, _uids, ctx) => download(uris, ctx), can, "download").register();
  } catch (e) {
    console.error("VGD: ContextMenu", e);
  }

  // Кнопка в плеере — текущий трек. Ошибка Playbar не должна мешать кнопкам на странице.
  try {
    if (S.Playbar?.Button) {
      // Родной значок Spotify «download» — как у соседних кнопок; свой рисунок — только если его нет.
      const icon = S.SVGIcons?.download ? "download" : ARROW;
      new S.Playbar.Button(NAME, icon, () => {
        const uri = S.Player?.data?.item?.uri;
        uri ? download([uri]) : say(t("Сейчас ничего не играет", "Nothing is playing"), true);
      }, false, false);
    }
  } catch (e) {
    console.error("VGD: Playbar", e);
  }

  // Кнопка в шапке плейлиста / альбома / «Любимых треков» / исполнителя — рядом с большой Play.
  const pageUri = () => {
    const p = S.Platform.History?.location?.pathname || "";
    let m;
    if ((m = /^\/(playlist|album|artist)\/([A-Za-z0-9]+)/.exec(p))) return `spotify:${m[1]}:${m[2]}`;
    if (/^\/collection\/tracks/.test(p)) return "spotify:collection:tracks";
    return null;
  };
  const style = document.createElement("style");
  style.textContent =
    ".vgd-head{display:inline-flex;align-items:center;justify-content:center;width:40px;height:40px;margin:0 4px;" +
    "border:0;border-radius:50%;background:transparent;color:var(--text-subdued,#b3b3b3);cursor:pointer}" +
    ".vgd-head:hover{color:var(--text-base,#fff);transform:scale(1.06)}.vgd-head svg{width:24px;height:24px}" +
    ".vgd-track{display:inline-flex;align-items:center;justify-content:center;flex:none;width:24px;height:24px;margin-right:4px;" +
    "padding:0;border:0;border-radius:50%;background:transparent;color:var(--text-subdued,#b3b3b3);cursor:pointer;" +
    "opacity:0;pointer-events:auto!important}.vgd-track:hover{color:var(--text-base,#fff)}" +
    '[data-testid="tracklist-row"]:hover .vgd-track,.vgd-track-row:hover .vgd-track,.vgd-track:focus-visible{opacity:1}';
  document.head.appendChild(style);

  /** Исполнитель со страницы (шапка альбома/сингла или заголовок страницы исполнителя).
   *  На самой строке трека его нет — это нормально для страницы альбома и исполнителя. */
  function pageArtist() {
    const current = pageUri() || "";
    if (isArtist(current)) return document.querySelector("main h1")?.textContent.trim() || "";
    if (isAlbum(current)) {
      return document.querySelector('[data-testid="creator-link"]')?.textContent.trim() || "";
    }
    return "";
  }

  function domTrack(r) {
    const link = r.querySelector('a[href*="/track/"]');
    const href = link?.getAttribute("href") || "";
    const id = href.includes("/track/") ? href.split("/track/")[1].split(/[?#]/)[0] : "";
    const cells = [...r.querySelectorAll('[role="gridcell"]')];
    const titleCell = link?.closest('[role="gridcell"]') || cells.find((c) => c.querySelector('a[href*="/artist/"]')) || cells[1] || cells[0];
    const texts = titleCell ? [...new Set([...titleCell.querySelectorAll("div, span")]
      .filter((e) => !e.children.length)
      .map((e) => e.textContent.trim())
      .filter(Boolean))] : [];
    const title = link?.textContent.trim() || texts.find((x) => !/^\d{1,2}:\d{2}(:\d{2})?$/.test(x) && !/^\d+$/.test(x));
    if (!title) return null;
    const linkedArtists = [...new Set([...r.querySelectorAll('a[href*="/artist/"]')].map((a) => a.textContent.trim()))];
    const textArtists = texts.filter((x) => x !== title && !/^(E|EXPLICIT)$/i.test(x)).join(" ").replace(/\s+•\s+/g, ", ").trim();
    const albumLink = r.querySelector('a[href*="/album/"]');
    const current = pageUri() || "";
    // У строки альбома/исполнителя ссылки на исполнителя нет (и это нормально):
    // берём исполнителя из шапки страницы, иначе трек уйдёт без исполнителя.
    const albumName = albumLink?.textContent.trim() || (cells.length >= 4 ? cells[2]?.textContent.trim() : "") ||
      (isAlbum(current) ? document.querySelector("h1")?.textContent.trim() || "" : "");
    const duration = [...r.querySelectorAll("div, span")].map((e) => e.textContent.trim()).find((x) => /^\d{1,2}:\d{2}(:\d{2})?$/.test(x));
    if (!duration) return null;
    const parts = duration.split(":").map(Number);
    const seconds = parts.length === 2 ? parts[0] * 60 + parts[1] : parts.length === 3 ? parts[0] * 3600 + parts[1] * 60 + parts[2] : undefined;
    return track(id ? `spotify:track:${id}` : "", title, linkedArtists.join(", ") || textArtists || pageArtist(),
      albumName, seconds ? seconds * 1000 : undefined, undefined, +(r.getAttribute("aria-rowindex") || 0));
  }

  function addTrackButtons() {
    document.querySelectorAll(ROW_SELECTOR).forEach((r) => {
      if (r.querySelector('[data-vgd-btn="1"]')) return;
      const cell = [...r.querySelectorAll('[role="gridcell"]')].at(-1);
      const duration = cell && [...cell.querySelectorAll("div, span")].find((e) => /^\d{1,2}:\d{2}(:\d{2})?$/.test(e.textContent.trim()));
      if (!duration || !domTrack(r)) return;
      const b = document.createElement("button");
      b.type = "button";
      b.className = "vgd-track";
      b.dataset.vgdBtn = "1";
      b.title = b.ariaLabel = NAME;
      b.innerHTML = ARROW;
      b.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        const track = domTrack(r);
        if (track) sendList(track.title, [track], `${track.artist} — ${track.title}`);
        else say(t("Не удалось прочитать название трека", "Couldn't read the track title"), true);
      }, true);
      r.classList.add("vgd-track-row");
      duration.insertAdjacentElement("beforebegin", b);
    });
  }

  // У настоящих позиций плейлиста/альбома первая ячейка содержит номер, даже если он скрыт стилями.
  const listPosition = (row) => {
    const value = row.querySelector('[aria-colindex="1"]')?.textContent?.replace(/\s/g, "") || "";
    return /^\d+$/.test(value) ? +value : 0;
  };

  function recommendationMarkers(main) {
    const markers = [...main.querySelectorAll('[data-testid="recommended-track"], [data-testid="playlist-recommendations"]')];
    for (const heading of main.querySelectorAll("h2")) {
      if (/^\s*(рекомендации|recommended)/i.test(heading.textContent)) markers.push(heading);
    }
    return markers;
  }

  const isRecommendation = (row, markers) => markers.some((marker) =>
    marker.contains(row) || !!(marker.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING)
  );

  /** DOM-проход по виртуальному списку: забирает и серые строки, которые API мог вернуть как null. */
  async function collectDomTracks(total) {
    // Spotify может оставлять предыдущие страницы в DOM: работаем только с видимой раскладкой основного окна.
    const visible = (e) => e.getClientRects().length > 0;
    const main = document.querySelector("main") || document.querySelector(".Root__main-view");
    if (!main) return [];
    const markers = recommendationMarkers(main);
    const inMainList = (row) => listPosition(row) > 0 && !isRecommendation(row, markers);
    // Медиатека и очередь находятся вне main и сюда никогда не попадают.
    const grids = [...main.querySelectorAll('[role="grid"]')].filter((g) =>
      visible(g) && [...g.querySelectorAll(ROW_SELECTOR)].some((r) => visible(r) && inMainList(r) && domTrack(r))
    );
    let root = grids[0];
    // Без role=grid ограничиваемся контейнером первой настоящей позиции внутри main.
    if (!root) {
      const firstRow = [...main.querySelectorAll(ROW_SELECTOR)].find((r) => visible(r) && inMainList(r) && domTrack(r));
      root = firstRow?.closest('[data-testid="tracklist"], .main-trackList-trackList') || firstRow?.parentElement;
    }
    if (!root) return [];
    const allRows = () => [...root.querySelectorAll(ROW_SELECTOR)].filter((r) => visible(r) && inMainList(r));
    const firstTrack = allRows().map((r) => domTrack(r)).find(Boolean);
    console.info("VGD: выбрана таблица", {
      ariaRowCount: root.getAttribute?.("aria-rowcount") || null,
      первыйТрек: firstTrack?.title || null,
    });
    let sc = allRows()[0] || root;
    while (sc && sc !== document.body) {
      const css = getComputedStyle(sc);
      if (css.overflowY !== "visible" && sc.scrollHeight > sc.clientHeight + 20) break;
      sc = sc.parentElement;
    }
    if (!sc || sc === document.body) sc = document.scrollingElement;
    const start = sc.scrollTop;
    const seen = new Map();
    const limit = num(total);
    let last = -1, stable = 0;
    try {
      // Полный список всегда начинаем сверху, даже если кнопку нажали после прокрутки страницы.
      sc.scrollTop = 0;
      await new Promise((r) => setTimeout(r, 350));
      for (let i = 0; i < 1500 && stable < 8; i++) {
        const rows = allRows();
        for (const r of rows) {
          const position = listPosition(r);
          if (limit && position > limit) continue;
          const t = domTrack(r);
          if (!t) continue;
          t.idx = position;
          const key = `row:${position}`;
          if (!seen.has(key)) seen.set(key, t);
        }
        if (limit && seen.size >= limit) break;
        const before = sc.scrollTop;
        const max = Math.max(0, sc.scrollHeight - sc.clientHeight);
        sc.scrollTop = Math.min(max, before + Math.max(sc.clientHeight * 0.8, 400));
        await new Promise((r) => setTimeout(r, 400));
        // Если прямой scrollTop не сработал, даём запасной вариант через последнюю видимую строку.
        if (sc.scrollTop === before && before < max && rows.length) {
          rows.at(-1).scrollIntoView({ block: "start" });
          await new Promise((r) => setTimeout(r, 400));
        }
        // Останавливаемся только внизу: неизменное число строк на работающей прокрутке ещё не конец списка.
        stable = seen.size === last && sc.scrollTop === before ? stable + 1 : 0;
        last = seen.size;
      }
    } finally {
      sc.scrollTop = start;
    }
    return [...seen.values()].filter((t) => !limit || t.idx <= limit);
  }

  function mergeTracks(apiTracks, domTracks) {
    const byPosition = new Map();
    apiTracks.filter(Boolean).forEach((t, i) => byPosition.set(t.idx || i + 1, t));
    domTracks.filter(Boolean).forEach((t, i) => {
      const position = t.idx || i + 1;
      const base = byPosition.get(position);
      if (!base) {
        byPosition.set(position, t);
        return;
      }
      const merged = { ...t };
      for (const [key, value] of Object.entries(base)) {
        if (value !== undefined && value !== "") merged[key] = value;
      }
      merged.idx = position;
      byPosition.set(position, merged);
    });
    return [...byPosition.entries()].sort((a, b) => a[0] - b[0]).map(([, t]) => t);
  }

  async function completeList(tracks, total) {
    say(t("Проверяю недоступные треки в списке…", "Checking for unavailable tracks…"));
    const limit = num(total);
    const domTracks = await collectDomTracks(limit);
    const merged = mergeTracks(tracks, domTracks).filter((t) => !limit || (t.idx >= 1 && t.idx <= limit));
    // Enrich missing metadata in batches; Cosmos failures must never discard a successful list.
    const missing = merged.filter((t) => t.id && (!t.album || !t.cover || !t.preview_url || !t.isrc || !t.year || !t.track_number));
    const ids = [...new Set(missing.map((t) => t.id))];
    const details = new Map();
    for (let i = 0; i < ids.length; i += PAGE) {
      const batch = ids.slice(i, i + PAGE);
      let timeout;
      try {
        const response = await Promise.race([
          S.CosmosAsync.get("https://api.spotify.com/v1/tracks?ids=" + batch.join(",")),
          new Promise((resolve) => { timeout = setTimeout(() => resolve(null), 3000); }),
        ]);
        if (!Array.isArray(response?.tracks)) break;
        for (const source of response.tracks) {
          const id = source?.linked_from?.id || source?.id || idOf(source?.uri);
          if (batch.includes(id)) details.set(id, source);
        }
      } catch {
        break;
      } finally {
        clearTimeout(timeout);
      }
    }
    for (const item of missing) {
      const source = details.get(item.id);
      if (!source) continue;
      const values = {
        album: source.album?.name,
        cover: albumCover(source),
        preview_url: first(source.preview_url, source.preview?.url),
        isrc: isrcOf(source),
        year: releaseYear(source.album?.release_date, source.album?.releaseDate),
        track_number: trackNumber(source),
      };
      for (const [key, value] of Object.entries(values)) {
        if ((item[key] === undefined || item[key] === "") && value !== undefined && value !== "") item[key] = value;
      }
    }
    // unfilteredTotalLength / totalLength — точный размер исходного списка, включая локальные и клипы.
    console.info("VGD: собран список", { api: tracks.length, total: limit || tracks.length, dom: domTracks.length, итого: merged.length });
    return merged;
  }

  function addHeaderButton() {
    const uri = pageUri();
    if (!uri) return;
    const bar = document.querySelector('[data-testid="action-bar-row"], .main-actionBar-ActionBarRow');
    if (!bar || bar.querySelector(".vgd-head")) return;
    const b = document.createElement("button");
    b.className = "vgd-head";
    b.title = b.ariaLabel = NAME;
    b.innerHTML = ARROW;
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      const now = pageUri();
      if (now) download([now]);
    });
    const add = bar.querySelector('[data-testid="add-button"]') || [...bar.querySelectorAll("button")].find((el) =>
      /медиатек|library|сохранить|save/i.test(el.getAttribute("aria-label") || "")
    );
    if (add) {
      add.after(b);
      return;
    }
    const play = bar.querySelector('[data-testid="play-button"], .main-playButton-PlayButton');
    const slot = play && [...bar.children].find((c) => c.contains(play));
    slot ? slot.after(b) : bar.prepend(b);
  }
  const observer = new MutationObserver(() => {
    addHeaderButton();
    addTrackButtons();
  });
  observer.observe(document.body, { childList: true, subtree: true });
  addHeaderButton();
  addTrackButtons();
})();

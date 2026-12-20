// Spotify: родная кнопка «Скачать» (↓) на странице плейлиста/альбома теперь отправляет весь список
// в программу. Если её нет (не вошли в аккаунт) — рядом с «Добавить в медиатеку» появляется своя.
// У каждого трека — маленькая кнопка ↓ при наведении.
// Список собираем со страницы: программе Spotify отдаёт только первые 100 треков.

(() => {
  const isList = () => /^\/(intl-[a-z-]+\/)?(playlist|album)\//.test(location.pathname);
  const isAlbum = () => /^\/(intl-[a-z-]+\/)?album\//.test(location.pathname);
  const isTrack = () => /^\/(intl-[a-z-]+\/)?track\//.test(location.pathname);
  const isArtist = () => /^\/(intl-[a-z-]+\/)?artist\//.test(location.pathname);
  const ROW_SELECTOR = '[data-testid="tracklist-row"], [role="row"][aria-rowindex], .main-trackList-trackListRow';
  // Плашки-рубрики в карточке трека («Клип», «Клипы», «Видео», «Clips») — не исполнитель
  // и не название: без фильтра трек получался как «Клип — <название>».
  const BADGES = /^(клипы?|видео|shorts?|clips?|videos?)$/i;

  /** Сколько треков по заголовку («201 трек», «45 songs»). Без \b: он не работает с кириллицей. */
  function totalFromHeader(main) {
    for (const el of main.querySelectorAll("span, div")) {
      if (el.children.length || el.closest('[role="grid"],aside,[data-testid="playlist-recommendations"]')) continue;
      const m = /^(\d[\d\s,.]*)\s*(трек|песн|song|track|item)/i.exec(el.textContent.trim());
      if (m) return parseInt(m[1].replace(/[\s,.]/g, ""), 10);
    }
    return 0;
  }

  function albumArtist() {
    if (!isAlbum()) return "";
    const creator = document.querySelector('[data-testid="creator-link"]');
    if (creator) return creator.textContent.trim();
    const title = document.querySelector('[data-testid="entityTitle"], main h1');
    const header = title?.closest("section") || title?.parentElement?.parentElement;
    return header?.querySelector('a[href*="/artist/"]')?.textContent.trim() || "";
  }

  /** Исполнитель со страницы: заголовок страницы исполнителя или шапка альбома,
   *  у трека — og:description («… on Spotify. Artist · Track»). В строках альбома и страницы
   *  исполнителя ссылки на исполнителя нет — без этого треки уходили без исполнителя.
   *  На плейлисте фолбэка нет: там у каждого трека свой исполнитель. */
  function pageArtist() {
    if (isArtist()) {
      return document.querySelector('[data-testid="entityTitle"], main h1')?.textContent.trim() || "";
    }
    if (isTrack()) {
      const d = document.querySelector('meta[property="og:description"]')?.content || "";
      if (/Spotify\.\s*(.+?)\s*·/.test(d)) return /Spotify\.\s*(.+?)\s*·/.exec(d)[1].trim();
    }
    return albumArtist();
  }

  /** Сведения трека из встраиваемого плеера open.spotify.com (страница открыта — тот же
   *  источник, без ключей): точные исполнитель, длительность и 30-секундный отрывок
   *  (p.scdn.co/mp3-preview) — эталон для сверки по звуку в программе. */
  async function embedMeta(id) {
    try {
      const r = await fetch("/embed/track/" + id, { credentials: "omit", signal: AbortSignal.timeout(4000) });
      if (!r.ok) return null;
      const m = /<script id="__NEXT_DATA__"[^>]*>([^<]+)<\/script>/.exec(await r.text());
      if (!m) return null;
      const e = JSON.parse(m[1])?.props?.pageProps?.state?.data?.entity;
      if (!e?.name) return null;
      const album = e.album || e.albumOfTrack || {};
      const imageSources = (value) => {
        if (Array.isArray(value)) return value.flatMap(imageSources);
        if (typeof value === "string") return [value];
        return value && typeof value.url === "string" ? [value] : [];
      };
      const images = imageSources(e.visualIdentity?.image)
        .concat(imageSources(e.coverArt?.sources), imageSources(album.visualIdentity?.image), imageSources(album.coverArt?.sources), imageSources(album.images));
      images.sort((a, b) => (Number(b?.maxWidth || b?.width) || 0) - (Number(a?.maxWidth || a?.width) || 0));
      let cover = typeof images[0] === "string" ? images[0] : images[0]?.url;
      if (/^spotify:image:[0-9a-f]{32}(?:[0-9a-f]{8})?$/i.test(cover || "")) cover = "https://i.scdn.co/image/" + cover.split(":").pop();
      const release = album.releaseDate || album.release_date || album.date || e.releaseDate;
      const year = Number(/^(\d{4})/.exec(typeof release === "string" ? release : release?.isoString || release?.date || "")?.[1]);
      return {
        title: e.name,
        artist: (e.artists || []).map((a) => a.name).filter(Boolean).join(", "),
        duration: e.duration ? Math.round(e.duration / 1000) : undefined,
        album: album.name || undefined,
        cover,
        isrc: e.externalIds?.isrc || e.external_ids?.isrc || e.isrc || undefined,
        year: Number.isInteger(year) && year > 0 ? year : undefined,
        track_number: Number.isInteger(Number(e.trackNumber ?? e.track_number)) && Number(e.trackNumber ?? e.track_number) > 0
          ? Number(e.trackNumber ?? e.track_number) : undefined,
        preview_url: [e.audioPreview?.url, e.preview?.url, e.previewUrl, e.preview_url].find((x) => typeof x === "string" && x.startsWith("http")),
      };
    } catch {
      return null;
    }
  }

  /** Дополнить недостающие поля из встраиваемого плеера, не затирая уже найденные DOM-данные. */
  async function enrich(t) {
    if (t?.id && (!t.artist || !t.album || !t.cover || !t.preview_url || !t.isrc || !t.year || !t.track_number || !t.duration)) {
      try {
        const info = await embedMeta(t.id);
        for (const [key, value] of Object.entries(info || {})) {
          if ((t[key] === undefined || t[key] === "") && value !== undefined && value !== "") t[key] = value;
        }
      } catch {}
    }
    return t;
  }

  function rowCells(r) {
    return [...r.querySelectorAll('[role="gridcell"]')];
  }

  function rowDuration(r) {
    const cell = rowCells(r).at(-1);
    return cell && [...cell.querySelectorAll("div, span")].find((e) => /^\d{1,2}:\d{2}(:\d{2})?$/.test(e.textContent.trim()));
  }

  function rowTrack(r) {
    const t = r.querySelector('a[href*="/track/"]');
    const href = t?.getAttribute("href") || "";
    const id = href.includes("/track/") ? href.split("/track/")[1].split(/[?#]/)[0] : "";
    const row = r.closest("[aria-rowindex]");
    const cells = rowCells(r);
    const titleCell = t?.closest('[role="gridcell"]') || cells.find((c) => c.querySelector('a[href*="/artist/"]')) || cells[1] || cells[0];
    const texts = titleCell ? [...new Set([...titleCell.querySelectorAll("div, span")]
      .filter((e) => !e.children.length)
      .map((e) => e.textContent.trim())
      .filter(Boolean))] : [];
    const title =
      t?.textContent.trim() ||
      texts.find((x) => !BADGES.test(x) && !/^\d{1,2}:\d{2}(:\d{2})?$/.test(x) && !/^\d+$/.test(x));
    if (!title) return null;
    const linkedArtists = [
      ...new Set(
        [...r.querySelectorAll('a[href*="/artist/"]')].map((a) => a.textContent.trim()).filter((x) => !BADGES.test(x))
      ),
    ];
    const textArtists = texts
      .filter((x) => x !== title && !BADGES.test(x) && !/^(E|EXPLICIT)$/i.test(x))
      .join(" ")
      .replace(/\s+•\s+/g, ", ")
      .trim();
    const album = r.querySelector('a[href*="/album/"]');
    const albumText = album?.textContent.trim() || (cells.length >= 4 ? cells[2]?.textContent.trim() : "") || (isAlbum() ? listName() : "");
    const image = r.querySelector('img[alt], img[src]');
    const cover = image?.currentSrc || image?.src || "";
    const item = {
      idx: row ? +row.getAttribute("aria-rowindex") : 0,
      id,
      title,
      artist: linkedArtists.join(", ") || textArtists || pageArtist(),
      album: albumText,
      cover: cover.startsWith("https://i.scdn.co/image/") ? cover : undefined,
      duration: VGD.toSeconds(rowDuration(r)?.textContent),
    };
    // Use only machine-readable position dates, and never an album release date.
    if (/^\/(intl-[a-z-]+\/)?playlist\//.test(location.pathname)) {
      const addedAt = r.getAttribute("data-added-at") ||
        r.querySelector('[data-testid="tracklist-row-date-added"] time[datetime]')?.getAttribute("datetime");
      if (addedAt) Object.defineProperty(item, "_playerAddedAt", { value: addedAt });
    }
    return item;
  }

  function listPosition(row) {
    const value = row.querySelector('[aria-colindex="1"]')?.textContent?.replace(/\s/g, "") || "";
    return /^\d+$/.test(value) ? +value : 0;
  }

  function recommendationMarkers(main) {
    const markers = [...main.querySelectorAll('[data-testid="recommended-track"], [data-testid="playlist-recommendations"]')];
    for (const heading of main.querySelectorAll("h2")) {
      if (/^\s*(рекомендации|recommended)/i.test(heading.textContent)) markers.push(heading);
    }
    return markers;
  }

  function isRecommendation(row, markers) {
    return markers.some((marker) =>
      marker.contains(row) || !!(marker.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING)
    );
  }

  function scroller(root) {
    let el = root.querySelector(ROW_SELECTOR) || root;
    while (el && el !== document.body) {
      const s = getComputedStyle(el);
      if ((s.overflowY === "auto" || s.overflowY === "scroll") && el.scrollHeight > el.clientHeight + 20) return el;
      el = el.parentElement;
    }
    return document.scrollingElement;
  }

  /** Прокрутить список до конца и собрать все треки (список виртуальный — видны только ~25 строк). */
  async function collectAll() {
    const seen = new Map();
    const main = document.querySelector("main") || document.querySelector(".Root__main-view");
    if (!main) return { tracks: [], total: 0 };
    const total = totalFromHeader(main);
    const markers = recommendationMarkers(main);
    const inMainList = (row) => listPosition(row) > 0 && !isRecommendation(row, markers);
    // Только основное содержимое: боковая медиатека и очередь не участвуют в выборке.
    const grids = [...main.querySelectorAll('[role="grid"]')].filter((g) =>
      [...g.querySelectorAll(ROW_SELECTOR)].some((r) => inMainList(r) && rowTrack(r))
    );
    const root = grids[0] || main;
    const allRows = () => [...root.querySelectorAll(ROW_SELECTOR)].filter(inMainList);
    const sc = scroller(root);
    const start = sc.scrollTop;
    const grab = () =>
      allRows().forEach((r) => {
        const position = listPosition(r);
        if (total && position > total) return;
        const t = rowTrack(r);
        if (!t) return;
        t.idx = position;
        const key = `row:${position}`;
        if (!seen.has(key)) seen.set(key, t);
      });
    let last = -1;
    let stable = 0;
    sc.scrollTop = 0;
    for (let i = 0; i < 1500 && stable < 8; i++) {
      grab();
      VGD.toast(total ? VGD.t(`собираю треки: ${seen.size} из ${total}…`, `collecting tracks: ${seen.size} of ${total}…`)
        : VGD.t(`собираю треки: ${seen.size}…`, `collecting tracks: ${seen.size}…`), "wait");
      if (total && seen.size >= total) break;
      const rows = allRows();
      if (rows.length) rows[rows.length - 1].scrollIntoView({ block: "start" });
      else sc.scrollTop += sc.clientHeight * 0.8;
      await new Promise((r) => setTimeout(r, 350));
      stable = seen.size === last ? stable + 1 : 0;
      last = seen.size;
    }
    grab();
    sc.scrollTop = start;
    return {
      tracks: [...seen.values()].filter((t) => !total || t.idx <= total).sort((a, b) => a.idx - b.idx),
      total,
    };
  }

  function listName() {
    const h = document.querySelector('[data-testid="entityTitle"], main h1');
    return (h && h.textContent.trim()) || document.title.replace(/\s*[-|].*$/, "").trim() || "Spotify";
  }

  async function downloadList(btn) {
    const path = location.pathname;
    const name = listName();
    if (btn) btn.classList.add("vgd-busy");
    const { tracks, total } = await collectAll().finally(() => btn?.classList.remove("vgd-busy"));
    if (path !== location.pathname) return;
    if (!tracks.length) return VGD.toast(VGD.t("не нашёл треков на странице", "no tracks found on the page"), "err");
    if (total && tracks.length < total) VGD.toast(VGD.t(`собрал ${tracks.length} из ${total}`, `collected ${tracks.length} of ${total}`), "wait");
    VGD.sendTracks(name, "Spotify", tracks, btn, undefined, {
      collectionId: path.match(/\/(?:album|playlist)\/([a-z0-9]+)/i)?.[1],
      reportedTotal: total, positions: tracks.map(t => t.idx - 1), observedAt: new Date().toISOString(),
    });
  }

  /** Родная кнопка «Скачать» Spotify: перехватываем щелчок (у бесплатных аккаунтов она всё равно не работает). */
  function hookNative(bar) {
    const native = [...bar.querySelectorAll("button")].find((b) =>
      /скачать|загрузить|download/i.test(b.getAttribute("aria-label") || "")
    );
    if (!native || native.dataset.vgd) return !!native;
    native.dataset.vgd = "1";
    native.title = VGD.t("Скачать в Very Good Downloader", "Download with Very Good Downloader");
    native.addEventListener(
      "click",
      (e) => {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        downloadList(native);
      },
      true
    );
    return true;
  }

  function findAddButton(root) {
    return root.querySelector('[data-testid="add-button"]') || [...root.querySelectorAll("button")].find((b) =>
      /медиатек|library|сохранить|save/i.test(b.getAttribute("aria-label") || "")
    );
  }

  function putAfterAdd(root, b, fallback) {
    const add = findAddButton(root);
    if (add) add.insertAdjacentElement("afterend", b);
    else if (fallback) fallback.insertAdjacentElement("beforebegin", b);
    else root.appendChild(b);
  }

  /** Кнопка ↓ в плеере внизу: скачать то, что играет сейчас. */
  function placePlayer() {
    const w = document.querySelector('[data-testid="now-playing-widget"]');
    if (!w || w.querySelector(".vgd-sp-player")) return;
    const b = VGD.button("vgd-sp-row vgd-sp-player", VGD.t("Скачать этот трек в Very Good Downloader", "Download this track with Very Good Downloader"), async (btn) => {
      const title = w.querySelector('[data-testid="context-item-link"]')?.textContent.trim();
      const artist = [...w.querySelectorAll('[data-testid="context-item-info-artist"]')]
        .map((a) => a.textContent.trim())
        .filter((x) => x && !BADGES.test(x))
        .join(", ");
      const href = w.querySelector('a[href*="/track/"]')?.getAttribute("href") || "";
      const id = href.split("/track/")[1]?.split(/[?#]/)[0];
      if (!title) return VGD.toast(VGD.t("не понял, какой трек играет", "couldn't tell which track is playing"), "err");
      const t = await enrich({ id, title, artist });
      VGD.sendTracks(BADGES.test(title) ? t.artist : title, "Spotify", [t], btn, undefined, { reportedTotal: 1, observedAt: new Date().toISOString() });
    });
    putAfterAdd(w, b);
  }

  function place() {
    placePlayer();
    // Плейлист / альбом: кнопка в строке действий.
    const bar = document.querySelector('[data-testid="action-bar-row"]');
    if (bar && isArtist() && !bar.querySelector(".vgd-sp-bar")) {
      // Исполнитель: вся дискография (список альбомов программа берёт из каталога Deezer).
      const b = VGD.button("vgd-sp-bar", VGD.t("Скачать всю дискографию в Very Good Downloader", "Download the full discography with Very Good Downloader"), (btn) =>
        VGD.sendUrl(location.href.split("?")[0], btn, VGD.t("дискография", "discography"))
      );
      putAfterAdd(bar, b, bar.querySelector("button:not([data-testid='play-button'])"));
    }
    if (bar && (isList() || isTrack())) {
      // Нативный Download продолжает работать через VGD, а отдельная кнопка остаётся рядом с плюсиком.
      if (isList()) hookNative(bar);
      if (!bar.querySelector(".vgd-sp-bar")) {
        const b = VGD.button("vgd-sp-bar", VGD.t("Передать в Player или VGD", "Send to Player or VGD"), (btn) => {
          if (isTrack()) {
            const url = location.href.split("?")[0];
            const id = location.pathname.match(/\/track\/([a-z0-9]+)/i)?.[1];
            const title = listName();
            const artist = pageArtist();
            VGD.chooseTarget(btn, async target => {
              if (target === "vgd") return VGD.sendUrl(url, btn, VGD.t("трек", "track"));
              const info = await embedMeta(id);
              VGD.sendTracks(info?.title || title, "Spotify", [{ title, artist, ...info, id }], btn, undefined, { target, reportedTotal: 1, observedAt: new Date().toISOString() });
            });
          }
          else downloadList(btn);
        });
        putAfterAdd(bar, b, bar.querySelector("button:not([data-testid='play-button'])"));
      }
    }
    // Кнопка слева от длительности в каждой строке, включая недоступные треки без ссылки.
    document.querySelectorAll(ROW_SELECTOR).forEach((r) => {
      if (r.querySelector('[data-vgd-btn="1"]')) return;
      const duration = rowDuration(r);
      if (!duration || !rowTrack(r)) return;
      const b = VGD.button("vgd-sp-row", VGD.t("Скачать трек в Very Good Downloader", "Download track with Very Good Downloader"), async (btn) => {
        const t = rowTrack(r);
        if (t) VGD.sendTracks(t.title, "Spotify", [await enrich(t)], btn, undefined, { reportedTotal: 1, observedAt: new Date().toISOString() });
      });
      b.dataset.vgdBtn = "1";
      b.style.pointerEvents = "auto";
      r.classList.add("vgd-track-row");
      duration.insertAdjacentElement("beforebegin", b);
    });
  }

  VGD.every(place);
})();

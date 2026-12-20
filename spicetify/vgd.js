// NAME: Very Good Downloader
// AUTHOR: Very Good Downloader
// DESCRIPTION: Кнопки «скачать» в приложении Spotify: трек, плейлист любой длины, альбом, исполнитель,
// «Любимые треки», текущий трек. В меню также можно передать треки и подборки в Крутой Player.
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
  const PLAYER_NAME = t("Передать в Крутой Player", "Send to Krutoi Player");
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
  const track = (uri, title, artist, album, ms, cover, idx, preview, extra = {}) => {
    const rawArtists = extra.artists?.items || extra.artists || extra.identityTrait?.contributors?.items ||
      [...(extra.firstArtist?.items || []), ...(extra.otherArtists?.items || [])];
    const artists = artistNames(rawArtists);
    if (!title) return null;
    const item = { id: /^spotify:track:/i.test(uri || "") ? idOf(uri) : "", title, artist: artist || "", album: album || "", duration: ms ? Math.round(ms / 1000) : undefined, cover: coverUrl(cover), idx, preview_url: typeof preview === "string" && preview.startsWith("http") ? preview : undefined, year: releaseYear(extra.releaseDate, extra.release_date, extra.year), track_number: trackNumber(extra), isrc: isrcOf(extra) || undefined };
    Object.defineProperties(item, {
      _playerArtists: { value: artists.length ? artists : artist ? [artist] : [] },
      _playerDurationMs: { value: Number.isFinite(ms) && ms > 0 ? Math.round(ms) : undefined },
    });
    return item;
  };

  // The download payload stays unchanged. These observations belong to one
  // position in a playlist or Saved Tracks, never to the recording as a whole.
  function withPlayerContext(item, row, options = {}) {
    if (!item) return item;
    const raw = row?.addedAt?.isoString ?? row?.addedAt ?? row?.added_at;
    const addedAt = typeof raw === "string" &&
      /^\d{4}-\d{2}-\d{2}(?:T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?(?:Z|[+-]\d{2}:\d{2}))?$/i.test(raw) &&
      !raw.startsWith("0000-") && Number.isFinite(Date.parse(raw)) && new Date(raw.slice(0,10)).toISOString().slice(0,10) === raw.slice(0,10)
      ? raw : null;
    const uid = row?.uid;
    const entryId = options.playlist && typeof uid === "string" && /^[A-Za-z0-9._:-]{1,512}$/.test(uid) ? uid : undefined;
    const saved = options.savedCollection ? true : typeof row?.isSaved === "boolean" ? row.isSaved : null;
    Object.defineProperty(item, "_playerContext", { value: { entryId, addedAt, saved } });
    return item;
  }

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

  function uuidV4() {
    if (crypto.randomUUID) return crypto.randomUUID();
    const bytes = new Uint8Array(16);
    crypto.getRandomValues(bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const hex = [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
  }

  function openPlayerImport(id, mode = "import") {
    const uri = `krutoy-player://${mode === "spotify-catalog" ? "spotify-catalog" : "import"}/${id}`;
    const a = document.createElement("a");
    a.href = uri;
    a.target = "_blank";
    a.rel = "noopener";
    a.style.display = "none";
    document.body.appendChild(a);
    a.click();
    setTimeout(() => a.remove(), 1000);
  }

  /* player-catalog:start */
  function catalogIdentity(value) {
    const candidate = typeof value === "string" ? value : value?.userId;
    const userId=typeof candidate==="string" && candidate.trim() && candidate.length<=512 &&
        !/[\u0000-\u001f\u007f]/u.test(candidate) ? candidate : null;
    const raw = typeof value === "string" ? undefined : value?.accountId;
    // A blank optional account_id is no proof. Do not manufacture one from the user ID.
    const accountId=raw == null || raw==="" ? null : raw;
    if (accountId !== null && (typeof accountId !== "string" || !/^[A-Za-z0-9_-]{1,128}$/.test(accountId) ||
        !/[A-Za-z0-9]/.test(accountId))) throw new Error("invalid Spotify account proof");
    if (userId===null && accountId===null) throw new Error("invalid Spotify user identity");
    return {userId,accountId};
  }

  function sameCatalogIdentity(a,b) {
    return a.userId === b.userId && a.accountId === b.accountId;
  }

  function catalogPacketVersion(grant,identity) {
    return grant.packetVersion===2 && identity.accountId &&
      (grant.opaqueAccountProof===true || /^[A-Za-z0-9]+$/.test(identity.accountId)) ? 2 : 1;
  }

  function accountBoundPacket(packet,identity,version) {
    return version === 2 && identity.accountId ? {...packet,version:2,accountId:identity.accountId} : packet;
  }

  function playerCatalogContinuation(href, expectedPath, offset) {
    if (typeof href !== "string" || href.length > 2048) return false;
    let url;
    try { url = new URL(href); } catch { return false; }
    return url.protocol === "https:" && url.hostname === "api.spotify.com" && !url.port &&
      !url.username && !url.password && !url.hash && url.pathname === expectedPath &&
      url.searchParams.getAll("offset").length === 1 && url.searchParams.get("offset") === String(offset) &&
      ![...url.searchParams.keys()].some(key => key !== "limit" && key !== "offset");
  }

  function playerCatalogPacket(request, response, accountId) {
    const invalid = () => { throw new Error("invalid Spotify catalog page"); };
    if (!request || !response || typeof request.ticket !== "string" ||
        !/^[a-f0-9]{32}$/.test(request.ticket) || !["playlists", "saved"].includes(request.kind) ||
        !Number.isSafeInteger(request.offset) || request.offset < 0 || request.offset > 100000 ||
        response.offset !== request.offset || !Number.isSafeInteger(response.total) ||
        response.total < 0 || response.total > 0xffffffff) return invalid();
    const packet = {
      ticket: request.ticket, version: 1, kind: request.kind, offset: request.offset,
      total: response.total, nextOffset: null, rows: [],
    };
    if (request.kind === "saved") {
      if (request.offset !== 0) return invalid();
      return packet;
    }
    if (typeof accountId !== "string" || !accountId || accountId.length > 512 ||
        !Array.isArray(response.items) || response.items.length > 50 || response.total > 100000) return invalid();
    const end = request.offset + response.items.length;
    if (end > response.total) return invalid();
    if (response.next !== null) {
      if (typeof response.next !== "string" || response.next.length > 2048 || end <= request.offset ||
          end >= response.total) return invalid();
      if (!playerCatalogContinuation(response.next, "/v1/me/playlists", end)) return invalid();
      packet.nextOffset = end;
    } else if (end !== response.total) return invalid();
    const seen = new Set();
    packet.rows = response.items.map((row) => {
      if (!row || typeof row.id !== "string" || !/^[A-Za-z0-9]{22}$/.test(row.id) ||
          seen.has(row.id) || typeof row.name !== "string" || !row.name.trim() ||
          row.name.length > 1024 || /[\u0000-\u001f\u007f]/u.test(row.name) ||
          row.name.startsWith("/") || row.name.startsWith("\\") ||
          row.name.includes(":/") || row.name.includes(":\\") ||
          typeof row.owner?.id !== "string" || !row.owner.id) return invalid();
      seen.add(row.id);
      const bucket = row.owner.id === accountId ? "owned" : row.owner.id === "spotify" ? "curated" : "following";
      const count = row.items?.total ?? row.tracks?.total;
      return {
        id: row.id, title: row.name.trim(), bucket,
        ...(Number.isSafeInteger(count) && count >= 0 && count <= 0xffffffff ? { count } : {}),
      };
    });
    return packet;
  }
  function playerCatalogDetailsPacket(request, response) {
    const invalid = () => { throw new Error("invalid Spotify detail page"); };
    if (!request || !response || typeof request.ticket !== "string" ||
        !/^[a-f0-9]{32}$/.test(request.ticket) || !Number.isSafeInteger(request.offset) ||
        request.offset < 0 || request.offset > 20000 || response.offset !== request.offset ||
        !Number.isSafeInteger(response.total) || response.total < 0 || response.total > 20000 ||
        !Array.isArray(response.items) || response.items.length > 50) return invalid();
    const requested = request.target;
    let target, expectedPath;
    if (requested?.kind === "saved") {
      target = {kind:"saved"};
      expectedPath = "/v1/me/tracks";
    } else if (requested?.kind === "playlist" && typeof requested.id === "string" && /^[A-Za-z0-9]{22}$/.test(requested.id)) {
      target = {kind:"playlist", id:requested.id};
      expectedPath = "/v1/playlists/" + requested.id + "/items";
    } else return invalid();
    const end = request.offset + response.items.length;
    if (end > response.total) return invalid();
    let nextOffset = null;
    if (response.next !== null) {
      if (typeof response.next !== "string" || end <= request.offset || end >= response.total ||
          !playerCatalogContinuation(response.next, expectedPath, end)) return invalid();
      nextOffset = end;
    } else if (end !== response.total) return invalid();
    const safeText = (value, limit) => typeof value === "string" && !!value.trim() &&
      value.length <= limit && !/[\u0000-\u001f\u007f]/u.test(value) &&
      !value.startsWith("/") && !value.startsWith("\\") && !value.includes(":/") && !value.includes(":\\");
    const rows = response.items.map(item => {
      const row = item?.item ?? item?.track;
      if (!row || row.type !== "track" || item.is_local || row.is_local || row.is_playable === false ||
          row.restrictions?.reason || typeof row.id !== "string" || !/^[A-Za-z0-9]{22}$/.test(row.id) ||
          !safeText(row.name, 1024)) return null;
      const artists = Array.isArray(row.artists) ? row.artists.slice(0,32).map(a=>a?.name)
        .filter(a=>safeText(a,512)).map(a=>a.trim()) : [];
      const date = item.added_at;
      return {
        id:row.id,title:row.name.trim(),artists,
        ...(Number.isSafeInteger(row.duration_ms) && row.duration_ms>0 && row.duration_ms<=86400000
          ? {durationMs:row.duration_ms} : {}),
        ...(typeof date==="string" && /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?(Z|[+-]\d{2}:\d{2})$/.test(date)
          && !Number.isNaN(Date.parse(date)) ? {addedAt:date} : {}),
      };
    });
    return {ticket:request.ticket,version:1,target,offset:request.offset,total:response.total,nextOffset,rows};
  }

  // Read Saved Tracks through the same desktop LibraryAPI as liked().
  // The shallow grant only reads a count; detail grants use one in-memory snapshot.
  function makeNativeSavedCatalog(getTracks) {
    const coverage = () => { throw new Error("invalid Spotify Saved coverage"); };
    let expectedTotal, snapshot;
    const load = limit => getTracks({limit,offset:0,sort:{field:"ADDED_AT",order:"DESC"}});
    function totalFor(response) {
      const totals=[response?.total,response?.totalLength,response?.unfilteredTotalLength].filter(x=>x!=null);
      if (!totals.length || !totals.every(n=>Number.isSafeInteger(n) && n>=0 && n<=20000 && n===totals[0]) ||
          !Array.isArray(response.items)) return coverage();
      return totals[0];
    }
    function normalize(items) {
      const ids=new Set();
      return items.map(item=>{
        const match=typeof item?.uri==="string" && /^spotify:track:([A-Za-z0-9]{22})$/.exec(item.uri);
        if (!match) return null;
        const id=match[1];
        if (ids.has(id)) return coverage();
        ids.add(id);
        const names=Array.isArray(item.artists) ? item.artists : item.artists?.items;
        const artists=Array.isArray(names) ? names.slice(0,32).map(a=>({name:a?.name ?? a?.profile?.name})) : [];
        return {added_at:item.addedAt?.isoString ?? item.addedAt ?? item.added_at,
          track:{id,type:"track",name:item.name,artists,duration_ms:item.duration?.milliseconds,
            is_playable:item.isPlayable}};
      });
    }
    return {
      async header() {
        const response=await load(1), total=totalFor(response);
        if (response.items.length!==Math.min(total,1)) return coverage();
        expectedTotal=total;
        snapshot=undefined;
        return {offset:0,total};
      },
      async page(offset,limit=50) {
        if (expectedTotal===undefined || !Number.isSafeInteger(offset) || offset<0 || offset>expectedTotal ||
            !Number.isSafeInteger(limit) || limit<1 || limit>50) return coverage();
        if (!snapshot) {
          const response=await load(-1), total=totalFor(response);
          if (total!==expectedTotal || response.items.length!==total) return coverage();
          snapshot=normalize(response.items);
        }
        const items=snapshot.slice(offset,offset+limit);
        const end=offset+items.length;
        // Protocol continuation marker only; the sender does not fetch this URL.
        const next=end<expectedTotal ? "https://api.spotify.com/v1/me/tracks?offset="+end : null;
        return {offset,total:expectedTotal,next,items};
      },
    };
  }

  /* player-catalog:end */

  /* player-catalog-flow:start */
  async function runPlayerCatalogTransfer({claim,post,account,page,pause,capture=()=>{},enableBulk=()=>{},stopped=()=>false,onStage=()=>{},onAccepted=()=>{},onGrant=()=>{}}) {
    let identity, version;
    let attempts=0;
    for (const kind of ["saved","playlists"]) {
      if (kind==="playlists" && identity && !identity.userId) {
        // Do not request a playlist ticket that would block the single-list detail grant.
        onStage("shape");
        throw new Error("Spotify did not supply the playlist owner identity");
      }
      let expected=0, total;
      const playlistsSeen=new Set();
      for (;;) {
        if (stopped() || ++attempts>512) throw new Error("catalog cancelled");
        onStage("claim");
        const grant=await claim(kind);
        if (stopped()) throw new Error("catalog cancelled");
        if (grant?.state==="waiting" || grant?.state==="busy") {
          await pause();
          continue;
        }
        if (grant?.state==="complete") break;
        if (grant?.state!=="page" || grant.kind!==kind || grant.offset!==expected ||
            typeof grant.ticket!=="string" || !/^[a-f0-9]{32}$/.test(grant.ticket)) {
          throw new Error("invalid catalog ticket");
        }
        onGrant(grant);
        onStage("identity");
        const before=catalogIdentity(await account());
        if (identity && !sameCatalogIdentity(before,identity)) throw new Error("account changed");
        if (identity===undefined) capture(before);
        identity=before;
        const negotiated=catalogPacketVersion(grant,identity);
        if (!identity.userId && negotiated!==2) throw new Error("invalid Spotify user identity");
        if (version!==undefined && version!==negotiated) throw new Error("catalog protocol changed");
        version=negotiated;
        onStage("list");
        const response=await page(kind,expected);
        if (stopped()) throw new Error("catalog cancelled");
        onStage("identity");
        const after=catalogIdentity(await account());
        if (!sameCatalogIdentity(after,identity)) throw new Error("account changed");
        if (stopped()) throw new Error("catalog cancelled");
        onStage("shape");
        const packet=accountBoundPacket(playerCatalogPacket({ticket:grant.ticket,kind,offset:expected},response,identity.userId),identity,version);
        if (kind==="playlists") {
          // A moving list can repeat a header or shrink/grow at a valid offset.
          // Do not publish a terminal page that would mark a partial snapshot complete.
          if ((total!==undefined && packet.total!==total) ||
              packet.rows.some(row=>playlistsSeen.has(row.id))) {
            throw new Error("Spotify playlist catalog changed");
          }
          total=packet.total;
          for (const row of packet.rows) playlistsSeen.add(row.id);
        }
        onStage("delivery");
        await post(packet);
        onAccepted(kind);
        if (version===2 && grant.bulkRead===true) enableBulk();
        if (packet.nextOffset===null) break;
        expected=packet.nextOffset;
      }
    }
    return true;
  }
  /* player-catalog-flow:end */

  /* player-details-flow:start */
  async function runPlayerDetailsTransfer({identity,claim,post,account,page,pause,revision,allowBulk=false,onBulk=()=>{},stopped=()=>false}) {
    const pinned=catalogIdentity(identity);
    let selection, targetKey, previousRevision, version, expected=0;
    const readRevision=async target=>{
      const value=await revision(target);
      if (value==null) return null;
      if (typeof value!=="string" || !value || value.length>128 || !/^[A-Za-z0-9+/_=.-]+$/.test(value)) throw new Error("playlist changed");
      return value;
    };
    let bulkEnabled=allowBulk && !!pinned.accountId;
    async function readBulk(grant) {
      const target=grant?.target;
      const playlist=target?.kind==="playlist" && typeof target.id==="string" && /^[A-Za-z0-9]{22}$/.test(target.id);
      if (grant.state!=="page" || grant.kind!=="bulk" || grant.packetVersion!==2 ||
          (!playlist && target?.kind!=="saved") || typeof grant.ticket!=="string" ||
          !/^[a-f0-9]{32}$/.test(grant.ticket) || !Number.isSafeInteger(grant.offset) ||
          grant.offset<0 || grant.offset>20000) throw new Error("invalid detail ticket");
      if (!sameCatalogIdentity(catalogIdentity(await account()),pinned)) throw new Error("account changed");
      if (stopped()) return;
      let proof=null;
      if (playlist) {
        if (grant.playlistRevision!==true || typeof revision!=="function") throw new Error("playlist changed");
        proof=await readRevision(target);
        if (proof===null) throw new Error("playlist changed");
      }
      if (stopped()) return;
      const response=await page(target,grant.offset);
      if (stopped()) return;
      if (playlist && await readRevision(target)!==proof) throw new Error("playlist changed");
      if (stopped()) return;
      if (!sameCatalogIdentity(catalogIdentity(await account()),pinned)) throw new Error("account changed");
      if (stopped()) return;
      const packet=accountBoundPacket(playerCatalogDetailsPacket({
        ticket:grant.ticket,target,offset:grant.offset,
      },response),pinned,2);
      if (proof!==null) packet.playlistRevision=proof;
      if (!(await post(packet))) onBulk("incomplete");
    }
    for (let attempts=0; attempts<512 && !stopped(); attempts++) {
      const grant=await claim("details");
      if (stopped()) return;
      if (bulkEnabled && (grant?.state==="waiting" || grant?.state==="complete")) {
        const bulk=await claim("bulk");
        if (stopped()) return;
        if (bulk?.state==="page") {
          onBulk("reading");
          await readBulk(bulk);
          continue;
        }
        if (["complete","incomplete","paused","stopped"].includes(bulk?.state)) {
          if (bulk.state==="complete" || bulk.state==="stopped") bulkEnabled=false;
          onBulk(bulk.state);
        }
      }
      if (["waiting","busy","complete"].includes(grant?.state)) {
        await pause();
        continue;
      }
      const target=grant?.target;
      const key=target?.kind==="saved"?"saved":target?.kind==="playlist" &&
        typeof target.id==="string" && /^[A-Za-z0-9]{22}$/.test(target.id)? "playlist:"+target.id:null;
      if (grant?.state!=="page" || grant.kind!=="details" || !key ||
          typeof grant.selectionId!=="string" || !/^[a-f0-9]{32}$/.test(grant.selectionId) ||
          typeof grant.ticket!=="string" || !/^[a-f0-9]{32}$/.test(grant.ticket)) {
        throw new Error("invalid detail ticket");
      }
      if (selection!==grant.selectionId) {
        selection=grant.selectionId;
        targetKey=key;
        previousRevision=undefined;
        version=undefined;
        expected=0;
      }
      if (key!==targetKey || grant.offset!==expected) throw new Error("invalid detail ticket");
      if (!sameCatalogIdentity(catalogIdentity(await account()),pinned)) throw new Error("account changed");
      if (stopped()) return;
      const negotiated=catalogPacketVersion(grant,pinned);
      if(version!==undefined && version!==negotiated) throw new Error("catalog protocol changed");
      version=negotiated;
      const revisionEnabled=target.kind==="playlist" && version===2 && grant.playlistRevision===true && typeof revision==="function";
      const beforeRevision=revisionEnabled ? await readRevision(target) : null;
      if (stopped()) return;
      if (previousRevision !== undefined && previousRevision !== beforeRevision) throw new Error("playlist changed");
      const response=await page(target,expected);
      if (stopped()) return;
      const afterRevision=revisionEnabled ? await readRevision(target) : null;
      if (beforeRevision !== afterRevision) throw new Error("playlist changed");
      previousRevision=beforeRevision;
      if (stopped()) return;
      if (!sameCatalogIdentity(catalogIdentity(await account()),pinned)) throw new Error("account changed");
      if (stopped()) return;
      const packet=accountBoundPacket(playerCatalogDetailsPacket({ticket:grant.ticket,target,offset:expected},response),pinned,version);
      if (beforeRevision!==null) packet.playlistRevision=beforeRevision;
      if (!(await post(packet))) {
        selection=undefined;
        await pause();
        continue;
      }
      expected=packet.nextOffset;
    }
  }
  /* player-details-flow:end */

  let sendingPlayerCatalog=false;
  async function offerPlayerCatalog() {
    if (sendingPlayerCatalog) return;
    sendingPlayerCatalog=true;
    const offer=uuidV4().replace(/-/g,"");
    const controller=new AbortController();
    let timer=setTimeout(()=>controller.abort(),120000);
    let headersSent=false, catalogStage="launch", reportsSupported=false, identityReasonsSupported=false, identityShapeSupported=false;
    const local="http://127.0.0.1:38518/v1";
    const localPost=(suffix,id,body,signal=controller.signal)=>fetch(local+suffix,{
      method:"POST",redirect:"error",credentials:"omit",signal,
      headers:{"Content-Type":"application/json","X-Transfer-Id":id},
      body:JSON.stringify(body),
    });
    async function reportHeaderFailure(stage,error) {
      let section={identity:"report_identity",list:"report_read",shape:"report_shape",
        delivery:"report_delivery",partial:"report_partial"}[stage];
      if (stage==="identity" && identityReasonsSupported) {
        const status=Number(error?.status ?? error?.statusCode ?? error?.response?.status);
        if (status===401 || status===403) section="report_identity_denied";
        else if (status===429) section="report_identity_rate";
        else if (controller.signal.aborted) section="report_identity_timeout";
        else if (error?.message==="invalid Spotify user identity") section=identityShapeSupported?"report_identity_alias":"report_identity_format";
        else if (error?.message==="invalid Spotify account proof") section=identityShapeSupported?"report_identity_proof":"report_identity_format";
        else if (error?.message==="account changed") section="report_identity_changed";
      }
      if (!reportsSupported || !section) return;
      const reportController=new AbortController();
      const timeout=setTimeout(()=>reportController.abort(),750);
      try { await localPost("/account-ticket",offer,{section},reportController.signal); }
      catch { /* Reporting cannot prevent the existing recovery action. */ }
      finally { clearTimeout(timeout); }
    }
    const boundedOperation=operation=>new Promise((resolve,reject)=>{
      if (controller.signal.aborted) {reject(new Error("catalog cancelled"));return;}
      const stop=()=>reject(new Error("catalog cancelled"));
      controller.signal.addEventListener("abort",stop,{once:true});
      Promise.resolve().then(operation).then(resolve,reject)
        .finally(()=>controller.signal.removeEventListener("abort",stop));
    });
    try {
      const savedCatalog=makeNativeSavedCatalog(query=>boundedOperation(()=>S.Platform.LibraryAPI?.getTracks?.(query)));
      const boundedRead=url=>boundedOperation(()=>S.CosmosAsync.get(url));
      const playlistHeaders=async offset=>{
        const reply=await boundedRead("https://api.spotify.com/v1/me/playlists?limit=50&offset="+offset);
        if (reply?.error) throw Object.assign(new Error("Spotify rejected playlist headers"),{status:reply.error.status});
        return reply;
      };
      await launchSpotifyCatalog(offer);
      say(t("Открой перенос в Player и разреши чтение заголовков Spotify","Open transfers in Player and approve reading Spotify headers"));
      const stopped=()=>controller.signal.aborted;
      const pause=()=>new Promise(resolve=>setTimeout(resolve,550));
      const claim=async section=>{
        const response=await localPost("/account-ticket",offer,{section}).catch(error=>{
          if (controller.signal.aborted) throw error;
          return null;
        });
        if (!response) return {state:"waiting"};
        if (!response.ok) throw new Error("Player declined catalog request");
        return response.json();
      };
      const account=async()=>{
        const me=await boundedRead("https://api.spotify.com/v1/me");
        if (me?.error && typeof me.error==="object") {
          throw Object.assign(new Error("Spotify rejected account profile"),{status:me.error.status});
        }
        return {userId:me?.id,accountId:me?.account_id};
      };
      let pinnedIdentity,allowBulk=false,bulkStarted=false,savedAccepted=false,partial=false;
      try {
        await runPlayerCatalogTransfer({
          stopped,pause,claim,account,onStage:stage=>{catalogStage=stage;},capture:id=>{pinnedIdentity=id;},
          enableBulk:()=>{allowBulk=true;},onAccepted:kind=>{if(kind==="saved")savedAccepted=true;},
          onGrant:grant=>{
              if(grant.reportPhases===true)reportsSupported=true;
              if(grant.reportIdentityReasons===true)identityReasonsSupported=true;
              if(grant.reportIdentityShapeV2===true)identityShapeSupported=true;
            },
          page:(kind,offset)=>kind==="saved" ? savedCatalog.header() : playlistHeaders(offset),
          post:async packet=>{
            const response=await localPost("/account-page",packet.ticket,packet);
            if (response.status!==202) throw new Error("Player declined catalog page");
          },
        });
      } catch (error) {
        // A provider read/shape failure must not discard the accepted Saved header.
        // Never continue after cancellation, changed identity or refused local delivery.
        const status=error?.status ?? error?.response?.status;
        const recoverable=catalogStage==="shape" ||
          (catalogStage==="list" && [502,503,504].includes(status));
        if (!savedAccepted || !pinnedIdentity || stopped() || !recoverable) throw error;
        partial=true;
        allowBulk=false;
        await reportHeaderFailure("partial");
      }
      headersSent=true;
      if (partial) say(t("Плейлисты не загрузились. «Любимые» доступны для отдельного просмотра в Player.",
        "Playlists did not load. Liked Songs are available to review in Player."),true);
      else say(t("Заголовки переданы. Выбери список в Player, чтобы показать треки.","Headers sent. Select a list in Player to view its tracks."));
      if (pinnedIdentity) {
        clearTimeout(timer);
        timer=setTimeout(()=>controller.abort(),65000);
        await runPlayerDetailsTransfer({
          identity:pinnedIdentity,stopped,pause,claim,account,allowBulk,
          onBulk:state=>{
            if(state==="reading" && !bulkStarted){
              bulkStarted=true;
              clearTimeout(timer);
              timer=setTimeout(()=>controller.abort(),12*60*1000);
            }
          },
          revision:async target=>(await boundedRead("https://api.spotify.com/v1/playlists/"+target.id+"?fields=snapshot_id"))?.snapshot_id,
          page:(target,offset)=>target.kind==="saved" ? savedCatalog.page(offset)
             : boundedRead("https://api.spotify.com/v1/playlists/"+target.id+"/items?limit=50&offset="+offset),
          post:async packet=>{
            const response=await localPost("/account-page",packet.ticket,packet);
            if(response.status===403) return false;
            if(response.status!==202) throw new Error("Player declined selected list");
            return true;
          },
        });
      }
    } catch (error) {
      if (!headersSent) await reportHeaderFailure(catalogStage,error);
      // Attach only a fixed phase label, never provider errors, identity, or local tickets.
      const stageLabel={
        launch:t("запуск Player","Player launch"),
        claim:t("разрешение Player","Player approval"),
        identity:t("профиль Spotify","Spotify profile"),
        list:t("чтение списка","list read"),
        shape:t("формат списка","list format"),
        delivery:t("передача в Player","delivery to Player"),
      }[catalogStage];
      if (!headersSent && error?.message !== "account changed" &&
          Number(error?.status ?? error?.statusCode ?? error?.response?.status) !== 429 &&
          ["identity","list","shape","delivery"].includes(catalogStage)) {
        const note=t("Каталог не загрузился. Можно отдельно передать «Любимые» в Player для просмотра. Spotify не изменится.",
          "The catalog didn't load. You can send Liked Songs separately to preview them in Player. Spotify won't change.");
        try {
          playerDialog(note,t("Передать «Любимые»","Send Liked Songs"),
            () => transferToPlayer(["spotify:collection:tracks"], undefined, {desktopSavedOnly:true}));
        } catch { /* Notification below still identifies the failing stage. */ }
      }
      if (!headersSent && stageLabel) {
        say(t("Каталог Spotify не передан. Этап: ","Spotify catalog not sent. Stage: ")+stageLabel+".",true);
        return;
      }
      // Do not surface provider errors that might contain a private URL or account details.
      say(error?.message==="account changed"
        ? t("Аккаунт Spotify сменился. Передача остановлена.","Spotify account changed. Transfer stopped.")
        : error?.message==="playlist changed" ? t("Плейлист изменился. Открой его заново.","The playlist changed. Open it again.")
        : headersSent && controller.signal.aborted ? t("Чтение выбранного списка завершено или истекло.", "Selected-list read ended or expired.")
        : t("Каталог не передан. Проверь разрешение в Player и доступ к библиотеке Spotify.",
          "Catalog not sent. Check the approval in Player and Spotify library access."),true);
    } finally {
      clearTimeout(timer);
      controller.abort();
      sendingPlayerCatalog=false;
    }
  }


  async function requestPlayerLaunch(id, kind = "import") {
    const route = kind === "import" ? "player-preview" :
      kind === "spotify-catalog" && typeof id === "string" && /^[a-f0-9]{32}$/.test(id) ? "player-catalog" : null;
    if (!route) return false;
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 900);
    try {
      const result = await fetch("http://127.0.0.1:38519/spotify/" + route, {
        method: "POST",
        redirect: "error",
        credentials: "omit",
        signal: controller.signal,
        headers: { "Content-Type": "application/json", "X-Transfer-Id": id },
        body: JSON.stringify(id),
      });
      return result.status === 202;
    } catch {
      return false;
    } finally {
      clearTimeout(timeout);
    }
  }

  async function launchSpotifyCatalog(offer) {
    if (!await requestPlayerLaunch(offer, "spotify-catalog")) {
      openPlayerImport(offer, "spotify-catalog");
    }
  }

  async function sendPlayerPacket(packet, id = uuidV4(), launch = true) {
    if (launch && !await requestPlayerLaunch(id)) openPlayerImport(id);
    const endpoint = "http://127.0.0.1:38518/v1/import";
    const controller = new AbortController();
    const attempts = launch ? 6 : 8;
    const timeout = setTimeout(() => controller.abort(), launch ? 10000 : 30000);
    const body = JSON.stringify(packet);
    let response, result;
    try {
      for (let attempt = 0; attempt < attempts; attempt++) {
        try {
          response = await fetch(endpoint, {
            method: "POST",
            redirect: "error",
            credentials: "omit",
            signal: controller.signal,
            headers: { "Content-Type": "application/json", "X-Transfer-Id": id },
            body,
          });
          if (response.status !== 403) break;
        } catch {
          if (controller.signal.aborted || attempt === attempts - 1) return false;
        }
        if (attempt < attempts - 1) {
          await new Promise((r) => setTimeout(r, Math.min(250 * 2 ** attempt, 2000)));
        }
      }
      if (response?.status === 202) result = await response.json();
    } finally {
      clearTimeout(timeout);
    }
    if (response?.status === 413) {
      throw new Error(t("Список слишком велик: разделите его на части или передайте экспортом", "List is too large: split it into smaller parts or use an export"));
    }
    if (response?.status === 403) return false;
    if (response?.status !== 202) throw new Error("HTTP " + (response?.status ?? "network error"));
    if (result?.previewId !== id) {
      throw new Error(t("Ответ Player содержит неверный previewId", "Player response has a mismatched previewId"));
    }
    say(t("Список передан в Крутой Player для просмотра", "List sent to Krutoi Player for review"));
    return true;
  }

  function playerDialog(note, actionLabel, action, link) {
    const dialog = document.createElement("dialog");
    dialog.className = "vgd-player-confirm";
    dialog.setAttribute("aria-label", PLAYER_NAME);
    const message = document.createElement("p");
    message.textContent = note;
    dialog.append(message);
    if (link) {
      const field = document.createElement("input");
      field.readOnly = true;
      field.value = link;
      field.setAttribute("aria-label", t("Ссылка для запуска Player", "Player launch link"));
      const copy = document.createElement("button");
      copy.type = "button";
      copy.textContent = t("Скопировать ссылку", "Copy link");
      copy.onclick = async () => {
        try {
          if (S.Platform.ClipboardAPI?.copy) await S.Platform.ClipboardAPI.copy(link);
          else await navigator.clipboard.writeText(link);
          say(t("Ссылка скопирована", "Link copied"));
        } catch {
          field.select();
          say(t("Нажмите Ctrl+C, чтобы скопировать ссылку", "Press Ctrl+C to copy the link"));
        }
      };
      const open = document.createElement("a");
      open.href = link;
      open.className = "vgd-player-open";
      open.textContent = t("Открыть Player", "Open Player");
      dialog.append(field, open, copy);
    }
    const primary = document.createElement("button");
    primary.type = "button";
    primary.textContent = actionLabel;
    primary.onclick = () => {
      dialog.close();
      void action();
    };
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.textContent = t("Отмена", "Cancel");
    cancel.onclick = () => dialog.close();
    dialog.addEventListener("close", () => dialog.remove(), { once: true });
    dialog.append(cancel, primary);
    document.body.append(dialog);
    dialog.showModal();
    primary.focus();
  }

  function offerPlayerSend(packet, note) {
    const id = uuidV4();
    const send = async (launch) => {
      try {
        if (await sendPlayerPacket(packet, id, launch)) return;
        // Some Spotify desktop versions refuse external protocols from XPUI.
        // Use the same one-time URI so Player can still authorize this exact packet.
        playerDialog(t(
          "Нажмите «Открыть Player», затем «Отправить». Если Spotify не открывает Player, скопируйте ссылку, нажмите Win+R, вставьте её и нажмите Enter.",
          "Click Open Player, then Send. If Spotify will not open Player, copy the link and press Win+R, paste it, then press Enter."
        ), t("Отправить", "Send"), () => send(false), `krutoy-player://import/${id}`);
      } catch (error) {
        say(t("Не удалось передать в Крутой Player: ", "Couldn't send to Krutoi Player: ") + error.message, true);
      }
    };
    if (!note && navigator.userActivation?.isActive !== false) return send(true);
    // Collecting a long list can outlast the click that allows Spotify to open a Windows app.
    playerDialog(
      note || t("Список готов. Откройте Player для просмотра.", "The list is ready. Open Player to review it."),
      t("Открыть Крутой Player", "Open Krutoi Player"), () => send(true)
    );
  }

  async function transferToPlayer(uris, contextUri, {desktopSavedOnly=false}={}) {
    const uri = uris?.[0] || contextUri;
    try {
      if (desktopSavedOnly && !isLiked(uri)) return;
      let name = "", tracks = [], total, collectionId = null;
      if (uris?.length > 1 && uris.every(isTrack)) {
        name = t("Spotify — выбранные треки", "Spotify — selected tracks");
        tracks = await tracksInfo(uris);
        tracks.forEach((item, index) => { if (item) item.idx = index + 1; });
        total = uris.length;
      } else if (isTrack(uri)) {
        const item = await trackInfo(uri);
        if (!item) return say(t("Не удалось прочитать данные трека", "Couldn't read the track details"), true);
        name = item.title;
        item.idx = 1;
        tracks = [item];
        total = 1;
      } else if (isPlaylist(uri)) {
        const result = await playlist(uri, {desktopOnly:true});
        name = result.name;
        tracks = result.tracks;
        total = typeof result.total === "number" ? result.total : undefined;
        collectionId = idOf(uri) || null;
      } else if (isAlbum(uri)) {
        const result = await album(uri);
        name = result.name;
        tracks = result.tracks;
        total = result.totalKnown ? result.total : undefined;
        collectionId = idOf(uri) || null;
      } else if (isLiked(uri)) {
        name = t("Любимые треки", "Liked Songs");
        tracks = await liked(true, (knownTotal) => { total = knownTotal; }, {desktopOnly:desktopSavedOnly});
      } else {
        return say(t("Этот список нельзя передать", "This list can't be sent"), true);
      }
      const packetTracks = tracks
        .filter((item) => item?.id && Number.isInteger(item.idx) && item.idx > 0)
        .map((item) => ({
          id: item.id,
          position: item.idx - 1,
          title: item.title,
          artists: item._playerArtists,
          durationMs: item._playerDurationMs,
          isrc: typeof item.isrc === "string" && /^[A-Z]{2}[A-Z0-9]{3}\d{7}$/i.test(item.isrc) ? item.isrc : undefined,
          ...item._playerContext,
        }));
      if (!packetTracks.length) return say(t("Нет позиций с доступными ID и порядком", "No entries have both an available ID and position"), true);
      const knownTotal = typeof total === "number" && Number.isFinite(total) && total >= 0;
      const complete = knownTotal && packetTracks.length === total &&
        packetTracks.every((item, index) => item.position === index);
      const note = complete ? "" : t(
        `Список может быть неполным: передаётся ${packetTracks.length} позиций${knownTotal ? ` из ${total}` : ", общее число неизвестно"}.`,
        `The list may be incomplete: sending ${packetTracks.length} entries${knownTotal ? ` of ${total}` : ", total unknown"}.`
      );
      await offerPlayerSend({
        v: 1,
        provider: "spotify",
        collectionId,
        name,
        ...(knownTotal ? { reportedTotal: total } : {}),
        complete,
        observedAt: new Date().toISOString(),
        coverage: { entries: complete ? "complete" : "partial", likes: "unknown", dislikes: "unknown", reposts: "unknown" },
        tracks: packetTracks,
      }, note);
    } catch (e) {
      say(t("Не удалось передать в Крутой Player: ", "Couldn't send to Krutoi Player: ") + (e?.message || e), true);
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
           ...(it.album || {}), ...m, artists: it.artists, trackNumber: it.trackNumber ?? m.track_number,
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
        if (r?.tracks?.length !== part.length) throw new Error("incomplete batch");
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
  async function playlist(uri, {desktopOnly=false}={}) {
    try {
      const tracks = [];
      let name = "", offset = 0, total, totalKnown = false;
      while (total === undefined || offset < total) {
        const r = await gql("fetchPlaylistContents", { uri, offset, limit: PAGE });
        if (r?.errors) throw new Error("GraphQL");
        const c = r?.data?.playlistV2?.content;
        const items = c?.items || [];
        // Общий размер читаем из сырого ответа до отбрасывания элементов без названия.
        const reported = c?.unfilteredTotalLength ?? c?.totalLength ?? c?.totalCount;
        if (typeof reported === "number" && Number.isFinite(reported)) {
          total = reported;
          totalKnown = true;
        } else {
          total = undefined;
        }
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
          if (item) tracks.push(withPlayerContext(item, it, { playlist: true }));
        }
        if (!items.length) break;
        offset += items.length;
        if (!totalKnown && items.length < PAGE) {
          total = offset;
          break;
        }
      }
      if (offset === 0) throw new Error("пусто");
      try {
        name = (await gql("fetchPlaylistMetadata", { uri }))?.data?.playlistV2?.name || "";
      } catch {}
      return { name: name || (desktopOnly ? "Spotify" : await playlistName(uri)), tracks, total: totalKnown ? total : undefined };
    } catch {}
    const api = S.Platform.PlaylistAPI;
    if (api?.getContents) {
      try {
        const meta = api.getMetadata ? await api.getMetadata(uri).catch(() => null) : null;
        const c = await api.getContents(uri, { limit: 100000, offset: 0 });
        const reported = c?.unfilteredTotalLength ?? c?.totalLength ?? c?.totalCount ?? c?.total;
        const tracks = (c?.items || [])
          .map((i, k) => {
            const local = localMetadata(i?.uri);
            const item = track(i?.uri, first(i?.name, local.title),
              first(artistNames(i?.artists).join(", "), local.artist), first(i?.album?.name, local.album),
              i?.duration?.milliseconds ?? i?.duration_ms ?? local.ms, albumCover(i), k + 1,
              first(i?.preview?.url, i?.preview_url, i?.audioPreview?.url), { ...i, ...(i?.album || {}) });
            return withPlayerContext(item, i, { playlist: true });
          })
          .filter(Boolean);
        if (tracks.length) return { name: meta?.name || (desktopOnly ? "Spotify" : await playlistName(uri)), tracks, total: typeof reported === "number" ? reported : undefined };
      } catch {}
    }
    if (desktopOnly) throw new Error(t("Spotify Desktop не предоставил этот плейлист", "Spotify Desktop did not supply this playlist"));
    // Последний вариант — Web API от имени клиента (по 100, сколько угодно страниц).
    const tracks = [];
    let url = `https://api.spotify.com/v1/playlists/${idOf(uri)}/tracks?limit=100`;
    let offset = 0, total;
    while (url) {
      const r = await S.CosmosAsync.get(url);
      const items = r?.items || [];
      if (typeof r?.total === "number") total = r.total;
      for (const [itemIndex, it] of items.entries()) {
        const t = it?.track;
        const local = localMetadata(t?.uri);
        const item = track(t?.uri, first(t?.name, local.title),
          first(artistNames(t?.artists).join(", "), local.artist), first(t?.album?.name, local.album),
          t?.duration_ms ?? local.ms, albumCover(t), offset + itemIndex + 1,
          first(t?.preview_url, t?.preview?.url), { ...t, ...(t?.album || {}) });
        if (item) tracks.push(withPlayerContext(item, it, { playlist: true }));
      }
      offset += items.length;
      url = r?.next;
    }
    return { name: await playlistName(uri), tracks, total };
  }

  async function playlistName(uri) {
    try {
      return (await S.CosmosAsync.get(`https://api.spotify.com/v1/playlists/${idOf(uri)}?fields=name`))?.name || "Spotify";
    } catch {
      return document.querySelector("h1")?.textContent?.trim() || "Spotify";
    }
  }

  /** «Любимые треки»: LibraryAPI → Web API /me/tracks. */
  async function liked(keepPositions = false, reportTotal, {desktopOnly=false}={}) {
    const lib = S.Platform.LibraryAPI;
    if (lib?.getTracks) {
      try {
        const r = await lib.getTracks({ limit: -1, offset: 0, sort: { field: "ADDED_AT", order: "DESC" } });
        const items = r?.items || [];
        if (items.length) {
          const totals = [r?.total, r?.totalLength, r?.unfilteredTotalLength].filter((value) => value != null);
          if (reportTotal && totals.length && totals.every((value) =>
            Number.isSafeInteger(value) && value >= items.length && value === totals[0])) {
            reportTotal(totals[0]);
          }
          const rows = keepPositions ? items : items.filter((i) => isTrack(i?.uri));
          return rows.map((i, k) => isTrack(i?.uri) ? withPlayerContext(track(i.uri, i.name, artistNames(i.artists).join(", "), i.album?.name,
            i.duration?.milliseconds, bestImage(i.album?.images), k + 1, undefined, { artists: i.artists }), i, { savedCollection: true }) : null);
        }
      } catch {}
    }
    if (desktopOnly) throw new Error(t("Spotify не дал прочитать «Любимые» в приложении", "Spotify Desktop did not supply Liked Songs"));
    const tracks = [];
    let url = "https://api.spotify.com/v1/me/tracks?limit=50";
    let position = 0;
    while (url) {
      const r = await S.CosmosAsync.get(url);
      for (const it of r?.items || []) {
        position++;
        const t = it?.track;
        if (t?.uri) tracks.push(withPlayerContext(track(t.uri, t.name, artistNames(t.artists).join(", "), t.album?.name, t.duration_ms, albumCover(t), keepPositions ? position : tracks.length + 1,
            first(t.preview_url, t.preview?.url), { ...t, ...(t.album || {}) }), it, { savedCollection: true }));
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
      const reportedTotal = a?.tracksV2?.unfilteredTotalLength ?? a?.tracksV2?.totalLength ?? a?.tracksV2?.totalCount ??
        a?.tracks?.unfilteredTotalLength ?? a?.tracks?.totalLength ?? a?.tracks?.totalCount ?? a?.tracks?.total;
      return {
        name,
        total: typeof reportedTotal === "number" ? reportedTotal : items.length,
        totalKnown: typeof reportedTotal === "number",
        tracks: items.map((it, k) => {
          const t = it?.track || it?.itemV2?.data || it?.itemV3?.data || it;
          const local = localMetadata(t?.uri);
          const artists = first(artistNames(t?.artists?.items || t?.artists || t?.identityTrait?.contributors?.items).join(", "), local.artist);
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
  const canPlayer = (uris, _uids, ctx) => {
    if (uris?.length > 1) return uris.every(isTrack);
    const u = uris?.[0] || ctx;
    return !!u && (isTrack(u) || isPlaylist(u) || isAlbum(u) || isLiked(u));
  };
  // Account-wide action: no playlist row or URI is required.
  try {
    if (S.Menu?.Item) new S.Menu.Item(t("Списки Spotify в Player","Spotify library in Player"),
      false, () => offerPlayerCatalog(), "share").register();
  } catch (e) {
    console.error("VGD: Player profile menu", e);
  }

  try {
    if (S.ContextMenu?.Item) new S.ContextMenu.Item(NAME, (uris, _uids, ctx) => download(uris, ctx), can, "download").register();
  } catch (e) {
    console.error("VGD: ContextMenu", e);
  }
  try {
    if (S.ContextMenu?.Item) {
      const singleLiked = (uris,_uids,ctx) => (uris?.length || 1)===1 && isLiked(uris?.[0] || ctx);
      new S.ContextMenu.Item(t("Передать «Любимые» в Крутой Player","Send Liked Songs to Krutoi Player"),
        (uris,_uids,ctx)=>transferToPlayer(uris,ctx,{desktopSavedOnly:true}),singleLiked,"share").register();
      new S.ContextMenu.Item(PLAYER_NAME,(uris,_uids,ctx)=>transferToPlayer(uris,ctx),
        (uris,uids,ctx)=>!singleLiked(uris,uids,ctx) && canPlayer(uris,uids,ctx),"share").register();
      new S.ContextMenu.Item(t("Списки Spotify в Player","Spotify library in Player"),()=>offerPlayerCatalog(),
        (uris,_uids,ctx)=>{
          const uri=uris?.[0] || ctx;
          return !!uri && (uris?.length || 1)===1 && isPlaylist(uri);
        },"share").register();
    }
  } catch (e) {
    console.error("VGD: Player ContextMenu", e);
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
    '[data-testid="tracklist-row"]:hover .vgd-track,.vgd-track-row:hover .vgd-track,.vgd-track:focus-visible{opacity:1}' +
    ".vgd-player-confirm{margin:auto;max-width:min(420px,90vw);border:0;border-radius:8px;padding:24px;" +
    "color:var(--text-base,#fff);background:var(--background-elevated-base,#242424)}" +
    ".vgd-player-confirm::backdrop{background:#0009}.vgd-player-confirm p{margin:0 0 16px}" +
    ".vgd-player-confirm input{box-sizing:border-box;width:100%;margin:0 0 8px;padding:8px;color:inherit;background:var(--background-base,#121212)}" +
    ".vgd-player-confirm button,.vgd-player-open{padding:8px 12px;margin:4px 8px 0 0;border-radius:20px;cursor:pointer}" +
    ".vgd-player-open{display:inline-block;color:var(--text-base,#fff);border:1px solid currentColor;text-decoration:underline}";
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

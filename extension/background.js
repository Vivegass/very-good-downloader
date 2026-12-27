// Very Good Downloader: передаёт ссылку в программу.
// 1) Окно открыто — POST на 127.0.0.1:38517, загрузка начинается сразу.
// 2) Программа закрыта — открываем ссылку vgd://add?url=…, Windows запускает её в фоне (без окна).
// Программа отвечает номером заявки; по нему страница узнаёт «скачано» (GET /status?t=…).

const APP = "http://127.0.0.1:38517";
const PLAYER = "http://127.0.0.1:38518/v1/import";

// Язык интерфейса: синхронизируется с полем "lang" из GET /status десктопной
// программы; пока она закрыта — язык браузера. Строки показываем парой ru/en.
let vgdLang = (navigator.language || "en").toLowerCase().startsWith("ru") ? "ru" : "en";
const t = (ru, en) => (vgdLang === "ru" ? ru : en);

/** Забрать язык из работающей программы (и запомнить для content-скриптов). */
async function syncLang() {
  try {
    const r = await fetch(APP + "/status", { headers: { "X-VGD": "1" } });
    if (!r.ok) return;
    const j = await r.json();
    if (j.lang === "ru" || j.lang === "en") {
      vgdLang = j.lang;
      await chrome.storage.local.set({ vgdLang });
    }
  } catch {
    /* программа закрыта — остаётся язык браузера */
  }
}
syncLang();

/** Чистая ссылка: для YouTube — без «микса», времени и меток. */
function cleanUrl(raw) {
  try {
    const u = new URL(raw);
    const host = u.hostname.replace(/^www\.|^m\./, "");
    if (host === "youtube.com" && u.pathname === "/watch" && u.searchParams.get("v")) {
      const list = u.searchParams.get("list");
      const out = new URL("https://www.youtube.com/watch");
      out.searchParams.set("v", u.searchParams.get("v"));
      // Обычный плейлист оставляем (программа решит по настройке), «микс» RD… — нет.
      if (list && !list.startsWith("RD")) out.searchParams.set("list", list);
      return out.toString();
    }
    if (host === "youtu.be") {
      return "https://www.youtube.com/watch?v=" + u.pathname.slice(1);
    }
    return u.toString();
  } catch {
    return raw;
  }
}

async function post(payload) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 3000);
  try {
    const r = await fetch(APP + "/add", {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-VGD": "1" },
      body: JSON.stringify(payload),
      signal: ctrl.signal,
    });
    return r.ok;
  } catch {
    return false;
  } finally {
    clearTimeout(timer);
  }
}

/** Отправить; ответ программы ({ok, added, ticket}) или null. */
async function postJson(payload) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 3000);
  try {
    const r = await fetch(APP + "/add", {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-VGD": "1" },
      body: JSON.stringify(payload),
      signal: ctrl.signal,
      ...(payload.statusVerifier ? { credentials: "omit", redirect: "error", cache: "no-store" } : {}),
    });
    if (!r.ok) return null;
    return r.ok ? await r.json().catch(() => ({ ok: true })) : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

/** Состояние заявки: queued / running / done / error / unknown; null — программа не отвечает. */
async function ticketStatus(ticket) {
  try {
    const r = await fetch(APP + "/status?t=" + encodeURIComponent(ticket), { headers: { "X-VGD": "1" } });
    return r.ok ? await r.json() : null;
  } catch {
    return null;
  }
}

/** Витринный раздел SoundCloud (нет трека/сета/профиля)? stream, feed, you, charts,
 *  search, discover, settings… — в программу не отправляем. */
function hex32(value) {
  return typeof value === "string" && /^[0-9a-f]{64}$/.test(value);
}
function popupSender(sender) {
  return sender.id === chrome.runtime.id && sender.url === chrome.runtime.getURL("popup.html") && !sender.tab;
}
async function privateTicketStatus(ticket, proof) {
  if (!Number.isSafeInteger(ticket) || ticket <= 0 || !hex32(proof)) return { state: "unknown" };
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 3000);
  try {
    const r = await fetch(APP + "/queue-status?t=" + String(ticket), {
      headers: { "X-VGD": "1", "X-VGD-Status-Proof": proof },
      credentials: "omit", redirect: "error", cache: "no-store", signal: ctrl.signal,
    });
    if (!r.ok) return { state: "unknown" };
    return await r.json();
  } catch {
    return { state: "offline" };
  } finally {
    clearTimeout(timer);
  }
}
function isScShowcase(rawUrl) {
  try {
    const u = new URL(rawUrl);
    if (!/(^|\.)soundcloud\.com$/i.test(u.hostname)) return false;
    const first = u.pathname.split("/").filter(Boolean)[0] || "";
    return !first || ["discover", "stream", "feed", "you", "charts", "search", "settings", "messages", "notifications", "upload", "pro", "pages"].includes(first.toLowerCase());
  } catch {
    return false;
  }
}

/** Отправить ссылку; если программа не отвечает — запустить её через vgd://. */
async function download(rawUrl, tabId, statusVerifier) {
  const url = cleanUrl(rawUrl);
  if (!/^https?:\/\//i.test(url)) return { ok: false, error: t("это не ссылка на страницу", "this is not a page link") };
  // Окно входа в аккаунт (программа открывает сайт с меткой #vgd-login, чтобы взять куки) —
  // не загрузка: никогда не идёт в очередь.
  if (url.includes("#vgd-login")) return { ok: false, error: t("это окно входа, а не загрузка", "this is a sign-in window, not a download") };
  // Главная bandcamp.com без трека/альбома — тоже не загрузка (иначе «Unsupported URL» в очереди).
  if (/^https?:\/\/(www\.)?bandcamp\.com\/?([?#].*)?$/i.test(url)) {
    return { ok: false, error: t("откройте на Bandcamp трек или альбом", "open a track or album on Bandcamp") };
  }
  // Витрины SoundCloud — то же самое: контент только у трека, плейлиста или профиля артиста.
  if (isScShowcase(url)) {
    return { ok: false, error: t("откройте на SoundCloud трек, плейлист или профиль", "open a track, playlist or profile on SoundCloud") };
  }
  const res = await postJson(statusVerifier ? { url, statusVerifier } : { url });
  if (res) {
    flash(tabId, "✓", "#2e7d32");
    return { ok: true, via: "app", ticket: res.ticket, statusVersion: res.statusVersion };
  }
  // Окно закрыто: открываем свою вкладку, она запускает программу через vgd:// и сама закрывается.
  await chrome.tabs.create({ url: chrome.runtime.getURL("launch.html?u=" + encodeURIComponent(url)) });
  flash(tabId, "…", "#555555");
  return { ok: true, via: "launch" };
}

function flash(tabId, text, color) {
  if (tabId === undefined) return;
  chrome.action.setBadgeBackgroundColor({ tabId, color });
  chrome.action.setBadgeText({ tabId, text });
  setTimeout(() => chrome.action.setBadgeText({ tabId, text: "" }), 2500);
}

// Значок расширения: скачать то, что открыто во вкладке (YouTube, Pinterest, TikTok, VK…).
chrome.action.onClicked.addListener((tab) => {
  if (tab.url) download(tab.url, tab.id);
});

// Меню правой кнопки: ссылка, видео на странице или сама страница.
function createMenus() {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: "vgd-link",
      title: t("Скачать ссылку в Very Good Downloader", "Download link with Very Good Downloader"),
      contexts: ["link"],
    });
    chrome.contextMenus.create({
      id: "vgd-page",
      title: t("Скачать видео со страницы в Very Good Downloader", "Download page video with Very Good Downloader"),
      contexts: ["page", "video", "image"],
    });
  });
}
chrome.runtime.onInstalled.addListener(() => syncLang().then(createMenus));
chrome.runtime.onStartup.addListener(() => syncLang().then(createMenus));

chrome.contextMenus.onClicked.addListener((info, tab) => {
  const url = info.menuItemId === "vgd-link" ? info.linkUrl : info.pageUrl || (tab && tab.url);
  if (url) download(url, tab && tab.id);
});

// Durable per-request queue. Keeping a record until the desktop echoes its requestId
// makes retries safe across worker termination and lost acknowledgements.
const QUEUE_PREFIX = "vgd-pending:";
let queueWork = Promise.resolve();

async function enqueue(payload) {
  const requestId = payload.requestId || uuidV4();
  const record = { requestId, payload: { ...payload, requestId }, createdAt: Date.now() };
  await chrome.storage.local.set({ [QUEUE_PREFIX + requestId]: record });
  return record;
}

function withQueueLock(task) {
  const operation = queueWork.catch((error) => {
    console.error("VGD queue operation failed:", error);
  }).then(task);
  queueWork = operation;
  return operation;
}

async function submitQueued(record) {
  return withQueueLock(async () => {
    const response = await postJson(record.payload);
    if (!response || response.accepted !== true || response.requestId !== record.requestId) return null;
    await chrome.storage.local.remove(QUEUE_PREFIX + record.requestId);
    return response;
  });
}

function drainQueue() {
  return withQueueLock(async () => {
    const all = await chrome.storage.local.get(null);
    const records = Object.entries(all)
      .filter(([key, value]) => key.startsWith(QUEUE_PREFIX) && value && value.payload)
      .sort((a, b) => a[1].createdAt - b[1].createdAt);
    let failed = false;
    for (const [key, record] of records) {
      const result = await postJson(record.payload);
      if (result && result.accepted === true && result.requestId === record.requestId) {
        await chrome.storage.local.remove(key);
      } else failed = true;
    }
    return { ok: !failed, pending: failed };
  });
}

// Migrate the former volatile singleton without losing its playlist data.
function migrateLegacyPending() {
  return withQueueLock(async () => {
    const { pending } = await chrome.storage.session.get("pending");
    if (!pending) return;
    const requestId = pending.requestId || uuidV4();
    const stablePending = { ...pending, requestId };
    // Persist the ID in the legacy slot first, so a failed local write/remove
    // cannot cause a retry to create a different request identity.
    await chrome.storage.session.set({ pending: stablePending });
    const record = { requestId, payload: stablePending, createdAt: Date.now() };
    await chrome.storage.local.set({ [QUEUE_PREFIX + requestId]: record });
    await chrome.storage.session.remove("pending");
  });
}
void migrateLegacyPending().then(drainQueue).catch((error) => console.error("VGD queue migration failed:", error));

// Список треков (VK), который ждёт запуска программы.

async function sendTracks(msg) {
  const payload = { name: msg.name, service: msg.service || "VK", tracks: msg.tracks, diag: msg.diag };
  if (msg.target === "player") return sendPlayerTracks(msg);
  // Persist first and carry this ID through the first post, retries and restart.
  const record = await withQueueLock(() => enqueue(payload));
  const res = await submitQueued(record);
  if (res) return { ok: true, via: "app", ticket: res.ticket };
  await chrome.tabs.create({ url: chrome.runtime.getURL("launch.html?u=") });
  return { ok: true, via: "launch" };
}

function uuidV4() {
  if (typeof crypto === "undefined" || !crypto.getRandomValues) throw new Error("secure-random-unavailable");
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = [...bytes].map((v) => v.toString(16).padStart(2, "0"));
  return `${hex.slice(0, 4).join("")}-${hex.slice(4, 6).join("")}-${hex.slice(6, 8).join("")}-${hex.slice(8, 10).join("")}-${hex.slice(10).join("")}`;
}

const PLAYER_PROVIDERS = {
  spotify: "spotify", soundcloud: "soundcloud", vk: "vk",
};

// Forward only K07.h observations; this message cannot assert an account or permissions.
const PLAYER_COVERAGE = new Set(["complete", "partial", "unknown"]);
const PLAYER_AFFINITY = new Set(["neutral", "like", "dislike", "unknown"]);
const PLAYER_CONTEXT_ID = /^[A-Za-z0-9._:-]{1,512}$/;

function playerDate(value) {
  if (value === null) return null;
  if (typeof value !== "string" ||
      !/^\d{4}-\d{2}-\d{2}(?:T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?(?:Z|[+-]\d{2}:\d{2}))?$/i.test(value) ||
      value.startsWith("0000-") || !Number.isFinite(Date.parse(value)) ||
      new Date(value.slice(0, 10)).toISOString().slice(0, 10) !== value.slice(0, 10)) return undefined;
  return value;
}

function copyPlayerTrackContext(item, track) {
  if (typeof track.entryId === "string" && PLAYER_CONTEXT_ID.test(track.entryId)) item.entryId = track.entryId;
  for (const key of ["addedAt", "reactedAt"]) {
    const value = playerDate(track[key]);
    if (value !== undefined) item[key] = value;
  }
  for (const key of ["saved", "reposted"]) {
    if (typeof track[key] === "boolean" || track[key] === null) item[key] = track[key];
  }
  if (PLAYER_AFFINITY.has(track.affinity) || track.affinity === null) item.affinity = track.affinity;
  if (typeof track.isrc === "string" && /^[A-Z]{2}[A-Z0-9]{3}\d{7}$/i.test(track.isrc)) item.isrc = track.isrc;
  if (typeof track.version === "string" && track.version.trim() && track.version.length <= 128 &&
      !/[\u0000-\u001f\u007f-\u009f]|:[\\/]|^[\\/]/u.test(track.version)) item.version = track.version;
  if (Array.isArray(track.workIds)) {
    const ids = track.workIds.slice(0, 16).filter(value => typeof value === "string" && PLAYER_CONTEXT_ID.test(value));
    if (ids.length) item.workIds = [...new Set(ids)];
  }
}

function playerPacket(msg) {
  const provider = PLAYER_PROVIDERS[String(msg.service || "").toLowerCase()];
  if (!provider || !Array.isArray(msg.tracks)) return null;
  const tracks = msg.tracks.map((track, position) => {
    track = track && typeof track === "object" ? track : {};
    const soundcloud = provider === "soundcloud";
    const artists = soundcloud
      ? (typeof track.metadata_artist === "string" ? [track.metadata_artist] : [])
      : (Array.isArray(track.artists) ? track.artists : []);
    const item = {
      position: track.position ?? position,
      title: typeof track.title === "string" ? track.title : "",
      artists: artists.filter((x) => typeof x === "string" && x.trim()).map((x) => x.trim()),
    };
    if (typeof track.id === "string" && /^[A-Za-z0-9:_-]+$/.test(track.id.trim())) item.id = track.id.trim();
    const duration = Number.isFinite(track.durationMs) ? track.durationMs :
      !soundcloud && Number.isFinite(track.duration) ? Math.round(track.duration * 1000) : null;
    if (duration !== null && duration >= 0) item.durationMs = duration;
    copyPlayerTrackContext(item, track);
    return item;
  });
  const packet = {
    v: 1, provider,
    collectionId: typeof msg.collectionId === "string" && /^[A-Za-z0-9:_-]+$/.test(msg.collectionId) ? msg.collectionId : null,
    name: typeof msg.name === "string" ? msg.name : "",
    reportedTotal: Number.isSafeInteger(msg.reportedTotal) && msg.reportedTotal >= tracks.length ? msg.reportedTotal : null,
    complete: msg.complete === true && msg.reportedTotal === tracks.length && tracks.every((t, i) => t.position === i),
    tracks,
  };
  const observedAt = playerDate(msg.observedAt);
  if (observedAt !== undefined) packet.observedAt = observedAt;
  if (msg.coverage && typeof msg.coverage === "object") {
    const coverage = {};
    for (const key of ["entries", "likes", "dislikes", "reposts"]) {
      const value = msg.coverage[key];
      if (PLAYER_COVERAGE.has(value)) {
        coverage[key] = key === "entries" && value === "complete" && !packet.complete ? "partial" : value;
      }
    }
    if (Object.keys(coverage).length) packet.coverage = coverage;
  }
  return packet;
}

function playerError(status) {
  if (status === 403) return t("сессия импорта не принята Player", "Player rejected the import session");
  if (status === 410) return t("время ожидания запуска Player истекло", "Player launch wait expired");
  if (status === 409) return t("эта передача уже принята Player", "Player already accepted this transfer");
  if (status === 413) return t("список слишком велик для передачи", "the list is too large to transfer");
  if (status === 422) return t("Player не принял данные списка", "Player rejected the list data");
  return t("порт Player 38518 занят или Player недоступен", "Player port 38518 is busy or Player is unavailable");
}

async function sendPlayerTracks(msg) {
  const packet = playerPacket(msg);
  if (!packet) return { ok: false, error: t("этот список не поддерживается для Player", "this list is not supported by Player") };
  let transferId;
  try { transferId = uuidV4(); }
  catch { return { ok: false, error: t("нет криптографического генератора случайных чисел", "secure random generator is unavailable") }; }
  const deadline = Date.now() + 30000;
  let launchTab;
  try {
    launchTab = await chrome.tabs.create({ url: chrome.runtime.getURL(`launch.html?player=${transferId}`) });
  } catch {
    return { ok: false, error: t("не удалось запустить Крутой Player", "couldn't launch Krutoi Player") };
  }
  if (Date.now() >= deadline) return { ok: false, error: playerError(0) };
  const body = JSON.stringify(packet);
  let lastStatus = 0;
  while (Date.now() < deadline) {
    try {
      const remaining = deadline - Date.now();
      const response = await fetch(PLAYER, {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-Transfer-Id": transferId },
        body,
        signal: AbortSignal.timeout(Math.max(1, remaining)),
        redirect: "error",
        credentials: "omit",
      });
      if (Date.now() >= deadline) return { ok: false, error: playerError(0) };
      lastStatus = response.status;
      if (response.status === 202) {
        const accepted = await response.json().catch(() => ({}));
        if (Date.now() >= deadline) return { ok: false, error: playerError(0) };
        if (accepted.previewId !== transferId) {
          return { ok: false, error: t("Player вернул некорректный ответ", "Player returned an invalid response") };
        }
        if (launchTab?.id !== undefined) void chrome.tabs.remove(launchTab.id).catch(() => {});
        return { ok: true, previewId: accepted.previewId };
      }
      if (response.status === 413) {
        return { ok: false, error: t("список слишком велик; разделите его на части или передайте через экспорт", "the list is too large; split it into smaller lists or transfer it by export") };
      }
      if ([409, 410, 422].includes(response.status)) return { ok: false, error: playerError(response.status) };
      if (response.status === 403) {
        await new Promise((resolve) => setTimeout(resolve, 500));
        continue;
      }
      if (response.status < 500) return { ok: false, error: playerError(response.status) };
    } catch { /* Player ещё запускается; ограниченный повтор только для ожидания транспорта. */ }
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  return { ok: false, error: playerError(lastStatus) };
}

// Вход в YouTube / SoundCloud / Bandcamp для программы (login.js): куки сайта → POST /cookies на 127.0.0.1.
// Программа берёт их, только если в ней включено «брать звук от аккаунта»; иначе отвечает unwanted.
const COOKIE_SITES = {
  youtube: ["youtube.com"],
  soundcloud: ["soundcloud.com"],
  bandcamp: ["bandcamp.com"],
};

/** Запрос к программе; ответ JSON или null (не запущена). */
async function askApp(method, path, body) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), 4000);
  try {
    const r = await fetch(APP + path, {
      method,
      headers: { "Content-Type": "application/json", "X-VGD": "1" },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: ctrl.signal,
    });
    return r.ok ? await r.json() : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

async function syncCookies(service, force) {
  const domains = COOKIE_SITES[service];
  if (!domains || !chrome.cookies) return { state: "error", error: t("браузер не дал доступ к кукам", "the browser denied cookie access") };
  const key = "cookies-next-" + service;
  const now = Date.now();
  if (!force) {
    const next = (await chrome.storage.local.get(key))[key] || 0;
    if (now < next) return { state: "skipped" };
  }
  // Сначала спрашиваем, нужен ли программе вход: если нет — куки из браузера не уходят вовсе.
  const asked = await askApp("GET", "/cookies?service=" + service);
  if (!asked || asked.state !== "wanted") {
    const res = asked || { state: "offline" };
    await chrome.storage.local.set({ [key]: now + (res.state === "offline" ? 2 : 30) * 60 * 1000 });
    return res;
  }
  const cookies = [];
  const seenCookies = new Set();
  const collect = (c) => {
    // Одна кука Chrome может отдать под разными запросами — дублей программе не шлём.
    const key = `${c.domain}|${c.path}|${c.name}`;
    if (seenCookies.has(key)) return;
    seenCookies.add(key);
    cookies.push({
      domain: c.domain,
      path: c.path,
      secure: c.secure,
      hostOnly: c.hostOnly,
      expirationDate: c.expirationDate || 0,
      name: c.name,
      value: c.value,
    });
  };
  for (const domain of domains) {
    // Bandcamp: кука identity живёт на голом bandcamp.com, куда редиректит
    // страница после логина; одного запроса по домену для неё мало — спрашиваем
    // и по URL корня, и по домену, объединяя без дублей.
    const queries =
      service === "bandcamp"
        ? [{ url: "https://bandcamp.com" }, { domain: "bandcamp.com" }]
        : [{ domain }];
    for (const q of queries) {
      for (const c of await chrome.cookies.getAll(q)) collect(c);
    }
  }
  const res = (await askApp("POST", "/cookies", { service, cookies })) || { state: "offline" };
  // Программа закрыта — попробуем при следующем открытии сайта через 2 минуты, иначе через полчаса.
  await chrome.storage.local.set({ [key]: now + (res.state === "offline" ? 2 : 30) * 60 * 1000 });
  return res;
}

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (!msg) return;
  if (msg.type === "vgd-cookies") {
    syncCookies(msg.service, !!msg.force).then(reply, (e) => reply({ state: "error", error: String(e) }));
    return true;
  }
  // Кнопка на странице YouTube (youtube.js).
  if (msg.type === "vgd-download") {
    if (msg.target === "player") {
      reply({ ok: false, error: t("передача ссылки в Player появится отдельно; отправьте список", "link handoff to Player is not available yet; send a list") });
      return;
    }
    const verifier = popupSender(sender) && hex32(msg.statusVerifier) ? msg.statusVerifier : undefined;
    download(msg.url, sender.tab && sender.tab.id, verifier).then(reply);
    return true; // ответ придёт асинхронно
  }
  // Страница спрашивает, скачалось ли (common.js → watch).
  if (msg.type === "vgd-private-status") {
    if (!popupSender(sender)) { reply({state:"unknown"}); return; }
    privateTicketStatus(msg.ticket, msg.proof).then(reply);
    return true;
  }
  if (msg.type === "vgd-status") {
    ticketStatus(msg.ticket).then((s) => reply(s || { state: "offline" }));
    return true;
  }
  // Сохранить файл (обложку) в «Загрузки» браузера.
  if (msg.type === "vgd-save-file") {
    chrome.downloads
      .download({ url: msg.url, filename: (msg.name || "cover.jpg").replace(/[\\/:*?"<>|]/g, "_") })
      .then(() => reply({ ok: true }))
      .catch(() => reply({ ok: false }));
    return true;
  }
  // Кнопка «скачать плейлист» в VK (vk.js).
  if (msg.type === "vgd-tracks") {
    sendTracks(msg).then(reply, (e) => reply({ ok: false, error: String(e) }));
    return true;
  }
  // launch.js: program is up — drain durable queue in serialized request order.
  if (msg.type === "vgd-app-up") {
    drainQueue().then(reply, (e) => reply({ ok: false, error: String(e), pending: true }));
    return true;
  }
});

chrome.runtime.onStartup.addListener(() => {
  migrateLegacyPending().then(drainQueue).catch((error) => console.error("VGD queue startup failed:", error));
});

// Сообщаем программе, что расширение установлено (она покажет это в настройках).
function hello() {
  fetch(APP + "/hello", {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-VGD": "1" },
    body: JSON.stringify({ version: chrome.runtime.getManifest().version }),
  }).catch(() => {});
}
chrome.runtime.onStartup.addListener(hello);
chrome.runtime.onInstalled.addListener(hello);
hello();

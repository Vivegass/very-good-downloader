// Общее для всех сайтов: значок, отправка в программу и короткое уведомление.
// Подключается в manifest.json перед скриптом сайта (у них общее пространство имён).

function vgdPlayerMessage(name, service, tracks, { reportedTotal, collectionId, positions, observedAt, observedLikes } = {}) {
  const provider = String(service || "").toLowerCase();
  const soundcloud = provider === "soundcloud";
  const spotify = provider === "spotify";
  const safeTracks = (Array.isArray(tracks) ? tracks : []).map((track, index) => {
    track = track && typeof track === "object" ? track : {};
    const item = { position: positions?.[index] ?? index };
    if (typeof track.id === "string" && vgdValidExternalId(track.id)) item.id = track.id.trim();
    if (typeof track.title === "string") item.title = track.title;
    const artists = soundcloud
      ? (typeof track.metadata_artist === "string" ? [track.metadata_artist] : [])
      : (Array.isArray(track.artists) ? track.artists : typeof track.artist === "string" ? [track.artist] : []);
    item.artists = artists.filter((artist) => typeof artist === "string" && artist.trim()).map((artist) => artist.trim());
    if (Number.isFinite(track.durationMs) && track.durationMs >= 0) item.durationMs = track.durationMs;
    else if (!soundcloud && Number.isFinite(track.duration) && track.duration >= 0) item.durationMs = Math.round(track.duration * 1000);
    if (spotify && typeof track._playerAddedAt === "string") item.addedAt = track._playerAddedAt;
    if ((soundcloud || spotify) && typeof track.isrc === "string" && /^[A-Z]{2}[A-Z0-9]{3}\d{7}$/i.test(track.isrc)) item.isrc = track.isrc;
    if (soundcloud) {
      if (typeof track.metadata_artist === "string") item.metadata_artist = track.metadata_artist;
      if (track.affinity === "like") item.affinity = "like";
    }
    return item;
  });
  const message = { type: "vgd-tracks", target: "player", name: typeof name === "string" ? name : "", service, tracks: safeTracks };
  if (typeof collectionId === "string" && vgdValidExternalId(collectionId)) message.collectionId = collectionId.trim();
  if (Number.isSafeInteger(reportedTotal) && reportedTotal > 0) message.reportedTotal = reportedTotal;
  message.complete = message.reportedTotal === safeTracks.length && safeTracks.every((track, i) => track.position === i);
  if ((soundcloud || spotify || provider === "vk") && typeof observedAt === "string") {
    message.observedAt = observedAt;
    const entries = message.complete ? "complete" : provider === "vk" && message.reportedTotal == null ? "unknown" : "partial";
    message.coverage = { entries, likes: soundcloud && observedLikes === true ? "partial" : "unknown", dislikes: "unknown", reposts: "unknown" };
  }
  return message;
}

function vgdValidExternalId(value) {
  const id = value.trim();
  return !!id && /^[A-Za-z0-9:_-]+$/.test(id);
}

const VGD = (() => {
  // Язык синхронизирует background.js с полем "lang" из GET /status десктопа;
  // пока ответа нет (или программа закрыта) — язык браузера.
  let lang = (navigator.language || "en").toLowerCase().startsWith("ru") ? "ru" : "en";
  try {
    chrome.storage.local.get("vgdLang", (v) => {
      if (v && (v.vgdLang === "ru" || v.vgdLang === "en")) lang = v.vgdLang;
    });
  } catch {
    /* вне расширения (тесты) — остаётся язык браузера */
  }
  /** Строка на текущем языке интерфейса. */
  const t = (ru, en) => (lang === "ru" ? ru : en);
  const ARROW =
    // Размер 24 — запасной: если стили расширения пропали, значок не растянется на пол-экрана.
    '<svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true" focusable="false">' +
    '<path d="M12 4.5v10m0 0-4-4m4 4 4-4M5.5 19h13" fill="none" stroke="currentColor" stroke-width="2" ' +
    'stroke-linecap="round" stroke-linejoin="round"/></svg>';

  /** Кнопка-значок «скачать». extra — дополнительные классы под стиль сайта. */
  function button(extra, title, onClick) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "vgd-icon " + (extra || "");
    b.title = title || t("Скачать в Very Good Downloader", "Download with Very Good Downloader");
    b.setAttribute("aria-label", b.title);
    b.innerHTML = '<span class="vgd-glyph">' + ARROW + "</span>";
    b.addEventListener(
      "click",
      (e) => {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        onClick(b, e);
      },
      true
    );
    return b;
  }

  let toastEl = null;
  let toastTimer = 0;
  /** Уведомление в правом нижнем углу. */
  function toast(text, kind) {
    if (!toastEl) {
      toastEl = document.createElement("div");
      toastEl.className = "vgd-toast";
      document.documentElement.appendChild(toastEl);
    }
    toastEl.textContent = text;
    toastEl.dataset.kind = kind || "";
    toastEl.classList.add("vgd-show");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.remove("vgd-show"), kind === "wait" ? 15000 : 3500);
  }

  /** Следить за заявкой в программе и сказать, когда скачалось (пока вкладка открыта, до 3 часов). */
  function watch(ticket, what) {
    const end = Date.now() + 3 * 3600 * 1000;
    let misses = 0;
    const tick = () => {
      if (Date.now() > end) return;
      try {
        chrome.runtime.sendMessage({ type: "vgd-status", ticket }, (s) => {
          if (chrome.runtime.lastError || !s || s.state === "offline" || s.state === "unknown") {
            if (++misses < 5) setTimeout(tick, 3000);
            return;
          }
          misses = 0;
          if (s.state === "done") toast(what + " — " + t("скачано ✓", "downloaded ✓") + (s.text ? " (" + s.text + ")" : ""), "ok");
          else if (s.state === "error") toast(what + " — " + t("не скачалось: ", "download failed: ") + (s.text || t("ошибка", "error")), "err");
          else setTimeout(tick, 3000);
        });
      } catch {
        // расширение перезагрузили — вкладка о нём больше не знает
      }
    };
    setTimeout(tick, 3000);
  }

  function result(res, what) {
    if (chrome.runtime.lastError || !res || !res.ok) {
      toast(t("не удалось отправить в программу", "couldn't send to the app"), "err");
    } else if (res.via === "app") {
      toast(what + " — " + t("в очереди Very Good Downloader", "queued in Very Good Downloader"), "ok");
      if (res.ticket) watch(res.ticket, what);
    } else {
      toast(t("запускаю Very Good Downloader в фоне…", "starting Very Good Downloader in the background…"), "wait");
    }
  }

  function busy(b, on) {
    if (b) b.classList.toggle("vgd-busy", !!on);
  }

  /** Короткий доступный диалог выбора; Escape/отмена возвращают фокус вызывающей кнопке. */
  function chooseTarget(anchor, done) {
    const returnFocus = anchor || document.activeElement;
    const dialog = document.createElement("div");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    dialog.setAttribute("aria-label", t("Выберите программу", "Choose destination"));
    Object.assign(dialog.style, {
      position: "fixed", zIndex: "2147483647", left: "50%", top: "50%", transform: "translate(-50%, -50%)",
      display: "flex", flexWrap: "wrap", gap: "8px", padding: "12px", maxWidth: "min(92vw, 360px)",
      color: "#fff", background: "#202124", border: "1px solid #777", borderRadius: "10px",
      boxShadow: "0 4px 24px #0008", font: "14px sans-serif",
    });
    const title = document.createElement("span");
    title.textContent = t("Передать в:", "Send to:");
    title.style.flexBasis = "100%";
    const choices = [
      ["vgd", "Very Good Downloader"],
      ["player", t("Крутой Player", "Krutoi Player")],
      ["cancel", t("Отмена", "Cancel")],
    ];
    const buttons = choices.map(([value, label]) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.style.cssText = "font:inherit;padding:7px 10px;cursor:pointer";
      button.addEventListener("click", () => finish(value));
      dialog.appendChild(button);
      return button;
    });
    let closed = false;
    function finish(value) {
      if (closed) return;
      closed = true;
      dialog.removeEventListener("keydown", onKeyDown, true);
      dialog.remove();
      if (returnFocus && typeof returnFocus.focus === "function") returnFocus.focus();
      if (value !== "cancel") done(value);
    }
    function onKeyDown(event) {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        finish("cancel");
      } else if (event.key === "Tab") {
        const current = buttons.indexOf(document.activeElement);
        const next = event.shiftKey ? (current <= 0 ? buttons.length - 1 : current - 1) : (current < 0 || current === buttons.length - 1 ? 0 : current + 1);
        event.preventDefault();
        buttons[next].focus();
      }
    }
    dialog.insertBefore(title, dialog.firstChild);
    dialog.addEventListener("keydown", onKeyDown, true);
    document.documentElement.appendChild(dialog);
    buttons[0].focus();
  }

  /** Отправить ссылку (трек, плейлист, видео). */
  function sendUrl(url, b, what) {
    busy(b, true);
    chrome.runtime.sendMessage({ type: "vgd-download", url }, (res) => {
      busy(b, false);
      result(res, what || t("ссылка", "link"));
    });
  }

  /** Отправить список треков (Spotify и VK отдают его только на странице). */
  function sendTracks(name, service, tracks, b, diag, options = {}) {
    const supported = ["spotify", "soundcloud", "vk"].includes(String(service || "").toLowerCase());
    const send = (target) => {
      busy(b, true);
      const message = target === "player"
        ? vgdPlayerMessage(name, service, tracks, options)
        : { type: "vgd-tracks", name, service, tracks, diag };
      chrome.runtime.sendMessage(message, (res) => {
        busy(b, false);
        if (target === "player") playerResult(res);
        else result(res, tracks.length === 1 ? t("трек", "track") : `${tracks.length} ${t("треков", "tracks")}`);
      });
    };
    if (supported && ["player", "vgd"].includes(options.target)) send(options.target);
    else if (supported) chooseTarget(b, send);
    else send("vgd");
  }

  function playerResult(res) {
    toast(!res || !res.ok ? (res && res.error || t("не удалось передать в Крутой Player", "couldn't send to Krutoi Player"))
      : t("предпросмотр открыт в Крутой Player", "preview opened in Krutoi Player"), !res || !res.ok ? "err" : "ok");
  }

  function toSeconds(s) {
    const m = /(\d+):(\d{2})(?::(\d{2}))?/.exec(s || "");
    if (!m) return null;
    return m[3] ? +m[1] * 3600 + +m[2] * 60 + +m[3] : +m[1] * 60 + +m[2];
  }

  /** Повторять fn раз в секунду: сайты — одностраничные приложения и перерисовывают разметку. */
  function every(fn) {
    let timer = 0;
    const run = () => {
      // Расширение обновили, перезагрузили или выключили, а вкладка осталась открытой: браузер снимает
      // с неё наши стили, и кнопки остаются «голыми» (огромный значок). Убираем их и останавливаемся —
      // после обновления страницы кнопки вернутся.
      if (!alive()) {
        clearInterval(timer);
        cleanup();
        return;
      }
      try {
        fn();
      } catch (e) {
        /* разметка сайта поменялась — просто ждём следующего раза */
      }
    };
    run();
    timer = setInterval(run, 1000);
  }

  function alive() {
    try {
      return !!chrome.runtime.id;
    } catch {
      return false;
    }
  }

  function cleanup() {
    document
      .querySelectorAll(".vgd-icon, .vgd-toast, .vgd-vk-menu, .vgd-vk-hb, .vgd-vk-native, .vgd-vk-head, .vgd-am-wrap")
      .forEach((el) => el.remove());
  }

  return { button, toast, sendUrl, sendTracks, chooseTarget, toSeconds, every, alive, t };
})();

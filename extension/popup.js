// Toolbar UI only. The worker owns delivery, launch fallback and Desktop IPC.
"use strict";
(() => {
  const el = (id) => document.getElementById(id);
  const send = el("send");
  let lang = chrome.i18n.getUILanguage().toLowerCase().startsWith("ru") ? "ru" : "en";
  const t = (ru, en) => lang === "ru" ? ru : en;
  const messages = {
    idle: ["Из этой панели пока ничего не отправлено.", "No request from this panel yet."],
    sending: ["Жду ответ VGD…", "Waiting for a reply from VGD…"],
    accepted: ["VGD принял ссылку. Результата пока нет.", "VGD accepted the link. No result yet."],
    queued: ["Заявка в очереди VGD.", "This request is queued in VGD."],
    review_required: ["Telegram: требуется проверка локального состояния в VGD. Запросы остановлены.", "Telegram: local state needs review in VGD. Requests stopped."],
    unknown_wait: ["Telegram: срок ожидания неизвестен.", "Telegram: wait duration unknown."],
    deferred: ["Telegram ограничил запросы. Проверь время ожидания в VGD.", "Telegram limited requests. Check the wait in VGD."],
    running: ["VGD обрабатывает заявку.", "VGD is processing this request."],
    done: ["Обработка заявки закончилась.", "VGD finished processing this request."],
    partial: ["Заявка завершена частично.", "Request partially completed."],
    completed: ["Заявка завершена.", "Request completed."],
    error: ["VGD сообщил об ошибке. Подробности есть в приложении.", "VGD reported a failure. See the app for details."],
    offline: ["VGD не отвечает. Итог неизвестен.", "VGD is offline or unreachable. The result is unknown."],
    unknown: ["VGD не вернул статус этой заявки. Итог неизвестен.", "VGD did not return this request’s status. The result is unknown."],
    detached: ["VGD принял ссылку без номера заявки. Итог смотри в приложении.", "VGD accepted the link without a ticket. Check the result in the app."],
    launch: ["Запрошен запуск VGD. Приложение ещё не подтвердило приём.", "Asked to open VGD. The app has not confirmed receipt."],
    rejected: ["Ссылка не принята.", "The link was not accepted."],
    uncertain: ["Подтверждения нет. Проверь очередь в VGD перед повторной отправкой.", "No confirmation. Check the VGD queue before sending again."],
    timeout: ["Проверка статуса остановлена. Итог смотри в VGD.", "Stopped checking status. See VGD for the result."],
  };
  let tab = null, busy = true, closed = false, timer;
  const key = () => "vgd-popup-last:" + tab.id;
  const valid = (raw) => {
    try {
      const u = new URL(raw);
      if (!/^https?:$/.test(u.protocol) || u.username || u.password || /#vgd-login/i.test(u.hash)) return null;
      // Do not hand sign-in callbacks, signed URLs or embedded credentials to the app.
      const sensitive = /(?:token|secret|signature|credential|password|api[-_]?key|session[-_]?id|^sig$|^code$|^key$)/i;
      if ([...u.searchParams.keys(), ...new URLSearchParams(u.hash.slice(1)).keys()].some((k) => sensitive.test(k))) return null;
      return u;
    } catch { return null; }
  };
  function buttons() { send.disabled = closed || busy || !valid(tab && tab.url); }
  async function current() {
    return (await chrome.tabs.query({active: true, currentWindow: true}))[0] || null;
  }
  function showTab(next) {
    tab = next;
    const u = valid(tab && tab.url);
    el("title").textContent = u ? (tab.title || u.hostname) : t("Эту страницу нельзя отправить", "This page cannot be sent");
    el("page").textContent = u ? u.host : t("Открой обычную веб-страницу без данных входа в ссылке.", "Open a web page without sign-in details in its URL.");
    buttons();
  }
  function message(state) { return t(...messages[state]); }
  async function note(state) {
    if (closed) return;
    el("status").textContent = message(state);
    try { await chrome.storage.session.set({[key()]: {state, at: Date.now()}}); } catch { /* Optional, status is still visible. */ }
  }
  async function last() {
    el("status").textContent = message("idle");
    el("queue").textContent = t("Полная очередь и результаты по файлам доступны в VGD.", "Open VGD for the full queue and file results.");
    if (!tab || !Number.isInteger(tab.id)) return;
    try {
      const value = (await chrome.storage.session.get(key()))[key()];
      if (!value || !Object.hasOwn(messages, value.state) || !Number.isFinite(value.at) || Date.now() - value.at > 30 * 60_000) return;
      const state = value.state === "sending" ? "uncertain" : value.state;
      const at = new Date(value.at).toLocaleTimeString(lang, {hour: "2-digit", minute: "2-digit"});
      el("status").textContent = t("История вкладки, ", "Tab history, ") + at + ": " + message(state);
      el("queue").textContent = t("Это сохранённый статус, возможно, от другой страницы. Сейчас он не проверяется.", "This saved status may belong to a previous page. It is not being checked live.");
      // Legacy ticket numbers restart with Desktop. Never poll a cached ticket
      // in a reopened popup and attribute a different job to this tab.
    } catch { /* Optional storage (e.g. restricted browser). */ }
  }
  const unavailable = () => t("Подробности очереди недоступны. Проверь результат в VGD.", "Queue details unavailable. Check the result in VGD.");
  // Accept only the v1 aggregate from this live ticket. Older Desktop builds,
  // untrusted origins, and jobs without authoritative totals must not show counts.
  function aggregate(q, ticket) {
    if (!q || q.version !== 1 || q.ticket !== ticket) return null;
    const active = q.state === "deferred" || q.state === "queued" || q.state === "running";
    if (!(active || ["partial", "completed", "error"].includes(q.state))) return null;
    if (q.result !== (active ? null : q.state)) return null;
    if (q.availability === "unknown" && q.totals === null) return {state: q.state, cause: q.deferredCause, totals: null};
    const c = q.totals;
    if (q.availability !== "available" || !c || !["total", "processed", "successful", "missing", "pending"]
      .every((k) => Number.isSafeInteger(c[k]) && c[k] >= 0)) return null;
    if (c.processed > c.total || c.successful > c.processed || c.total - c.processed !== c.pending || c.processed - c.successful !== c.missing) return null;
    if (q.state === "completed" && (c.pending || c.missing)) return null;
    return {state: q.state, cause: q.deferredCause, totals: c};
  }
  function counts(c) {
    return t("Обработано: ", "Processed: ") + c.processed + "/" + c.total + " · " +
      t("Осталось: ", "Pending: ") + c.pending + "\n" +
      t("Успешно: ", "Successful: ") + c.successful + " · " + t("Не получено: ", "Missing: ") + c.missing;
  }
  function unlock() { busy = false; buttons(); }
  async function watch(ticket, until, proof) {
    if (closed) return;
    let state, q = null;
    try {
      const result = await chrome.runtime.sendMessage({type: "vgd-private-status", ticket, proof});
      state = result && result.state;
      if (state !== "offline") q = aggregate(result && result.queue, ticket);
    } catch { state = "offline"; }
    if (closed) return;
    if (!["queued", "running", "done", "error", "offline", "unknown"].includes(state)) state = "unknown";
    if (q) state = q.state;
    else if (state !== "offline") state = "unknown";
    el("queue").textContent = q && q.totals ? counts(q.totals) : unavailable();
    await note(state === "deferred" && q.cause === "review_required" ? "review_required" :
      state === "deferred" && q.cause !== "known" ? "unknown_wait" : state);
    if (!closed && (state === "deferred" || state === "queued" || state === "running")) {
      if (Date.now() < until) {
        timer = setTimeout(() => watch(ticket, until, proof), 2500);
        return;
      }
      await note("timeout");
    }
    unlock();
  }
  send.addEventListener("click", async () => {
    if (send.disabled || busy || closed) return;
    busy = true; buttons();
    try {
      const next = await current();
      // The visible page changed. Refresh first; sending it requires another click.
      if (!next || next.id !== tab.id || next.url !== tab.url || !valid(next.url)) {
        showTab(next); await last(); unlock(); return;
      }
      el("queue").textContent = unavailable();
      await note("sending");
      const bytes = crypto.getRandomValues(new Uint8Array(32));
      const hex = (arr) => Array.from(arr, n => n.toString(16).padStart(2, "0")).join("");
      const proof = hex(bytes);
      const verifier = hex(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)));
      const reply = await chrome.runtime.sendMessage({type: "vgd-download", url: next.url, statusVerifier: verifier});
      if (closed) return;
      if (reply && reply.ok === false) {
        await note("rejected");
      } else if (reply && reply.ok === true && reply.via === "launch") {
        await note("launch");
      } else if (reply && reply.ok === true && reply.via === "app") {
        if (Number.isSafeInteger(reply.ticket) && reply.ticket > 0) {
          await note("accepted");
          if (reply.statusVersion === 1) {
            timer = setTimeout(() => watch(reply.ticket, Date.now() + 10 * 60_000, proof), 800);
            return;
          }
          unlock(); return;
        }
        await note("detached");
      } else await note("uncertain");
    } catch { await note("uncertain"); }
    unlock();
  });
  window.addEventListener("pagehide", () => { closed = true; clearTimeout(timer); }, {once: true});
  async function init() {
    try {
      const value = (await chrome.storage.local.get("vgdLang")).vgdLang;
      if (value === "en" || value === "ru") lang = value;
    } catch { /* use browser language */ }
    document.documentElement.lang = lang;
    el("page-label").textContent = t("Текущая страница", "Current page");
    send.textContent = t("Отправить страницу в VGD", "Send page to VGD");
    el("status-label").textContent = t("Последняя заявка из этой панели", "Last request from this panel");
    try { showTab(await current()); } catch { showTab(null); }
    await last(); unlock();
  }
  void init();
})();

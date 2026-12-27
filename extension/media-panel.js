// Media on page - explicit, per-tab discovery and local clipboard only.
// Never infer permission from a suffix, media element, or download attribute.
// The operator must positively attest public, unprotected access AND rights
// to the visible explicit download links before any page script is injected.
"use strict";
(() => {
  const api = globalThis.VGDMediaInspector;
  const el = id => document.getElementById(id);
  const rights = el("media-rights"), publicAccess = el("media-public"), scanButton = el("media-scan");
  const kindInput = el("media-kind"), searchInput = el("media-search"), list = el("media-list");
  const selectAll = el("media-select-all"), clear = el("media-clear"), copy = el("media-copy");
  let lang = chrome.i18n.getUILanguage().toLowerCase().startsWith("ru") ? "ru" : "en";
  const t = (ru, en) => lang === "ru" ? ru : en;
  let alive = true, epoch = 0, busy = true, tab = null, documentId = null, items = [], selected = [], filtered = [];

  const status = (ru, en) => { if (alive) el("media-status").textContent = t(ru, en); };
  const authorized = () => rights.checked === true && publicAccess.checked === true;
  const labels = () => ({
    all: t("Все типы", "All types"), video: t("Видео", "Video"), audio: t("Аудио", "Audio"),
    image: t("Изображение", "Image"), subtitles: t("Субтитры", "Subtitles")
  });
  const unsupported = () => status("Открой обычную веб-страницу, чтобы проверить ссылки.", "Open a regular web page to inspect download links.");
  const waiting = () => tab
    ? status("Подтверди оба условия, затем нажми «Проверить».", "Confirm both statements, then choose Inspect.")
    : unsupported();
  const changed = () => status("Страница изменилась. Подтверди условия и проверь заново.", "The page changed. Confirm the statements and inspect again.");
  const failed = () => status("Не удалось проверить эту страницу. Ничего не отправлено.", "Could not inspect this page. Nothing was sent.");

  // Only tab URL/id are read before explicit confirmation; there is no page
  // inspection or script injection as a side effect of initialization.
  async function current() {
    try {
      const first = (await chrome.tabs.query({active:true,currentWindow:true}))[0];
      if (!first || !Number.isSafeInteger(first.id) || typeof first.url !== "string") return null;
      const url = new URL(first.url);
      if (!["http:","https:"].includes(url.protocol) || url.username || url.password) return null;
      // The empty-list call is only a local address-policy check (no page
      // inspection, no candidates and no rights implied by initialization).
      if (!api || api.inspect({pageUrl:first.url,authorized:true,links:[]}).reason !== null) return null;
      const authPath = /(?:^|\/)(?:auth|oauth|oauth2|login|signin|sign-in|logout|log-out|signout|sign-out|callback|authorize|authorization|sso|register|signup|sign-up|account|accounts|session)(?:\/|$)/i;
      const key = /(?:token|secret|signature|credential|password|api[-_]?key|session[-_]?id|^auth$|^authorization$|^state$|^sig$|^code$|^key$)/i;
      const hash = decodeURIComponent(url.hash.slice(1));
      const hashQuery = new URLSearchParams(hash.includes("?") ? hash.slice(hash.indexOf("?")+1) : hash);
      if (authPath.test(decodeURIComponent(url.pathname)) || authPath.test(hash.split("?")[0]) ||
          [...url.searchParams.keys(),...hashQuery.keys()].some(name=>key.test(name))) return null;
      return {id:first.id, url:first.url};
    } catch { return null; }
  }
  const same = (a,b) => !!a && !!b && a.id === b.id && a.url === b.url;
  const live = token => alive && token === epoch;
  function resetResults() {
    documentId = null; items = []; selected = []; filtered = [];
    el("media-results").hidden = true; list.replaceChildren();
    kindInput.value = "all"; searchInput.value = "";
  }
  function controls() {
    const active = alive && !!tab && !busy;
    rights.disabled = publicAccess.disabled = !active;
    scanButton.disabled = !active || !authorized();
    const resultsActive = active && authorized() && documentId !== null;
    kindInput.disabled = searchInput.disabled = !resultsActive;
    selectAll.disabled = !resultsActive || !filtered.some(item => !selected.includes(item.id));
    clear.disabled = copy.disabled = !resultsActive || selected.length === 0;
    for (const box of list.querySelectorAll("input[type=checkbox]")) box.disabled = !resultsActive;
  }
  async function updateContext(pageChanged = false) {
    const token = ++epoch;
    busy = true; tab = null; rights.checked = publicAccess.checked = false; resetResults(); controls();
    const activeTab = await current();
    if (!live(token)) return;
    tab = activeTab;
    busy = false; controls();
    if (pageChanged && tab) changed(); else waiting();
  }
  function consentChanged() {
    if (!alive || busy) return;
    ++epoch; resetResults(); controls(); waiting();
  }

  // This function is serialized into the isolated extension world only after
  // an explicit scan click. No use of page scripts, hidden data attributes,
  // media tags, request interception, other frames, or network APIs.
  function collectVisibleDownloads(expectedUrl, permissionConfirmed, publicConfirmed) {
    const empty = reason => ({items:[],reason});
    if (permissionConfirmed !== true || publicConfirmed !== true) return empty("authorization-required");
    if (location.href !== expectedUrl || !globalThis.VGDMediaInspector) return empty("page-changed");
    const anchors = document.querySelectorAll("a[download][href]");
    if (anchors.length > 5000) return empty("too-many-links");
    const links = [];
    for (const anchor of anchors) {
      // Only a genuinely visible rendered link in this viewport is a candidate.
      if (anchor.closest('[hidden],[inert],[aria-hidden="true"],[aria-disabled="true"],[disabled]')) continue;
      if (typeof anchor.checkVisibility !== "function" ||
          !anchor.checkVisibility({opacityProperty:true,visibilityProperty:true,checkOpacity:true,checkVisibilityCSS:true,contentVisibilityAuto:true})) continue;
      let visible = false;
      for (const rect of anchor.getClientRects()) {
        const left = Math.max(0,rect.left), top = Math.max(0,rect.top);
        const right = Math.min(innerWidth,rect.right), bottom = Math.min(innerHeight,rect.bottom);
        if (!(right > left && bottom > top)) continue;
        const hit = document.elementFromPoint((left + right) / 2,(top + bottom) / 2);
        if (hit && (hit === anchor || anchor.contains(hit))) { visible = true; break; }
      }
      if (!visible || !anchor.getAttribute("href")) continue;
      // These assertions come from BOTH specific operator confirmations,
      // not from the source site or the presence of the download attribute.
      links.push({
        href:anchor.href, source:"download-link", downloadPermitted:permissionConfirmed,
        access:publicConfirmed ? "public" : "unknown",
        protected:publicConfirmed ? false : undefined, requiresAuth:publicConfirmed ? false : undefined,
        mimeType:anchor.getAttribute("type") || null
      });
    }
    if (location.href !== expectedUrl) return empty("page-changed");
    return globalThis.VGDMediaInspector.inspect({pageUrl:expectedUrl,authorized:permissionConfirmed,links});
  }
  function verifyDocument(expectedUrl) { return location.href === expectedUrl; }
  function topResult(results, expectedDocument) {
    if (!Array.isArray(results) || results.length !== 1) return null;
    const r = results[0];
    if (!r || r.frameId !== 0 || typeof r.documentId !== "string" || !r.documentId ||
        (expectedDocument !== undefined && r.documentId !== expectedDocument)) return null;
    return r;
  }

  function metadataText(item) {
    const value = (x,unit) => x === null ? "—" : String(x) + unit;
    const parts = [t("Размер", "Size") + ": " + value(item.sizeBytes,t(" Б"," B"))];
    if (["video","audio"].includes(item.kind)) parts.push(t("Длительность","Duration") + ": " + value(item.durationSeconds,t(" с"," s")));
    if (["image","video"].includes(item.kind)) parts.push(t("Разрешение","Dimensions") + ": " + (item.width === null && item.height === null ? "—" : value(item.width,"")+"×"+value(item.height,"")));
    parts.push(t("MIME (заявлен)","MIME (declared)") + ": " + (item.mimeType || "—"));
    return parts.join(" · ");
  }
  function selectedText() {
    el("media-count").textContent = t("Найдено: ", "Matches: ") + filtered.length + "/" + items.length +
      t(" · Выбрано: ", " · Selected: ") + selected.length;
    controls();
  }
  function render() {
    filtered = api.filter(items,{kind:kindInput.value,search:searchInput.value});
    const rows = filtered.map(item => {
      const row = document.createElement("label");
      row.className = "media-row"; row.setAttribute("role","listitem");
      const checkbox = document.createElement("input"); checkbox.type = "checkbox"; checkbox.checked = selected.includes(item.id);
      checkbox.setAttribute("aria-label",t("Выбрать ","Select ")+item.name);
      checkbox.addEventListener("change",() => {
        if (busy || !authorized() || !documentId || !alive) return;
        selected = api.changeSelection(items,selected,{type:checkbox.checked?"select":"deselect",id:item.id});
        selectedText();
      });
      const description = document.createElement("div"); description.className = "media-text";
      const name = document.createElement("div"); name.className = "media-name"; name.textContent = item.name;
      const type = document.createElement("div"); type.className = "media-meta";
      type.textContent = labels()[item.kind] + " · ." + item.extension + " · " + item.host;
      const meta = document.createElement("div"); meta.className = "media-meta"; meta.textContent = metadataText(item);
      description.append(name,type,meta); row.append(checkbox,description); return row;
    });
    list.replaceChildren(...rows); selectedText();
  }

  async function inspectPage() {
    if (!alive || busy || !tab || !authorized() || !api) return;
    const scope = tab, token = ++epoch;
    resetResults(); busy = true; controls();
    status("Проверяю видимые ссылки…", "Inspecting visible download links…");
    try {
      if (!same(await current(),scope)) { if (live(token)) await updateContext(true); return; }
      if (!live(token) || !authorized()) return;
      const first = topResult(await chrome.scripting.executeScript({
        target:{tabId:scope.id},world:"ISOLATED",files:["media-inspector.js"]
      }));
      if (!live(token)) return;
      if (!first) throw Error("missing document identity");
      if (!same(await current(),scope)) { if (live(token)) await updateContext(true); return; }
      if (!live(token) || !authorized()) return;
      const response = topResult(await chrome.scripting.executeScript({
        target:{tabId:scope.id,documentIds:[first.documentId]},world:"ISOLATED",
        func:collectVisibleDownloads,args:[scope.url,rights.checked === true,publicAccess.checked === true]
      }),first.documentId);
      if (!live(token)) return;
      if (!response) throw Error("missing result");
      if (!same(await current(),scope)) { if (live(token)) await updateContext(true); return; }
      if (!live(token) || !authorized()) return;
      const data = response.result;
      if (data && data.reason === "page-changed") { await updateContext(true); return; }
      if (data && data.reason === "too-many-links") {
        status("Слишком много явных ссылок для полной проверки. Список не сформирован.", "Too many explicit links to inspect fully. No list was produced.");
        return;
      }
      if (!data || data.reason !== null || !Array.isArray(data.items) || data.items.length > 5000) { failed(); return; }
      // Treat the boundary as data-only. Revalidate canonical addresses in
      // the popup, and use only its own safe labels. The same still-active
      // confirmations, NOT a guess about page content, authorize these rows.
      const verified = api.inspect({pageUrl:scope.url,authorized:rights.checked === true,links:data.items.map(item => ({
        href:item && item.url,source:"download-link",downloadPermitted:rights.checked === true,
        access:publicAccess.checked === true ? "public" : "unknown",protected:publicAccess.checked === true ? false : undefined,
        requiresAuth:publicAccess.checked === true ? false : undefined,
        mimeType:item && item.mimeType,sizeBytes:item && item.sizeBytes,durationSeconds:item && item.durationSeconds,
        width:item && item.width,height:item && item.height
      }))});
      if (verified.reason !== null || verified.items.length !== data.items.length) { failed(); return; }
      documentId = first.documentId; items = verified.items;
      el("media-results").hidden = items.length === 0;
      if (items.length) {
        status("Ссылки отобраны по твоему подтверждению. Сеть не проверялась. — означает «неизвестно».", "Links selected based on your confirmation. Network not checked. — means unknown.");
        render();
      } else {
        status("В видимой части страницы нет подходящих явных ссылок. Прокрути страницу и проверь заново.", "No eligible explicit links in view. Scroll the page and inspect again.");
      }
    } catch { if (live(token)) { resetResults(); failed(); } }
    finally { if (live(token)) { busy = false; controls(); } }
  }

  async function copySelection() {
    if (!alive || busy || !tab || !authorized() || !documentId || !selected.length) return;
    const scope = tab, document = documentId, token = ++epoch;
    const chosen = api.getSelected(items,selected);
    if (!chosen.length) return;
    busy = true; controls();
    try {
      if (!same(await current(),scope)) { if (live(token)) await updateContext(true); return; }
      if (!live(token) || !authorized()) return;
      const checked = topResult(await chrome.scripting.executeScript({
        target:{tabId:scope.id,documentIds:[document]},world:"ISOLATED",
        func:verifyDocument,args:[scope.url]
      }),document);
      if (!live(token)) return;
      if (!checked || checked.result !== true || !same(await current(),scope)) {
        if (live(token)) await updateContext(true); return;
      }
      if (!live(token) || !authorized()) return;
      try {
        await navigator.clipboard.writeText(chosen.map(item=>item.url).join("\n"));
        if (live(token)) status("Скопировано ссылок: "+chosen.length+". Ничего не отправлено.", "Copied "+chosen.length+" links. Nothing was sent.");
      } catch {
        if (live(token)) status("Не удалось скопировать. Проверь доступ к буферу обмена и повтори.", "Could not copy. Check clipboard access and try again.");
      }
    } catch { if (live(token)) await updateContext(true); }
    finally { if (live(token)) { busy = false; controls(); } }
  }

  rights.addEventListener("change",consentChanged); publicAccess.addEventListener("change",consentChanged);
  scanButton.addEventListener("click",inspectPage); copy.addEventListener("click",copySelection);
  kindInput.addEventListener("change",()=>{if(!busy && documentId && authorized())render();});
  searchInput.addEventListener("input",()=>{if(!busy && documentId && authorized())render();});
  selectAll.addEventListener("click",()=>{
    if (busy || !documentId || !authorized()) return;
    selected=api.changeSelection(items,selected,{type:"select-many",ids:filtered.map(item=>item.id)}); render();
  });
  clear.addEventListener("click",()=>{
    if (busy || !documentId || !authorized()) return;
    selected=api.changeSelection(items,selected,{type:"clear"}); render();
  });
  chrome.tabs.onActivated.addListener(()=>{if(alive)void updateContext(true);});
  chrome.tabs.onUpdated.addListener((id,change)=>{
    if (alive && tab && id === tab.id && (Object.hasOwn(change,"url") || change.status === "loading")) void updateContext(true);
  });
  window.addEventListener("pagehide",()=>{alive=false;++epoch;resetResults();tab=null;},{once:true});

  async function init() {
    try {const saved=(await chrome.storage.local.get("vgdLang")).vgdLang;if(saved==="ru"||saved==="en")lang=saved;} catch {/* browser locale */}
    el("media-heading").textContent=t("Медиа на странице","Media on page");
    el("media-hint").textContent=t("Только видимые в окне явные ссылки на скачивание. Если не уверен в любом из условий ниже, не запускай проверку.", "Only explicit download links visible in the viewport. If unsure about either statement below, do not inspect.");
    el("media-rights-label").textContent=t("Я имею право сохранять ВСЕ проверяемые ссылки (мои материалы или есть разрешение).", "I am allowed to save ALL links being inspected (my material or permission).");
    el("media-public-label").textContent=t("Мне известно, что эти ссылки публичны, не требуют входа и не защищены DRM или другими ограничениями.", "I know these links are public, require no sign-in, and have no DRM or other protection.");
    scanButton.textContent=t("Проверить видимые ссылки","Inspect visible links");
    el("media-kind-label").textContent=t("Тип","Type");
    for(const [kind,text] of Object.entries(labels()))el("media-kind-"+kind).textContent=text;
    el("media-search-label").textContent=t("Имя или домен","Name or domain");
    selectAll.textContent=t("Выбрать найденные","Select matches");
    clear.textContent=t("Снять выбор","Clear selection");
    copy.textContent=t("Копировать ссылки","Copy links");
    if (!api) {status("Инспектор недоступен.","Inspector unavailable.");return;}
    await updateContext();
  }
  void init();
})();

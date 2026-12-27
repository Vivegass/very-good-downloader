// VGD Media Inspector v1 - data-only, no browser/desktop integration.
//
// Contract (strict, fail closed):
// inspect({ pageUrl, authorized: true, links }) accepts only records supplied
// from visible anchors on one explicitly approved page. The caller must KNOW
// download permission and public unauthenticated access; a file suffix or
// being playable in a browser is not proof. Each record must have href,
// source: "download-link" | "direct-link", access: "public",
// downloadPermitted: true, protected: false, requiresAuth: false.
// Do not derive those flags by scraping or intercepting requests. Unknown
// permissions/protection are excluded. This does not independently verify them.
// Optional metadata: mimeType, sizeBytes, durationSeconds, width, height, from
// already known local facts only. No fetching, headers, cookies or inference.
// Output: { items, reason }; reason null on valid input, otherwise a stable
// diagnostic code with an empty list. Over-limit input is rejected, not sampled.
// Each immutable item has id=url (canonical, memory-only), kind, extension,
// name, host, mimeType, sizeBytes, durationSeconds, width, height.
// Render name/host with textContent, never innerHTML or the raw URL as UI text;
// do not persist URLs or selection. No network or download is started here.
// filter(), changeSelection() and getSelected() accept only inspect().items.
// A later caller must bind consent/list/selection to the current page; stale
// selection must be discarded on navigation. No auto-send or DOM access.

"use strict";
(() => {
  const KINDS = Object.freeze({
    video: ["mp4", "webm", "mov", "mkv", "ogv", "avi", "m4v"],
    audio: ["mp3", "m4a", "flac", "wav", "aac", "opus", "ogg", "aiff", "aif"],
    image: ["png", "jpg", "jpeg", "webp", "gif", "avif", "bmp"],
    subtitles: ["vtt", "srt", "ass", "ssa"],
  });
  const EXT_KIND = new Map(Object.entries(KINDS).flatMap(([kind, exts]) => exts.map(ext => [ext, kind])));
  const MIME_KIND = new Map(Object.entries({
    "video/mp4": "video", "video/webm": "video", "video/quicktime": "video",
    "video/x-matroska": "video", "video/ogg": "video", "video/x-msvideo": "video",
    "audio/mpeg": "audio", "audio/mp4": "audio", "audio/flac": "audio", "audio/x-flac": "audio",
    "audio/wav": "audio", "audio/wave": "audio", "audio/x-wav": "audio", "audio/aac": "audio",
    "audio/opus": "audio", "audio/ogg": "audio", "audio/aiff": "audio", "audio/x-aiff": "audio",
    "image/png": "image", "image/jpeg": "image", "image/webp": "image", "image/gif": "image",
    "image/avif": "image", "image/bmp": "image",
    "text/vtt": "subtitles", "application/x-subrip": "subtitles", "text/srt": "subtitles",
    "text/x-ass": "subtitles", "text/x-ssa": "subtitles", "text/plain": "subtitles",
  }));
  const FIELDS = ["mimeType", "sizeBytes", "durationSeconds", "width", "height"];
  const MAX_LINKS = 5000;
  const MAX_URL = 2048;
  const CONTROL = /[\u0000-\u0020\u007f-\u009f\u202a-\u202e\u2066-\u2069\u200e\u200f]/;
  const BAD_SEGMENT = /[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069\u200e\u200f\/\\%?#]/;
  const RESTRICTED_PATH = /^(?:auth|oauth|login|signin|sign-in|private|protected|restricted|session|token|key|secure|signature|signed|manifest|license|licence|drm|hls|dash|stream)$/i;
  const AUTH_PARAMETER = /(?:token|secret|signature|credential|password|api[-_]?key|session[-_]?id|auth|key)=/i;
  const isString = value => typeof value === "string";

  function cleanAddress(raw, base) {
    if (!isString(raw) || !raw || raw.length > MAX_URL || CONTROL.test(raw) || raw.includes("\\") ||
        /%(?![\da-f]{2})/i.test(raw)) return null;
    try {
      // Reject malformed/ambiguous explicit authority forms and even empty userinfo.
      if (/^[a-z][a-z\d+.-]*:/i.test(raw) && !/^https?:\/\/[^/]/i.test(raw)) return null;
      if (raw.startsWith("//") && !/^\/\/[^/]/.test(raw)) return null;
      if (/^(?:https?:)?\/\/[^/?#]*@/i.test(raw)) return null;
      const url = base ? new URL(raw, base) : new URL(raw);
      const host = url.hostname;
      if (!["http:", "https:"].includes(url.protocol) || url.username || url.password || url.port ||
          !host.includes(".") || host.endsWith(".") || host.includes("[") || /^\d+(?:\.\d+){3}$/.test(host) ||
          /(?:^|\.)(?:localhost|local|internal|lan|home|onion)$/.test(host) || /(?:^|\.)home\.arpa$/.test(host)) return null;
      return url;
    } catch { return null; }
  }

  function pathParts(url) {
    try {
      const parts = url.pathname.split("/").map(part => decodeURIComponent(part));
      if (parts.some(part => BAD_SEGMENT.test(part) || RESTRICTED_PATH.test(part) || AUTH_PARAMETER.test(part))) return null;
      return parts;
    } catch { return null; }
  }

  function pageBase(raw) {
    const url = cleanAddress(raw);
    // The page's own query is not part of any candidate and is never retained.
    if (!url || !pathParts(url) || /vgd-login/i.test(url.hash)) return null;
    url.search = "";
    url.hash = "";
    return url;
  }

  function directAddress(raw, base) {
    if (!isString(raw) || /[?#]/.test(raw)) return null;
    const url = cleanAddress(raw, base);
    if (!url || url.search || url.hash) return null;
    // Keep case-sensitive origin path identity. Decode only RFC3986 unreserved
    // escapes; never strip parameters to turn a signed URL into a guessed link.
    url.pathname = url.pathname.replace(/%([\da-f]{2})/gi, (_, hex) => {
      const c = String.fromCharCode(parseInt(hex, 16));
      return /^[A-Za-z0-9._~-]$/.test(c) ? c : "%" + hex.toUpperCase();
    });
    const parts = pathParts(url);
    if (!parts) return null;
    const basename = parts.at(-1), match = /\.([a-z0-9]+)$/i.exec(basename);
    if (!match) return null;
    const extension = match[1].toLowerCase(), kind = EXT_KIND.get(extension);
    if (!kind || basename.length > 200) return null;
    // This is a label, NOT a filesystem path. Never expose the full href as UI text.
    const name = basename.normalize("NFC").replace(/[<>:"|*]/g, "_").trim();
    if (!name || name === "." || name === "..") return null;
    return { url: url.href, id: url.href, host: url.hostname, name, extension, kind };
  }

  function allowed(link) {
    return (link.source === "download-link" || link.source === "direct-link") &&
      link.access === "public" && link.downloadPermitted === true &&
      link.protected === false && link.requiresAuth === false;
  }

  function contradictsPublicAccess(link) {
    return link.downloadPermitted === false || link.protected === true || link.requiresAuth === true ||
      ["restricted", "private", "protected", "authenticated"].includes(link.access);
  }

  function metadata(link, kind) {
    let mimeType = null;
    if (link.mimeType !== undefined && link.mimeType !== null && link.mimeType !== "") {
      if (!isString(link.mimeType)) return null;
      mimeType = link.mimeType.toLowerCase().trim();
      if (mimeType !== "application/octet-stream" && MIME_KIND.get(mimeType) !== kind) return null;
    }
    const size = value => Number.isSafeInteger(value) && value >= 0 ? value : null;
    const dimension = value => Number.isSafeInteger(value) && value > 0 ? value : null;
    const duration = value => typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : null;
    return {
      mimeType, sizeBytes: size(link.sizeBytes),
      durationSeconds: ["audio", "video"].includes(kind) ? duration(link.durationSeconds) : null,
      width: ["image", "video"].includes(kind) ? dimension(link.width) : null,
      height: ["image", "video"].includes(kind) ? dimension(link.height) : null,
    };
  }

  function inspect(input) {
    const result = (items, reason = null) => Object.freeze({items: Object.freeze(items.map(Object.freeze)), reason});
    if (!input || input.authorized !== true) return result([], "authorization-required");
    const base = pageBase(input.pageUrl);
    if (!base) return result([], "unsupported-page");
    if (!Array.isArray(input.links)) return result([], "invalid-links");
    if (input.links.length > MAX_LINKS) return result([], "too-many-links");
    const byId = new Map(), veto = new Set(), conflicts = new Map();
    for (const link of input.links) {
      if (!link || typeof link !== "object") continue;
      const direct = directAddress(link.href, base);
      if (!direct) continue;
      const {id} = direct;
      if (contradictsPublicAccess(link)) {
        veto.add(id);
        byId.delete(id);
        continue;
      }
      if (veto.has(id)) continue;
      const info = metadata(link, direct.kind);
      if (!info) {
        // Conflicting asserted MIME can indicate a non-file or protected
        // response; veto even if the record is missing permission flags.
        veto.add(id);
        byId.delete(id);
        continue;
      }
      if (!allowed(link)) continue;
      if (!byId.has(id)) {
        byId.set(id, {...direct, ...info});
        conflicts.set(id, new Set());
        continue;
      }
      const old = byId.get(id), denied = conflicts.get(id);
      // Merge independently known fields. Conflicting metadata becomes
      // unknown, and another duplicate cannot silently settle the conflict.
      for (const field of FIELDS) {
        if (denied.has(field) || info[field] === null) continue;
        if (old[field] === null) old[field] = info[field];
        else if (old[field] !== info[field]) { old[field] = null; denied.add(field); }
      }
    }
    return result([...byId.values()]);
  }

  function filter(items, criteria = {}) {
    if (!criteria || typeof criteria !== "object") return [];
    const {kind = "all", extension = "", search = ""} = criteria;
    if (!isString(kind) || (kind !== "all" && !Object.hasOwn(KINDS, kind)) ||
        !isString(extension) || !isString(search) || search.length > 200) return [];
    const ext = extension.toLowerCase().replace(/^\./, "");
    if (ext && !EXT_KIND.has(ext)) return [];
    const q = search.trim().toLowerCase();
    return items.filter(item => (kind === "all" || item.kind === kind) &&
      (!ext || item.extension === ext) &&
      (!q || item.name.toLowerCase().includes(q) || item.host.toLowerCase().includes(q)));
  }

  function changeSelection(items, current = [], action = {}) {
    const available = new Set(items.map(item => item.id));
    const selected = new Set(Array.isArray(current) ? current.filter(id => available.has(id)) : []);
    if (!action || typeof action !== "object") action = {};
    if (action.type === "clear" || action.type === "replace") selected.clear();
    if (action.type === "toggle" && available.has(action.id)) {
      if (selected.has(action.id)) selected.delete(action.id); else selected.add(action.id);
    }
    if (action.type === "select" && available.has(action.id)) selected.add(action.id);
    if (action.type === "deselect") selected.delete(action.id);
    if (["select-many", "replace"].includes(action.type) && Array.isArray(action.ids)) {
      for (const id of action.ids) if (available.has(id)) selected.add(id);
    }
    return items.filter(item => selected.has(item.id)).map(item => item.id);
  }

  function getSelected(items, selection = []) {
    const selected = new Set(Array.isArray(selection) ? selection : []);
    return items.filter(item => selected.has(item.id));
  }

  const api = Object.freeze({inspect, filter, changeSelection, getSelected});
  if (typeof module === "object" && module && module.exports) module.exports = api;
  else globalThis.VGDMediaInspector = api;
})();

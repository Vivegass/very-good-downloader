const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const path = require("node:path");

const source = fs.readFileSync(path.join(__dirname, "../extension/background.js"), "utf8");
let randomSeed = 1;

function harness(local = {}, session = {}) {
  const listeners = {};
  const calls = [];
  let loseNextAck = false;
  let appAvailable = false;
  const event = (name) => ({ addListener(fn) { listeners[name] = fn; } });
  const storage = (bag) => ({
    async get(key) {
      if (key === null) return { ...bag };
      if (typeof key === "string") return { [key]: bag[key] };
      return Object.fromEntries(key.map((k) => [k, bag[k]]));
    },
    async set(values) { Object.assign(bag, values); },
    async remove(key) { for (const k of Array.isArray(key) ? key : [key]) delete bag[k]; },
  });
  const chrome = {
    storage: { local: storage(local), session: storage(session) },
    runtime: {
      onInstalled: event("installed"), onStartup: event("startup"), onMessage: event("message"),
      getURL: (s) => s, getManifest: () => ({ version: "test" }),
    },
    action: { onClicked: event("clicked"), setBadgeBackgroundColor() {}, setBadgeText() {} },
    contextMenus: { removeAll(cb) { cb(); }, create() {}, onClicked: event("menu") },
    tabs: { async create() { return { id: 1 }; } },
    downloads: { async download() {} },
  };
  const context = {
    chrome, navigator: { language: "en" }, URL, URLSearchParams, AbortController,
    setTimeout, clearTimeout, console, Date, Uint8Array,
    crypto: { getRandomValues(bytes) { bytes.fill(randomSeed++); return bytes; } },
    fetch: async (url, options = {}) => {
      if (url.endsWith("/status")) return { ok: true, json: async () => ({}) };
      if (url.endsWith("/hello")) return { ok: true };
      if (url.endsWith("/add")) {
        if (!appAvailable) throw new Error("app offline");
        const body = JSON.parse(options.body);
        calls.push(body);
        assert.ok(local[`vgd-pending:${body.requestId}`], "playlist request must be durable before POST");
        if (loseNextAck) { loseNextAck = false; throw new Error("ack lost"); }
        return { ok: true, json: async () => ({ accepted: true, requestId: body.requestId, ticket: "t" }) };
      }
      return { ok: false };
    },
  };
  vm.runInNewContext(source, context);
  return {
    local, session, calls, listeners,
    loseAck() { loseNextAck = true; },
    appUp() { appAvailable = true; },
    async message(msg) {
      return await new Promise((resolve) => {
        const async = listeners.message(msg, {}, resolve);
        if (!async) resolve(undefined);
      });
    },
  };
}

async function tick() { await new Promise((resolve) => setImmediate(resolve)); }

(async () => {
  // Concurrent enqueues get distinct durable request IDs and drain serially.
  {
    const h = harness();
    await tick();
    const [a, b] = await Promise.all([
      h.message({ type: "vgd-tracks", name: "A", tracks: [{ title: "one" }] }),
      h.message({ type: "vgd-tracks", name: "B", tracks: [{ title: "two" }] }),
    ]);
    assert.equal(a.via, "launch");
    assert.equal(b.via, "launch");
    const queued = Object.keys(h.local).filter((key) => key.startsWith("vgd-pending:"));
    assert.equal(queued.length, 2);
    h.appUp();
    await h.message({ type: "vgd-app-up" });
    assert.equal(Object.keys(h.local).filter((key) => key.startsWith("vgd-pending:")).length, 0);
    assert.equal(new Set(h.calls.map((call) => call.requestId)).size, 2);
  }

  // A legacy session singleton migrates to local storage and retains playlist contents.
  {
    const session = { pending: { name: "playlist", service: "VK", tracks: [{ title: "kept" }], diag: { n: 1 } } };
    const h = harness({}, session);
    await tick();
    const [key] = Object.keys(h.local).filter((item) => item.startsWith("vgd-pending:"));
    assert.ok(key);
    assert.equal(session.pending, undefined);
    assert.deepEqual(h.local[key].payload.tracks, [{ title: "kept" }]);
    assert.deepEqual(h.local[key].payload.diag, { n: 1 });
  }

  // Lost acknowledgement keeps the same id; a fresh worker retries and clears it.
  {
    const local = {};
    const h1 = harness(local);
    await tick();
    h1.appUp();
    h1.loseAck();
    await h1.message({ type: "vgd-tracks", name: "retry", tracks: [{ title: "safe" }] });
    const key = Object.keys(local).find((item) => item.startsWith("vgd-pending:"));
    const requestId = local[key].requestId;
    assert.equal(h1.calls[0].requestId, requestId);
    assert.ok(local[key]);
    const h2 = harness(local);
    await tick();
    h2.appUp();
    await h2.message({ type: "vgd-app-up" });
    assert.equal(local[key], undefined);
    assert.equal(h2.calls[0].requestId, requestId);
  }
  console.log("extension queue tests passed (3 groups)");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";

const body = readFileSync(new URL("../extension/soundcloud.js", import.meta.url), "utf8");
const fixture = body.replace("  VGD.every(place);", "  send(group, {});");
assert.notEqual(body, fixture);
const host = "https://soundcloud.com/fixture";
const song = (id, suffix, extra = {}) => ({ kind: "track", id, title: suffix, duration: 90000,
  permalink_url: host + "/" + suffix, publisher_metadata: { artist: "Fixture" }, ...extra });
function send(url, hydration, target) {
  const calls = [];
  runInNewContext(fixture, { URL, location: new URL(url),
    window: { __sc_hydration: hydration }, group: { closest() { return null; } },
    document: { querySelectorAll() { return []; } },
    VGD: { t: (_, english) => english, chooseTarget: (_, cb) => cb(target),
      sendTracks: (_, service, tracks, _btn, _diag, options) => calls.push({
        service, ids: Array.from(tracks, t => t.id), options: JSON.parse(JSON.stringify(options))
      }),
      sendUrl: permalink => calls.push({ permalink }), toast: () => {} }
  });
  return calls;
}

test("Player keeps public repetitions and original positions around a private row", () => {
  const url = host + "/sets/public";
  const first = song(1, "first");
  const hidden = song(2, "hidden", { sharing: "private" });
  const dir = [{ permalink_url: url, sharing: "public", track_count: 3, tracks: [first, hidden, first] }];
  const [player] = send(url, dir, "player");
  assert.deepEqual(player.ids, ["1", "1"]);
  assert.deepEqual(player.options.positions, [0, 2]);
  assert.equal(player.options.reportedTotal, 3);
  assert.deepEqual(send(url, dir, "vgd")[0].ids, ["1", "2", "1"]);
});

test("Player rejects a secret permalink before payload creation, keeping the old VGD route", () => {
  const track = song(1, "first");
  const secret = track.permalink_url + "?secret_token=synthetic-fixture";
  assert.deepEqual(send(secret, [track], "player"), []);
  assert.deepEqual(send(secret, [track], "vgd"), [{ permalink: track.permalink_url }]);
});

test("Player refuses a private playlist and an all-private public list", () => {
  const url = host + "/sets/recordings";
  const publicRow = song(1, "first");
  const privateRow = song(2, "hidden", { secret_token: "synthetic-fixture" });
  assert.deepEqual(send(url, [{ share: {}, sharing: "private", permalink_url: url, track_count: 1, tracks: [publicRow] }], "player"), []);
  assert.deepEqual(send(url, [{ sharing: "public", permalink_url: url, track_count: 1, tracks: [privateRow] }], "player"), []);
});

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";

const src = readFileSync(new URL("../extension/background.js", import.meta.url), "utf8");
const first = src.indexOf("const PLAYER_PROVIDERS =");
const last = src.indexOf("function playerError(", first);
assert.ok(first >= 0 && last > first, "browser packet code located");
const packet = runInNewContext(src.slice(first, last) + "\nplayerPacket;");
const normalized = input => JSON.parse(JSON.stringify(packet(input)));
const song = { id: "a", position: 0, title: "Song", metadata_artist: "Artist", durationMs: 120000 };
const base = { service: "SoundCloud", name: "Set", reportedTotal: 1, complete: true, tracks: [song] };

test("an existing browser sender keeps the old v1 shape", () => {
  assert.deepEqual(normalized(base), {
    v: 1, provider: "soundcloud", collectionId: null, name: "Set", reportedTotal: 1,
    complete: true, tracks: [{ id: "a", position: 0, title: "Song", artists: ["Artist"], durationMs: 120000 }]
  });
});

test("repeated entries keep their context; false and null are distinct", () => {
  const x = normalized({
    ...base, reportedTotal: 2, observedAt: "2024-01-03T00:00:00Z",
    coverage: { entries: "complete", likes: "unknown", dislikes: "unknown", reposts: "partial" },
    tracks: [
      { ...song, entryId: "first", addedAt: "2024-01-01", saved: false, reposted: null },
      { ...song, position: 1, entryId: "second", addedAt: "2024-01-02T03:00:00+03:00",
        isrc: "USABC2412345", version: "Live", workIds: ["mb:work"] }
    ]
  });
  assert.equal(x.observedAt, "2024-01-03T00:00:00Z");
  assert.deepEqual(x.coverage, { entries: "complete", likes: "unknown", dislikes: "unknown", reposts: "partial" });
  assert.deepEqual(x.tracks.map(t => [t.id, t.entryId, t.addedAt, t.saved, t.reposted]), [
    ["a", "first", "2024-01-01", false, null], ["a", "second", "2024-01-02T03:00:00+03:00", undefined, undefined]
  ]);
  assert.deepEqual(x.tracks[1].workIds, ["mb:work"]);
  assert.equal(x.tracks[1].isrc, "USABC2412345");
  assert.equal(x.tracks[1].version, "Live");
});

test("unknown data and privileges never leak; a gap downgrades entry coverage", () => {
  const x = normalized({ ...base, token: "secret", account_scope: "owner", observedAt: "2024-02-31",
    coverage: { entries: "complete", likes: "partial", reposts: "arbitrary", syncWrite: true },
    tracks: [{ ...song, position: 1, owner: "owner", workIds: ["mb:ok", "C:/bad"],
      isrc: "invalid", addedAt: "2024-02-30", version: "file://secret", saved: "false",
      reposted: true, affinity: "neutral", reactedAt: "2024-01-01T00:00:00.123Z" }]
  });
  assert.equal(x.complete, false);
  assert.deepEqual(x.coverage, { entries: "partial", likes: "partial" });
  assert.equal(x.token, undefined);
  assert.equal(x.account_scope, undefined);
  assert.equal(x.observedAt, undefined);
  assert.deepEqual(x.tracks[0], {
    id: "a", position: 1, title: "Song", artists: ["Artist"], durationMs: 120000,
    reposted: true, affinity: "neutral", reactedAt: "2024-01-01T00:00:00.123Z", workIds: ["mb:ok"]
  });
});

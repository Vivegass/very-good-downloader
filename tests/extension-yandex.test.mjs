import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";

const script = readFileSync(new URL("../extension/yandex.js", import.meta.url), "utf8");
const trackUrl = "https://music.yandex.ru/album/123/track/456";

function fixture() {
  let capture;
  let button;
  const sent = [];
  const document = {
    addEventListener(type, handler, useCapture) {
      assert.equal(type, "click");
      assert.equal(useCapture, true);
      capture = handler;
    },
    querySelector: () => null,
    querySelectorAll: () => [],
    getElementById: () => null,
    body: { appendChild(element) { button = element; } }
  };
  const VGD = {
    t: (_, english) => english,
    button: (_cls, _title, handler) => ({ activate: handler }),
    every: callback => callback(),
    sendUrl: (url, from) => sent.push({ url, from })
  };
  runInNewContext(script, {
    document, VGD, URL, URLSearchParams,
    location: new URL("https://music.yandex.ru/album/123?trackId=456&from=share")
  });
  const click = (target, path, detail) => {
    const event = {
      detail,
      target,
      composedPath: () => path,
      preventDefault() { this.defaultPrevented = true; },
      stopImmediatePropagation() { this.stopped = true; }
    };
    capture(event);
    if (!event.stopped && path.includes(button)) button.activate(button);
    return event;
  };
  return { button, click, sent };
}

test("Yandex mouse click on the VGD glyph queues the track once", () => {
  const { button, click, sent } = fixture();
  const glyph = {};
  const event = click(glyph, [glyph, button], 1);
  assert.equal(event.defaultPrevented, true);
  assert.equal(event.stopped, true);
  assert.deepEqual(sent, [{ url: trackUrl, from: button }]);
});

test("Yandex keyboard activation queues the same track once", () => {
  const { button, click, sent } = fixture();
  click(button, [button], 0);
  assert.deepEqual(sent, [{ url: trackUrl, from: button }]);
});

test("Yandex controls outside VGD retain their original click", () => {
  const { click, sent } = fixture();
  const other = {};
  const event = click(other, [other], 1);
  assert.equal(event.defaultPrevented, undefined);
  assert.equal(event.stopped, undefined);
  assert.deepEqual(sent, []);
});

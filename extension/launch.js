// Запуск программы, когда она закрыта: открываем vgd://add?url=… из страницы расширения
// (из фоновой части браузер внешние протоколы не открывает). Программа стартует в фоне, без окна,
// и сразу занимает порт — ждём ответа (обычно доли секунды) и закрываемся.

const url = new URLSearchParams(location.search).get("u") || "";
const launch = url ? "vgd://add?url=" + encodeURIComponent(url) : "vgd://add";

// Язык тот же, что у страницы: background кладёт его в storage из GET /status.
let lang = (navigator.language || "en").toLowerCase().startsWith("ru") ? "ru" : "en";
const t = (ru, en) => (lang === "ru" ? ru : en);
try {
  chrome.storage.local.get("vgdLang", (v) => {
    if (v && (v.vgdLang === "ru" || v.vgdLang === "en")) lang = v.vgdLang;
  });
} catch {
  /* вне расширения */
}
document.getElementById("msg").textContent = t("запускаю very good downloader в фоне…", "starting very good downloader in the background…");
document.getElementById("hint").textContent = t(
  "если браузер спросит «открыть приложение?» — нажмите «открыть» и отметьте «всегда разрешать». вкладка закроется сама.",
  "if the browser asks «open the app?» — click «open» and tick «always allow». this tab closes itself."
);

async function appIsUp() {
  try {
    const r = await fetch("http://127.0.0.1:38517/ping", { headers: { "X-VGD": "1" } });
    return r.ok;
  } catch {
    return false;
  }
}

// Ссылкой с кликом — так браузер надёжнее показывает запрос на открытие приложения.
const a = document.createElement("a");
a.href = launch;
document.body.appendChild(a);
a.click();

let tries = 0;
const timer = setInterval(async () => {
  tries += 1;
  if (await appIsUp()) {
    clearInterval(timer);
    // Если ждал список треков (VK) — background отправит его сейчас.
    await new Promise((r) => chrome.runtime.sendMessage({ type: "vgd-app-up" }, () => r()));
    document.getElementById("msg").textContent = t("готово — ссылка в очереди, о скачанном скажет уведомление windows ✓", "done — the link is queued, a windows notification will tell you when it's downloaded ✓");
    document.getElementById("hint").textContent = "";
    setTimeout(() => window.close(), 400);
  } else if (tries === 50) {
    clearInterval(timer);
    document.getElementById("msg").textContent = t("программа не запустилась", "the app didn't start");
    const hint = document.getElementById("hint");
    hint.textContent = t(
      "откройте very good downloader вручную, в «настройки» → «расширение для браузера» нажмите «включить запуск» и попробуйте ещё раз. ",
      "open very good downloader manually, go to «settings» → «browser extension», click «enable launch» and try again. "
    );
    const again = document.createElement("a");
    again.href = launch;
    again.textContent = t("повторить", "retry");
    hint.appendChild(again);
  }
}, 300);

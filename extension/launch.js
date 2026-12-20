// Запуск программы, когда она закрыта: открываем vgd://add?url=… из страницы расширения
// (из фоновой части браузер внешние протоколы не открывает). Программа стартует в фоне, без окна,
// и сразу занимает порт — ждём ответа (обычно доли секунды) и закрываемся.

const params = new URLSearchParams(location.search);
const url = params.get("u") || "";
const transferId = params.get("player");
const launch = url ? "vgd://add?url=" + encodeURIComponent(url) : "vgd://add";

// Язык тот же, что у страницы: background кладёт его в storage из GET /status.
let lang = (navigator.language || "en").toLowerCase().startsWith("ru") ? "ru" : "en";
const t = (ru, en) => (lang === "ru" ? ru : en);
function launchPlayer(id) {
  const message = document.getElementById("msg");
  const hint = document.getElementById("hint");
  document.title = "Крутой Player";
  if (!/^[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$/.test(id)) {
    message.textContent = t("Неверная ссылка для запуска Player", "Invalid Player launch link");
    hint.textContent = "";
    return;
  }
  message.textContent = t("Открываю Крутой Player…", "Opening Krutoi Player…");
  hint.textContent = t(
    "Если браузер спросит, разрешите открыть Player. Если запроса нет, нажмите ссылку: ",
    "If the browser asks, allow it to open Player. If no prompt appears, click: "
  );
  const link = document.createElement("a");
  link.href = `krutoy-player://import/${id}`;
  link.textContent = t("Открыть Крутой Player", "Open Krutoi Player");
  hint.append(link);
  link.click();
  setTimeout(() => {
    message.textContent = t("Не удалось передать список", "The list could not be sent");
    hint.textContent = t("Закройте эту вкладку и повторите передачу со страницы музыки.", "Close this tab and retry from the music page.");
  }, 30000);
}

function start() {
  if (transferId !== null) {
    launchPlayer(transferId);
    return;
  }
  launchVgd();
}

try {
  chrome.storage.local.get("vgdLang", (v) => {
    if (v && (v.vgdLang === "ru" || v.vgdLang === "en")) lang = v.vgdLang;
    start();
  });
} catch { start(); }

async function appIsUp() {
  try {
    const r = await fetch("http://127.0.0.1:38517/ping", { headers: { "X-VGD": "1" } });
    return r.ok;
  } catch {
    return false;
  }
}

function launchVgd() {
  document.getElementById("msg").textContent = t("запускаю very good downloader в фоне…", "starting very good downloader in the background…");
  document.getElementById("hint").textContent = t(
    "если браузер спросит «открыть приложение?» — нажмите «открыть» и отметьте «всегда разрешать». вкладка закроется сама.",
    "if the browser asks «open the app?» — click «open» and tick «always allow». this tab closes itself."
  );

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
      const result = await new Promise((resolve) => chrome.runtime.sendMessage(
        { type: "vgd-app-up" }, (response) => resolve(response || { ok: false })
      ));
      if (result.ok) {
        document.getElementById("msg").textContent = t("готово — передача принята программой ✓", "done — the app accepted the transfer ✓");
        document.getElementById("hint").textContent = "";
        setTimeout(() => window.close(), 400);
      } else {
        document.getElementById("msg").textContent = t("программа запущена, но передача ещё не подтверждена", "the app is running, but the transfer is not yet confirmed");
        document.getElementById("hint").textContent = t("данные сохранены; повторите передачу после проверки соединения.", "the data is saved; retry after checking the connection.");
      }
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
}

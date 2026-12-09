// Вход в аккаунт для программы (YouTube / YouTube Music, SoundCloud, Bandcamp).
// Если в программе включено «брать звук от аккаунта», расширение передаёт ей куки этого сайта —
// только в программу на этом компьютере (127.0.0.1), больше никуда. С ними YouTube Music Premium
// отдаёт AAC 256 kbps, SoundCloud Go+ — полные треки в 256 kbps, а Bandcamp — прямые FLAC
// бесплатных ($0) и купленных релизов.
// Программа открывает сайт с меткой #vgd-login — тогда передаём сразу и говорим, получилось ли.
// Без метки — тихо, не чаще раза в полчаса (куки входа время от времени меняются).

(() => {
  const service = /(^|\.)soundcloud\.com$/.test(location.hostname)
    ? "soundcloud"
    : /(^|\.)bandcamp\.com$/.test(location.hostname)
      ? "bandcamp"
      : "youtube";
  const force = location.hash.includes("vgd-login");
  // Тот же язык, что у страницы: background кладёт его в storage из GET /status.
  let lang = (navigator.language || "en").toLowerCase().startsWith("ru") ? "ru" : "en";
  try {
    chrome.storage.local.get("vgdLang", (v) => {
      if (v && (v.vgdLang === "ru" || v.vgdLang === "en")) lang = v.vgdLang;
    });
  } catch {
    /* вне расширения */
  }
  const t = (ru, en) => (lang === "ru" ? ru : en);

  function say(text, ok) {
    const show = () => {
      const el = document.createElement("div");
      el.textContent = text;
      el.style.cssText =
        "position:fixed;right:24px;bottom:24px;z-index:2147483647;max-width:360px;padding:12px 16px;border-radius:12px;" +
        "font:14px/1.4 system-ui,sans-serif;color:#fff;box-shadow:0 6px 24px rgba(0,0,0,.3);background:" +
        (ok ? "#2e7d32" : "#b3261e");
      document.documentElement.appendChild(el);
      setTimeout(() => el.remove(), 7000);
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", show);
    else show();
  }

  try {
    chrome.runtime.sendMessage({ type: "vgd-cookies", service, force }, (res) => {
      if (chrome.runtime.lastError || !force || !res) return;
      const site = service === "youtube" ? "YouTube" : service === "soundcloud" ? "SoundCloud" : "Bandcamp";
      if (res.state === "saved" && res.logged)
        say(t(`Вход в ${site} передан в Very Good Downloader ✓`, `Signed in to ${site} — sent to Very Good Downloader ✓`), true);
      else if (res.state === "saved")
        say(t(`Вы не вошли в ${site} в этом браузере — войдите и обновите страницу.`, `You're not signed in to ${site} in this browser — sign in and reload the page.`), false);
      else if (res.state === "unwanted")
        say(t(`В программе вход в ${site} выключен — включите в «Настройки → аккаунты».`, `Sign-in for ${site} is off in the app — enable it in "Settings → accounts".`), false);
      else if (res.state === "offline")
        say(t("Very Good Downloader не запущен — откройте программу и нажмите «войти через браузер» ещё раз.", "Very Good Downloader isn't running — open the app and click «browser sign-in» again."), false);
      else say(t("Не удалось передать вход: ", "Couldn't pass the sign-in: ") + (res.error || t("ошибка", "error")), false);
    });
  } catch {
    // расширение перезагрузили — вкладка о нём не знает
  }
})();

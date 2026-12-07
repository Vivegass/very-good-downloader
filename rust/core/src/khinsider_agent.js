// Невидимый браузер KHInsider для программы Very Good Downloader (окно WebView2/WebView).
// Сайт закрыт проверкой Cloudflare: пользователь проходит её в окне входа, а этот код затем
// отдаёт программе HTML страниц khinsider.com с его куками. Разбор страниц делает ядро (Rust).
(() => {
  if (window.__vgdKhi) return;
  window.__vgdKhi = 1;
  const post = (o) => window.ipc && window.ipc.postMessage(JSON.stringify(o));

  /** Признаки челленджа Cloudflare в тексте страницы: «Just a moment…», скрипты cf-chl. */
  const challengeText = (html) => /just a moment/i.test(html) || html.indexOf("cf-chl") >= 0;

  const challenge = () => {
    const t = (document.title || "") + " " + (document.documentElement ? document.documentElement.innerHTML : "");
    return challengeText(t);
  };

  const state = () => post({ type: "state", state: challenge() ? "expired" : "ready" });

  /** Загрузить страницу в контексте сайта (с куками пользователя) и отдать её HTML.
   *  403/503 или челлендж вместо страницы — проверка устарела (cloudflare_expired). */
  window.__vgdKhiFetch = async (rid, url) => {
    try {
      const r = await fetch(url, { credentials: "include" });
      const text = await r.text();
      if (r.status === 403 || r.status === 503 || challengeText(text)) {
        return post({ rid, error: "cloudflare_expired", reason: "cloudflare показал проверку вместо страницы" });
      }
      // url — адрес после переадресаций (поиск khinsider переадресует на страницу альбома)
      post({ rid, status: r.status, text, url: r.url });
    } catch (e) {
      post({ rid, error: "fetch_failed", reason: String((e && (e.message || e.error)) || e) });
    }
  };

  const later = () => setTimeout(state, 1500);
  document.readyState === "complete" ? later() : addEventListener("load", later);
})();

// Невидимый браузер KHInsider для программы Very Good Downloader (окно WebView2/WebView).
// Сайт закрыт проверкой Cloudflare: пользователь проходит её в окне входа, а этот код затем
// отдаёт программе HTML страниц khinsider.com с его куками. Разбор страниц делает ядро (Rust).
//
// Автопрохождение фонового челленджа: если fetch получил 403/503 или «Just a moment…»,
// запрос НЕ умирает сразу — он прячется в очередь sessionStorage и делается настоящая
// навигация на адрес. Cloudflare сам проходит неинтерактивную проверку и ставит куку;
// после перезагрузки документа этот скрипт стартует заново, дожидается конца проверки
// (опрос каждые 500 мс до 8 с) и дописывает очередь обычными fetch — ответы уходят с теми
// же rid. Интерактивный Turnstile за 8 с не исчезает — тогда очередь отдаёт
// cloudflare_expired, и ядро помечает проверку устаревшей.
(() => {
  if (window.__vgdKhi) return;
  window.__vgdKhi = 1;
  const post = (o) => window.ipc && window.ipc.postMessage(JSON.stringify(o));

  /** Сколько ждём автопрохода проверки (опрос каждые 500 мс): интерактивный
   *  Turnstile дольше не ждём — честно отдаём cloudflare_expired. */
  const WAIT_MS = 8000;
  const STEP_MS = 500;
  /** Очередь незавершённых запросов в sessionStorage: та же origin, поэтому
   *  очередь переживает навигацию (после неё скрипт стартует заново). */
  const QUEUE_KEY = "vgdKhiPending";

  /** Признаки челленджа Cloudflare в тексте страницы: «Just a moment…», скрипты
   *  cf-chl, виджет Turnstile. Скрипты challenge-platform сюда не входят — их
   *  Cloudflare подмешивает и в обычные страницы (фоновая детекция ботов). */
  const challengeText = (html) =>
    /just a moment/i.test(html) ||
    html.indexOf("cf-chl") >= 0 ||
    html.indexOf("cf-turnstile") >= 0;

  const challenge = () => {
    const t = (document.title || "") + " " + (document.documentElement ? document.documentElement.innerHTML : "");
    return challengeText(t);
  };

  /** Очередь {rid,url}: добавить/прочитать/очистить в sessionStorage. */
  const queue = {
    load() {
      try {
        return JSON.parse(sessionStorage.getItem(QUEUE_KEY) || "[]");
      } catch (e) {
        return [];
      }
    },
    add(item) {
      const list = this.load().filter((x) => x.rid !== item.rid);
      list.push(item);
      try {
        sessionStorage.setItem(QUEUE_KEY, JSON.stringify(list));
      } catch (e) {}
    },
    clear() {
      try {
        sessionStorage.removeItem(QUEUE_KEY);
      } catch (e) {}
    },
  };

  /** Челлендж ещё на экране? Опрос каждые 500 мс до 8 с. true — проверка исчезла
   *  (в этом документе или после перезагрузки, которую устроил сам Cloudflare). */
  const waitChallengeGone = async () => {
    const end = Date.now() + WAIT_MS;
    for (;;) {
      if (!challenge()) return true;
      if (Date.now() + STEP_MS > end) return false;
      await new Promise((r) => setTimeout(r, STEP_MS));
    }
  };

  /** Ответить на все отложенные запросы: после автопрохода кука уже действует.
   *  Очищаем очередь ДО ответов — каждый rid отвечается ровно один раз, повторный
   *  челлендж на том же адресе отдаёт ошибку, а не водит кругами. */
  const flushQueue = async () => {
    const items = queue.load();
    if (!items.length) return;
    queue.clear();
    for (const item of items) {
      try {
        const r = await fetch(item.url, { credentials: "include" });
        const text = await r.text();
        if (r.status === 403 || r.status === 503 || challengeText(text)) {
          post({ rid: item.rid, error: "cloudflare_expired", reason: "cloudflare показал проверку вместо страницы" });
        } else {
          post({ rid: item.rid, status: r.status, text, url: r.url });
        }
      } catch (e) {
        post({ rid: item.rid, error: "fetch_failed", reason: String((e && (e.message || e.error)) || e) });
      }
    }
  };

  /** Пуск после загрузки документа: дожидаемся (если надо) конца проверки,
   *  доделываем очередь и только потом объявляем ready. Промежуточных состояний
   *  наружу не отдаём — клиент ждёт ответа на свой rid до 45 с. */
  const boot = async () => {
    if (challenge()) {
      const passed = await waitChallengeGone();
      if (!passed) {
        for (const item of queue.load()) {
          post({ rid: item.rid, error: "cloudflare_expired", reason: "cloudflare ждёт интерактивную проверку (Turnstile)" });
        }
        queue.clear();
        post({ type: "state", state: "expired" });
        return;
      }
    }
    await flushQueue();
    post({ type: "state", state: "ready" });
  };

  /** Загрузить страницу в контексте сайта (с куками пользователя) и отдать её HTML.
   *  403/503 или челлендж вместо страницы — прячем запрос в очередь и делаем
   *  настоящую навигацию на адрес (проверка проходится как у человека); ответ
   *  придёт после перезагрузки, с тем же rid (см. boot/flushQueue). */
  window.__vgdKhiFetch = async (rid, url) => {
    try {
      const r = await fetch(url, { credentials: "include" });
      const text = await r.text();
      if (r.status === 403 || r.status === 503 || challengeText(text)) {
        queue.add({ rid, url });
        window.location.href = url;
        return; // ответит flushQueue после перезагрузки документа
      }
      // url — адрес после переадресаций (поиск khinsider переадресует на страницу альбома)
      post({ rid, status: r.status, text, url: r.url });
    } catch (e) {
      post({ rid, error: "fetch_failed", reason: String((e && (e.message || e.error)) || e) });
    }
  };

  const later = () => setTimeout(boot, 1500);
  document.readyState === "complete" ? later() : addEventListener("load", later);
})();

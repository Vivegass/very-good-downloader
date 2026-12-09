package io.github.vivegass.vgd

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.webkit.WebViewClient
import io.github.vivegass.vgd.core.KhinsiderSearcher
import io.github.vivegass.vgd.core.VgdException
import io.github.vivegass.vgd.core.khinsiderAgentJs
import org.json.JSONObject
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

/**
 * Страницы KHInsider от пользователя — «невидимый браузер», как WebView2 на ПК:
 * скрытый WebView с downloads.khinsider.com (проверку cloudflare пользователь прошёл в окне входа
 * `LoginActivity`, куки — общий CookieManager) и тот же `khinsider_agent.js` из ядра.
 * Ядро зовёт `directFetch` из своей нити; WebView живёт в главной.
 */
object KhinsiderAgent : KhinsiderSearcher {
    /** Тот же «настольный» браузер, что и в окне входа: cloudflare строг к мобильному WebView. */
    const val DESKTOP_UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36"

    private val main = Handler(Looper.getMainLooper())
    private lateinit var app: Context
    private var web: WebView? = null
    @Volatile private var state: JSONObject? = null
    private var stateLatch = CountDownLatch(1)
    private val waiting = ConcurrentHashMap<Long, Pair<CountDownLatch, Array<JSONObject?>>>()
    private val nextRid = AtomicLong(1)

    fun attach(context: Context) {
        app = context.applicationContext
    }

    /** Обёртка для страницы: `window.ipc.postMessage` (как в WebView2) → Kotlin. */
    fun script(): String = "window.ipc = { postMessage: function (s) { VgdBridge.post(s); } };\n" + khinsiderAgentJs()

    private class Bridge {
        @JavascriptInterface
        fun post(s: String) {
            val o = try { JSONObject(s) } catch (_: Exception) { return }
            if (o.optString("type") != "state") {
                val rid = o.optLong("rid", -1)
                waiting[rid]?.let { (latch, box) ->
                    box[0] = o
                    latch.countDown()
                }
                return
            }
            // состояние проверки ядро узнаёт из state-файла, здесь только защёлка «страница готова»
            state = o
            stateLatch.countDown()
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun ensureWeb() {
        if (web != null) return
        stateLatch = CountDownLatch(1)
        state = null
        val w = WebView(app)
        // невиртуальный размер окна: Turnstile палит WebView 0×0 (на пк — виртуальное окно 1280×800)
        w.layout(0, 0, 1280, 800)
        w.settings.javaScriptEnabled = true
        w.settings.domStorageEnabled = true
        w.settings.userAgentString = DESKTOP_UA
        CookieManager.getInstance().setAcceptCookie(true)
        w.addJavascriptInterface(Bridge(), "VgdBridge")
        w.webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView, url: String) {
                view.evaluateJavascript(script(), null)
            }
        }
        w.loadUrl("https://downloads.khinsider.com/")
        web = w
    }

    /** Закрыть агента (после следующей проверки он лениво запустится заново, уже с чистой сессией). */
    fun reset() = main.post {
        web?.destroy()
        web = null
    }

    /** Защёлка «страница загрузилась» — та, что создал `ensureWeb` (в главной нити), а не прежняя. */
    private fun prepare(): CountDownLatch {
        val done = CountDownLatch(1)
        var latch: CountDownLatch? = null
        main.post {
            ensureWeb()
            latch = stateLatch
            done.countDown()
        }
        done.await(10, TimeUnit.SECONDS)
        return latch ?: stateLatch
    }

    /** Страница уже прислала готовность? */
    private fun readyNow(): Boolean = state?.optString("state") == "ready"

    /** Опрос флага состояния (шаг ~250 мс): true — страница снова готова. */
    private fun awaitReady(timeoutMs: Long): Boolean {
        val end = System.currentTimeMillis() + timeoutMs
        while (!readyNow()) {
            if (System.currentTimeMillis() >= end) return false
            try {
                Thread.sleep(250)
            } catch (_: InterruptedException) {
                return false
            }
        }
        return true
    }

    /** Настоящая навигация: на новой загрузке страницы Turnstile решает челлендж сам. */
    private fun recoverReady(): Boolean {
        state = null
        main.post { web?.loadUrl("https://downloads.khinsider.com/") }
        return awaitReady(10_000)
    }

    /** HTML страницы khinsider с куками пользователя; челлендж вместо страницы — проверка истекла. */
    override fun directFetch(url: String): String {
        // ждём, пока страница загрузится и скажет, пройдена ли проверка cloudflare
        if (!prepare().await(40, TimeUnit.SECONDS)) {
            reset()
            throw VgdException.Failed(T("страница khinsider не загрузилась (нет связи)", "KHInsider page didn't load (offline)"))
        }
        // проверка не готова — не падаем сразу: пробуем настоящую навигацию (авто-челлендж)
        if (!readyNow() && !recoverReady()) {
            reset()
            throw VgdException.Failed(T("cloudflare_expired: проверка cloudflare устарела — пройдите её заново в настройках", "cloudflare_expired: Cloudflare check expired — verify again in settings"))
        }
        val rid = nextRid.getAndIncrement()
        val latch = CountDownLatch(1)
        val box = arrayOfNulls<JSONObject>(1)
        waiting[rid] = latch to box
        val js = "window.__vgdKhiFetch && window.__vgdKhiFetch($rid, ${JSONObject.quote(url)})"
        main.post { web?.evaluateJavascript(js, null) }
        try {
            if (!latch.await(45, TimeUnit.SECONDS)) throw VgdException.Failed(T("khinsider не ответил за 45 с", "KHInsider didn't respond within 45 s"))
        } finally {
            waiting.remove(rid)
        }
        val r = box[0]!!
        r.optString("error").takeIf { it.isNotEmpty() }?.let {
            throw VgdException.Failed("$it: ${r.optString("reason")}")
        }
        return r.optString("text")
    }
}

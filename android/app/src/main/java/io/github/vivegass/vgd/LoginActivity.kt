@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.vivegass.vgd

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.ViewGroup
import android.webkit.CookieManager
import android.widget.FrameLayout
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import io.github.vivegass.vgd.ui.Style
import io.github.vivegass.vgd.ui.VgdTheme
import java.io.File

/**
 * Вход на сайт в окне программы: пароль вводится на странице самого сайта, программа его не видит.
 * - VK: сессия остаётся в WebView (общий CookieManager) — ею пользуется скрытый агент поиска (`VkAgent`);
 * - YouTube: после входа куки сохраняются в `cookies.txt` (для 18+ и закрытых видео; правило «куки только
 *   при повторе» остаётся) и в аккаунт ядра (`accounts/youtube.txt`): с Premium музыка YouTube Music — AAC 256.
 *   Google может не пустить во встроенный браузер — тогда `cookies.txt` с ПК.
 * - SoundCloud: куки → `accounts/soundcloud.txt` (с Go+ — AAC 256 и полные треки Go+).
 * - Bandcamp: куки → `accounts/bandcamp.txt` (кука identity — прямой FLAC бесплатных ($0) и купленных релизов).
 * - KHInsider: пользователь решает проверку cloudflare сам; чистый DOM → состояние «ready»
 *   (куки остаются в WebView, ими пользуется скрытый агент `KhinsiderAgent`).
 */
class LoginActivity : ComponentActivity() {
    private var web: WebView? = null
    private var site = VK
    private var finishedOnce = false
    private var soundCloudLoginClicked = false

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        site = intent.getStringExtra(EXTRA_SITE) ?: VK
        val mode = intent.getStringExtra(EXTRA_MODE) ?: MODE_DEFAULT
        val title = when (site) {
            VK -> T("Вход в VK", "Sign in to VK")
            SOUNDCLOUD -> T("Вход в SoundCloud", "Sign in to SoundCloud")
            BANDCAMP -> T("Вход в Bandcamp", "Sign in to Bandcamp")
            KHINSIDER -> T("Проверка KHInsider", "Verify KHInsider")
            else -> T("Вход в YouTube", "Sign in to YouTube")
        }
        val start = when (site) {
            VK -> if (mode == MODE_VK_APP) {
                "https://id.vk.com/auth?app_id=7913379&v=1.56.0&redirect_uri=https%3A%2F%2Fm.vk.com%2F"
            } else {
                "https://m.vk.com/"
            }
            SOUNDCLOUD -> "https://soundcloud.com/"
            BANDCAMP -> "https://bandcamp.com/"
            KHINSIDER -> "https://downloads.khinsider.com/"
            else -> "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2F"
        }
        setContent {
            var progress by remember { mutableIntStateOf(0) }
            var canGoBack by remember { mutableStateOf(false) }
            BackHandler(enabled = canGoBack) {
                val parent = web?.parent as? FrameLayout
                if (parent != null && parent.childCount > 1) {
                    val top = parent.getChildAt(parent.childCount - 1) as? WebView
                    if (top?.canGoBack() == true) top.goBack() else {
                        parent.removeView(top)
                        top?.destroy()
                    }
                    canGoBack = parent.childCount > 1 || web?.canGoBack() == true
                } else {
                    web?.goBack()
                }
            }
            VgdTheme(Style.pref(this), Style.colors(this)) {
                Scaffold(
                    contentWindowInsets = WindowInsets.safeDrawing,
                    topBar = {
                        Column {
                            TopAppBar(
                                title = { Text(title) },
                                navigationIcon = {
                                    IconButton(onClick = { finish() }) {
                                        Icon(Icons.Default.ArrowBack, contentDescription = T("Закрыть", "Close"))
                                    }
                                },
                                actions = { TextButton(onClick = { done(site) }) { Text(T("готово", "Done")) } },
                            )
                            if (progress in 1..99) {
                                LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                            }
                        }
                    },
                ) { pad ->
                    AndroidView(
                        modifier = Modifier.fillMaxSize().padding(pad).imePadding(),
                        factory = { ctx ->
                            val container = FrameLayout(ctx).apply {
                                layoutParams = ViewGroup.LayoutParams(
                                    ViewGroup.LayoutParams.MATCH_PARENT,
                                    ViewGroup.LayoutParams.MATCH_PARENT,
                                )
                            }

                            val cleanMobileUa = WebSettings.getDefaultUserAgent(ctx)
                                .replace("; wv)", ")")
                                .replace(Regex("Version/\\d+\\.\\d+\\s+"), "")

                            fun configureSettings(w: WebView) {
                                w.settings.javaScriptEnabled = true
                                w.settings.domStorageEnabled = true
                                w.settings.databaseEnabled = true
                                w.settings.useWideViewPort = true
                                w.settings.loadWithOverviewMode = true
                                w.settings.javaScriptCanOpenWindowsAutomatically = true
                                w.settings.setSupportMultipleWindows(true)
                                w.settings.mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
                                // KHInsider — десктопный UA: cloudflare строг к мобильному WebView
                                w.settings.userAgentString = when (site) {
                                    VK -> MOBILE_CHROME_UA
                                    KHINSIDER -> KhinsiderAgent.DESKTOP_UA
                                    else -> cleanMobileUa
                                }
                                CookieManager.getInstance().setAcceptCookie(true)
                                CookieManager.getInstance().setAcceptThirdPartyCookies(w, true)
                            }

                            val mainWeb = WebView(ctx).apply {
                                layoutParams = FrameLayout.LayoutParams(
                                    ViewGroup.LayoutParams.MATCH_PARENT,
                                    ViewGroup.LayoutParams.MATCH_PARENT,
                                )
                                configureSettings(this)
                                if (site == VK) addJavascriptInterface(StateBridge(), "VgdBridge")

                                webChromeClient = object : WebChromeClient() {
                                    override fun onProgressChanged(view: WebView, newProgress: Int) {
                                        progress = newProgress
                                        canGoBack = container.childCount > 1 || view.canGoBack()
                                    }

                                    override fun onCreateWindow(
                                        view: WebView,
                                        isDialog: Boolean,
                                        isUserGesture: Boolean,
                                        resultMsg: android.os.Message,
                                    ): Boolean {
                                        val popup = WebView(ctx).apply {
                                            layoutParams = FrameLayout.LayoutParams(
                                                ViewGroup.LayoutParams.MATCH_PARENT,
                                                ViewGroup.LayoutParams.MATCH_PARENT,
                                            )
                                            configureSettings(this)
                                            webChromeClient = object : WebChromeClient() {
                                                override fun onProgressChanged(v: WebView, p: Int) {
                                                    progress = p
                                                }
                                                override fun onCloseWindow(window: WebView) {
                                                    container.removeView(window)
                                                    window.destroy()
                                                    canGoBack = view.canGoBack()
                                                    view.url?.let { checkSession(it) }
                                                }
                                            }
                                            webViewClient = object : WebViewClient() {
                                                override fun shouldOverrideUrlLoading(v: WebView, req: WebResourceRequest): Boolean {
                                                    val u = req.url
                                                    return if (u.scheme != "http" && u.scheme != "https") openExternal(v, u) else false
                                                }
                                                override fun onPageFinished(v: WebView, url: String) {
                                                    checkSession(url)
                                                }
                                            }
                                        }
                                        container.addView(popup)
                                        canGoBack = true
                                        val transport = resultMsg.obj as WebView.WebViewTransport
                                        transport.webView = popup
                                        resultMsg.sendToTarget()
                                        return true
                                    }
                                }

                                webViewClient = object : WebViewClient() {
                                    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                                        val uri = request.url
                                        return if (uri.scheme != "http" && uri.scheme != "https") openExternal(view, uri) else false
                                    }

                                    override fun onPageFinished(view: WebView, url: String) {
                                        canGoBack = container.childCount > 1 || view.canGoBack()
                                        if (site == VK) view.evaluateJavascript(VkAgent.script(), null)
                                        if (site == SOUNDCLOUD && !soundCloudLoginClicked &&
                                            (url.startsWith("https://soundcloud.com") || url.startsWith("https://m.soundcloud.com"))
                                        ) {
                                            val cm = CookieManager.getInstance()
                                            val logged = listOf(
                                                "https://soundcloud.com",
                                                "https://m.soundcloud.com",
                                                "https://secure.soundcloud.com",
                                            ).any {
                                                cm.getCookie(it)?.contains("oauth_token=") == true
                                            }
                                            if (!logged) {
                                                soundCloudLoginClicked = true
                                                view.evaluateJavascript("""
                                                    (() => {
                                                        const el = Array.from(document.querySelectorAll('button, a')).find(b => /sign in/i.test((b.textContent || '').trim()));
                                                        if (el) el.click();
                                                    })();
                                                """.trimIndent(), null)
                                            }
                                        }
                                        checkSession(url)
                                    }
                                }
                                loadUrl(start)
                            }
                            web = mainWeb
                            container.addView(mainWeb)
                            container
                        },
                    )
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        web?.url?.let { checkSession(it) }
    }

    private fun openExternal(view: WebView, uri: Uri): Boolean = try {
        val external = if (uri.scheme == "intent") {
            Intent.parseUri(uri.toString(), Intent.URI_INTENT_SCHEME)
        } else {
            Intent(Intent.ACTION_VIEW, uri)
        }
        external.component = null
        external.selector = null
        if (external.resolveActivity(packageManager) != null) {
            startActivity(external)
        } else {
            val fallback = external.getStringExtra("browser_fallback_url")
                ?: uri.getQueryParameter("browser_fallback_url")
            if (!fallback.isNullOrBlank()) view.loadUrl(fallback)
        }
        true
    } catch (_: Exception) {
        true
    }

    private fun checkSession(url: String) {
        if (finishedOnce) return
        val cm = CookieManager.getInstance()
        when (site) {
            VK -> {
                syncVkDomainCookies()
                val lower = url.lowercase()
                if (hasVkSessionCookie() && !lower.contains("id.vk.") && !lower.contains("login")) {
                    VkAgent.setLogged(true)
                    done(VK)
                }
            }
            SOUNDCLOUD -> {
                val logged = listOf(
                    "https://soundcloud.com",
                    "https://m.soundcloud.com",
                    "https://secure.soundcloud.com",
                ).any {
                    cm.getCookie(it)?.contains("oauth_token=") == true
                }
                if (logged) done(SOUNDCLOUD)
            }
            BANDCAMP -> {
                if (cm.getCookie("https://bandcamp.com")?.contains("identity=") == true) done(BANDCAMP)
            }
            KHINSIDER -> {
                // только страница khinsider (не пустой экран до начала загрузки)
                if (url.contains("khinsider")) checkKhiDom()
            }
            YOUTUBE -> {
                val logged = url.contains("youtube.com") && listOf(
                    "https://www.youtube.com",
                    "https://m.youtube.com",
                    "https://music.youtube.com",
                ).any {
                    val cookies = cm.getCookie(it).orEmpty()
                    cookies.contains("SAPISID=") || cookies.contains("__Secure-3PAPISID=")
                }
                if (logged) done(YOUTUBE)
            }
        }
    }

    private fun syncVkDomainCookies() {
        val cm = CookieManager.getInstance()
        if (hasSession(cm.getCookie("https://vk.com"))) return
        var copied = false
        for (url in listOf("https://vk.ru", "https://m.vk.ru")) {
            val raw = cm.getCookie(url) ?: continue
            if (!hasSession(raw)) continue
            raw.split(';').map { it.trim() }.filter { it.startsWith("remix") && it.contains('=') }.forEach { cookie ->
                val (name, value) = cookie.split('=', limit = 2)
                cm.setCookie("https://vk.com", "$name=$value; Domain=.vk.com; Path=/; Secure; HttpOnly")
                copied = true
            }
        }
        if (copied) cm.flush()
    }

    private fun hasVkSessionCookie(): Boolean {
        val cm = CookieManager.getInstance()
        return listOf("https://vk.com", "https://m.vk.com", "https://vk.ru", "https://m.vk.ru").any {
            hasSession(cm.getCookie(it))
        }
    }

    private fun hasSession(cookies: String?): Boolean =
        cookies?.contains("remixsid=") == true || cookies?.contains("remixnsid=") == true

    /**
     * KHInsider: чистый DOM (нет «Just a moment» и cf-скриптов) → куки в WebView и состояние
     * «ready» в ядре, окно закрывается. Челлендж на экране — ничего не делать: пользователь
     * решает капчу сам, после решения страница перезагрузится и проверка повторится.
     */
    private fun checkKhiDom() {
        web?.evaluateJavascript(KHI_CLEAN_JS) { dirty ->
            if (dirty == "\"0\"" && !finishedOnce) {
                CookieManager.getInstance().flush()
                try {
                    io.github.vivegass.vgd.core.khinsiderSetState("ready")
                } catch (_: Throwable) {
                    // ядро может быть ещё не готово — состояние запишет следующий вход
                }
                done(KHINSIDER)
            }
        }
    }

    /** Сообщения vk_agent.js в окне входа: только «вошёл / не вошёл». */
    private class StateBridge {
        @android.webkit.JavascriptInterface
        fun post(s: String) {
            val o = try { org.json.JSONObject(s) } catch (_: Exception) { return }
            if (o.optString("type") == "state" && o.has("logged")) VkAgent.setLogged(o.optBoolean("logged"))
        }
    }

    private fun done(site: String) {
        if (finishedOnce) return
        finishedOnce = true
        CookieManager.getInstance().flush()
        when (site) {
            VK -> VkAgent.reset() // агент перезагрузит страницу уже с новой сессией
            SOUNDCLOUD -> {
                val text = netscape(listOf(
                    "https://soundcloud.com" to ".soundcloud.com",
                    "https://m.soundcloud.com" to ".soundcloud.com",
                    "https://secure.soundcloud.com" to ".soundcloud.com",
                    "https://api-v2.soundcloud.com" to ".soundcloud.com",
                ), "SoundCloud")
                Vgd.addLog(if (text != null && saveAccount("soundcloud", text)) T("SoundCloud: вход выполнен", "SoundCloud: Signed in") else T("SoundCloud: вход не найден — куки не сохранены", "SoundCloud: Not signed in — cookies weren't saved"))
            }
            BANDCAMP -> {
                val text = netscape(listOf(
                    "https://bandcamp.com" to ".bandcamp.com",
                    "https://secure.bandcamp.com" to ".bandcamp.com",
                ), "Bandcamp")
                Vgd.addLog(if (text != null && saveAccount("bandcamp", text)) T("Bandcamp: вход выполнен", "Bandcamp: Signed in") else T("Bandcamp: вход не найден — куки не сохранены", "Bandcamp: Not signed in — cookies weren't saved"))
            }
            KHINSIDER -> {
                // куки остаются в WebView (общий CookieManager) — их возьмёт скрытый агент;
                // агент перезагрузит страницу уже с чистой сессией
                KhinsiderAgent.reset()
                Vgd.addLog(T("KHInsider: проверка cloudflare пройдена", "KHInsider: Cloudflare check passed"))
            }
            else -> {
                val n = saveYoutubeCookies(this)
                Vgd.addLog(if (n > 0) T("YouTube: сохранено кук — $n (cookies.txt)", "YouTube: Cookies saved — $n (cookies.txt)") else T("YouTube: вход не найден — куки не сохранены", "YouTube: Not signed in — cookies weren't saved"))
            }
        }
        setResult(RESULT_OK)
        finish()
    }

    override fun onDestroy() {
        web?.destroy()
        web = null
        super.onDestroy()
    }

    companion object {
        const val EXTRA_SITE = "site"
        const val EXTRA_MODE = "mode"
        const val MODE_DEFAULT = "default"
        const val MODE_VK_APP = "vk_app"
        const val MODE_KHINSIDER = "khinsider"
        const val MOBILE_CHROME_UA = "Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Mobile Safari/537.36"
        const val VK = "vk"
        const val YOUTUBE = "youtube"
        const val SOUNDCLOUD = "soundcloud"
        const val BANDCAMP = "bandcamp"
        const val KHINSIDER = "khinsider"

        /** чистый dom у khinsider: «1» — на экране челлендж cloudflare, «0» — страница чистая. */
        private const val KHI_CLEAN_JS =
            "(function(){var t=(document.title||'')+' '+(document.documentElement?document.documentElement.innerHTML:'');" +
                "return /just a moment/i.test(t)||t.indexOf('cf-chl')>=0?'1':'0';})()"

        fun intent(ctx: Context, site: String, mode: String = MODE_DEFAULT) = Intent(ctx, LoginActivity::class.java)
            .putExtra(EXTRA_SITE, site)
            .putExtra(EXTRA_MODE, mode)

        fun logoutVk() {
            val cm = CookieManager.getInstance()
            for (url in listOf("https://vk.com", "https://m.vk.com", "https://vk.ru", "https://id.vk.com", "https://id.vk.ru")) {
                val raw = cm.getCookie(url) ?: continue
                raw.split(';').map { it.trim() }.filter { it.contains('=') }.forEach { cookie ->
                    val name = cookie.substringBefore('=')
                    cm.setCookie(url, "$name=; Max-Age=0; Path=/")
                }
            }
            cm.flush()
            VkAgent.setLogged(false)
            VkAgent.reset()
        }

        /** Гасим куки bandcamp.com в WebView (аккаунт ядра удаляет accountLogout). */
        fun logoutBandcamp() {
            val cm = CookieManager.getInstance()
            for (url in listOf("https://bandcamp.com", "https://secure.bandcamp.com")) {
                val raw = cm.getCookie(url) ?: continue
                raw.split(';').map { it.trim() }.filter { it.contains('=') }.forEach { cookie ->
                    val name = cookie.substringBefore('=')
                    cm.setCookie(url, "$name=; Max-Age=0; Path=/")
                }
            }
            cm.flush()
        }

        fun cookiesFile(ctx: Context) = File(File(ctx.filesDir, "vgd"), "cookies.txt")

        /**
         * Куки youtube.com / google.com из WebView → `cookies.txt` (формат Netscape, его читает yt-dlp).
         * WebView отдаёт только «имя=значение», поэтому домен — общий, срок — на год вперёд.
         */
        fun saveYoutubeCookies(ctx: Context): Int {
            val text = netscape(listOf(
                "https://www.youtube.com" to ".youtube.com",
                "https://m.youtube.com" to ".youtube.com",
                "https://music.youtube.com" to ".youtube.com",
                "https://accounts.google.com" to ".google.com",
            ), "YouTube") ?: return 0
            val f = cookiesFile(ctx)
            f.parentFile?.mkdirs()
            f.writeText(text)
            saveAccount("youtube", text)
            return text.lines().count { it.isNotEmpty() && !it.startsWith("#") }
        }

        /** Куки сайтов из WebView в формате Netscape; null — кук нет. */
        fun netscape(sites: List<Pair<String, String>>, name: String): String? {
            val cm = CookieManager.getInstance()
            val expires = System.currentTimeMillis() / 1000 + 365L * 24 * 3600
            val lines = mutableListOf("# Netscape HTTP Cookie File", T("# Very Good Downloader: вход в $name на телефоне", "# Very Good Downloader: $name sign-in on phone"))
            val seen = mutableSetOf<Pair<String, String>>()
            for ((url, domain) in sites) {
                val raw = cm.getCookie(url) ?: continue
                raw.split(";").map { it.trim() }.filter { it.contains('=') }.forEach { kv ->
                    val (k, v) = kv.split('=', limit = 2)
                    if (seen.add(domain to k)) {
                        lines += listOf(domain, "TRUE", "/", "TRUE", expires.toString(), k, v).joinToString("\t")
                    }
                }
            }
            return if (lines.size > 2) lines.joinToString("\n") + "\n" else null
        }

        /** Куки → аккаунт ядра (`accounts/<сервис>.txt`). true — вход есть. */
        fun saveAccount(key: String, text: String): Boolean = try {
            Vgd.core()
            io.github.vivegass.vgd.core.accountSaveNetscape(key, text)
        } catch (e: Throwable) {
            Vgd.addLog(T("Ошибка: вход: ${e.text()}", "Error: Sign-in: ${e.text()}"))
            false
        }
    }
}

package io.github.vivegass.vgd

import android.content.Context
import kotlinx.coroutines.CancellationException
import org.json.JSONObject
import java.io.File
import java.net.URL
import java.net.SocketTimeoutException
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.X509TrustManager
import javax.net.ssl.SSLSession
import java.security.cert.X509Certificate
import kotlinx.coroutines.runInterruptible
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * LAN bridge с пк (W5): телефон спаривается по QR с пк и дальше умеет три вещи —
 * отправить ссылку на скачивание на пк (`/lan/add`), один раз спариться (`/pair`)
 * и забрать куки аккаунтов и секретные настройки пк (`/lan/sync-bundle`).
 *
 * HTTPS с проверкой отпечатка сертификата из QR. Сетевые функции зовутся
 * из фоновой нити; ошибки возвращаются строкой, локальную загрузку не роняют.
 */
object Lan {

    /** AAD конверта sync bundle — байт в байт как `SYNC_AAD` в desktop/src/lan.rs. */
    private const val AAD = "vgd-lan-sync-v1"

    /** `type` в QR с пк. */
    const val QR_TYPE = "vgd-lan-v1"

    /** Настройки пк, которые переселяются на телефон (те же ключи, что в desktop/src/lan.rs). */
    val SYNC_SETTINGS = setOf(
        "deezer_arl",
        "zvuk_token",
        "netease_music_u",
        "slsk_username",
        "slsk_password",
        "slsk_listen_port",
        "torznab_url",
        "torznab_api_key",
        "p2p_socks",
        "music_order",
        "custom_source_priority",
        "vk_search",
        "yandex_acc",
        "ytm_acc",
        "sc_acc",
        "bc_acc",
        // Telegram: только предпочтения источника. Сессия, api_id/hash и БД не синкаются.
        "telegram_channels_enabled",
        "telegram_bot_enabled",
        "telegram_custom_channels",
    )

    /** Файлы в папке данных пк, которые переселяются. */
    val SYNC_FILES = setOf(
        "accounts/youtube.txt",
        "accounts/soundcloud.txt",
        "accounts/bandcamp.txt",
        "yandex_token.json",
        "vk_state.json",
    )

    internal fun verifiedScan(expected: Qr, result: String): Qr? {
        val manual = runCatching { JSONObject(result) }.getOrNull()
        val address = manual?.optString("manual_base").orEmpty()
        val scanned = parseQr(if (address.isEmpty()) result else manual!!.optString("manual_code"))
            ?: return null
        if (scanned != expected) return null
        if (address.isEmpty()) return scanned
        val ip = scanned.ips.firstOrNull { "$it:${scanned.port}" == address } ?: return null
        return scanned.copy(ips = listOf(ip))
    }

    /** QR с пк: адреса, порт, одноразовый код, имя пк. */
    data class Qr(val ips: List<String>, val port: Int, val oneTimeCode: String, val deviceName: String, val pin: String) {
        /** Первый адрес кандидата; подключения всегда выполняются по HTTPS. */
        val baseUrl: String get() = "https://${ips.first()}:$port"
    }

    /**
     * Разбор QR (или введённого вручную текста). `null` — это не QR пары.
     * Два формата: новый URI `vgd://pair?d=<base64url_no_pad_json>` (его кладёт
     * пк в QR — системная камера открывает deep link в это приложение) и старый
     * сырой JSON `{"type":"vgd-lan-v1",…}` (внутренний сканер и старые QR).
     */
    fun parseQr(text: String): Qr? = runCatching {
        val t = text.trim()
        val jsonText = if (t.startsWith("vgd://", ignoreCase = true)) {
            // Схема vgd, host строго pair — прочие vgd:// нас не касаются.
            val rest = t.substring(6)
            if (!isPairHost(rest)) return null
            if (!t.contains("?d=")) return null
            val d = t.substringAfter("?d=").substringBefore("&").substringBefore("#")
                .trim().trimEnd('=')
            if (d.isEmpty()) return null
            val padded = d + "=".repeat((4 - d.length % 4) % 4)
            String(Base64.getUrlDecoder().decode(padded), Charsets.UTF_8)
        } else {
            t
        }
        val v = JSONObject(jsonText)
        if (v.optString("type") != QR_TYPE) return null
        val ips = mutableListOf<String>()
        val a = v.optJSONArray("ips") ?: return null
        for (i in 0 until a.length()) {
            val ip = a.optString(i).trim()
            val octets = ip.split('.')
            if (octets.size == 4 && octets.all { part ->
                    part.length in 1..3 && part.all { it in '0'..'9' } &&
                        part.toInt() in 0..255 && part.toInt().toString() == part
                } && ip !in ips) ips += ip
        }
        if (ips.isEmpty()) return null
        val port = v.optInt("port")
        if (port !in 1..65535) return null
        val code = v.optString("one_time_code").trim()
        if (code.isEmpty()) return null
        val pin = v.optString("pin")
        if (!pin.matches(Regex("[0-9a-f]{64}"))) return null
        Qr(ips, port, code, v.optString("device_name"), pin)
    }.getOrNull()

    /** Host в `vgd://…` — именно `pair` (без учёта регистра), дальше `?`/`/`/конец. */
    private fun isPairHost(rest: String): Boolean {
        if (rest.length < 4 || !rest.regionMatches(0, "pair", 0, 4, ignoreCase = true)) return false
        val c = rest.getOrNull(4)
        return c == null || c == '?' || c == '/' || c == '&'
    }

    /** Настройки телефона: спарен ли с пк (и адрес, и токен). */
    fun paired(o: JSONObject?): Boolean =
        o != null && o.optString("lan_pc_url").startsWith("https://", true) &&
            o.optString("lan_paired_token").isNotBlank() &&
            o.optString("lan_cert_pin").matches(Regex("[0-9a-f]{64}"))

    /** Старые HTTP-адреса непригодны для подключения. */
    fun base(o: JSONObject?): String =
        o?.optString("lan_pc_url").orEmpty().trim()
            .removeSuffix("/")
            .takeIf { it.startsWith("https://", true) }.orEmpty()

    // ---------- HTTP ----------

    private const val attemptTimeoutMs = 3000
    private const val totalTimeoutMs = 15000
    private val deadlines = java.util.concurrent.ScheduledThreadPoolExecutor(1) { task ->
        Thread(task, "vgd-lan-timeout").apply { isDaemon = true }
    }.apply { removeOnCancelPolicy = true }

    private fun http(base: String, path: String, token: String?, body: JSONObject?, pin: String, budgetMs: Int = totalTimeoutMs): Pair<Int, String> {
        if (!pin.matches(Regex("[0-9a-f]{64}"))) throw RuntimeException(T("повторно отсканируйте QR-код", "Rescan the QR code"))
        if (!base.startsWith("https://", true)) throw RuntimeException(T("повторно отсканируйте QR-код", "Rescan the QR code"))
        if (Thread.currentThread().isInterrupted) throw InterruptedException()
        val started = System.nanoTime()
        val conn = URL(base + path).openConnection(java.net.Proxy.NO_PROXY) as HttpsURLConnection
        val timeout = deadlines.schedule({ conn.disconnect() }, budgetMs.toLong(), java.util.concurrent.TimeUnit.MILLISECONDS)
        try {
            conn.instanceFollowRedirects = false
            conn.connectTimeout = minOf(budgetMs, attemptTimeoutMs)
            conn.readTimeout = minOf(budgetMs, attemptTimeoutMs)
            conn.requestMethod = if (body == null) "GET" else "POST"
            val trust = object : X509TrustManager {
                override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
                override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) =
                    throw java.security.cert.CertificateException("client certificates not accepted")
                override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
                    val leaf = chain?.firstOrNull() ?: throw java.security.cert.CertificateException("missing certificate")
                    leaf.checkValidity()
                    val actualPin = MessageDigest.getInstance("SHA-256").digest(leaf.encoded)
                        .joinToString("") { "%02x".format(it) }
                    if (!MessageDigest.isEqual(actualPin.toByteArray(Charsets.US_ASCII), pin.toByteArray(Charsets.US_ASCII))) {
                        throw java.security.cert.CertificateException("certificate pin mismatch")
                    }
                }
            }
            val ssl = SSLContext.getInstance("TLS")
            ssl.init(null, arrayOf(trust), null)
            conn.sslSocketFactory = ssl.socketFactory
            conn.hostnameVerifier = javax.net.ssl.HostnameVerifier { _, session: SSLSession ->
                runCatching {
                    val leaf = session.peerCertificates.first() as X509Certificate
                    leaf.checkValidity()
                    val actualPin = MessageDigest.getInstance("SHA-256").digest(leaf.encoded)
                        .joinToString("") { "%02x".format(it) }
                    MessageDigest.isEqual(actualPin.toByteArray(Charsets.US_ASCII), pin.toByteArray(Charsets.US_ASCII))
                }.getOrDefault(false)
            }
            if (body != null) conn.doOutput = true
            // Configure headers before connecting. HTTPS verifies the pin during the
            // handshake triggered by outputStream/responseCode, before sending HTTP.
            token?.takeIf { it.isNotBlank() }?.let { conn.setRequestProperty("Authorization", "Bearer $it") }
            if (body != null) {
                conn.setRequestProperty("Content-Type", "application/json")
                if (Thread.currentThread().isInterrupted) throw CancellationException()
                conn.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
            }
            val code = conn.responseCode
            val text = (if (code in 200..299) conn.inputStream else conn.errorStream)?.bufferedReader()?.use { it.readText() } ?: ""
            if (Thread.currentThread().isInterrupted) throw InterruptedException()
            if (System.nanoTime() - started > budgetMs * 1_000_000L) throw SocketTimeoutException()
            if (code in 300..399) throw RuntimeException(T("перенаправление запрещено — повторно отсканируйте QR-код", "Redirect refused — rescan the QR code"))
            return code to text
        } finally {
            timeout.cancel(false)
            conn.disconnect()
        }
    }

    /** Короткая причина для журнала: своя у наших ошибок, «не отвечает» у сетевых. */
    private fun clean(e: Throwable): RuntimeException = when {
        e is CancellationException -> throw e
        e is InterruptedException || Thread.currentThread().isInterrupted -> throw CancellationException()
        e is javax.net.ssl.SSLException -> RuntimeException(T("Не удалось проверить сертификат ПК. Повторно отсканируйте QR-код.", "Could not verify the PC certificate. Rescan the QR code."))
        e is RuntimeException && e.message != null -> RuntimeException(e.message!!)
        else -> RuntimeException(T("пк не отвечает", "PC isn't responding"))
    }

    /** Честная подсказка, когда телефон не достучался до ПК (фаервол/сеть/VPN). */
    fun unreachableHint(base: String): String =
        "нет связи с $base: проверьте, что ПК включён и телефон в той же сети, " +
            "и разрешите порт 38517 для vgd-gui.exe в брандмауэре Windows"

    /** Сетевая ошибка пары/синка → подсказка с адресом и портом; прочие — как есть. */
    private fun withHint(base: String, e: Throwable): Throwable =
        if ((e.message ?: "").contains("пк не отвечает")) RuntimeException(unreachableHint(base)) else e

    /** Итог `POST /pair`: долгоживущий токен и имя ПК из ответа. */
    data class PairOutcome(val token: String, val deviceName: String)

    /**
     * Спариться: одноразовый код из QR → долгоживущий paired token.
     * Ошибку возвращает строкой («код просрочен», подсказка про порт 38517…).
     */
    fun pairFull(
        base: String,
        code: String,
        deviceName: String = android.os.Build.MODEL.ifBlank { T("телефон", "Phone") },
        pin: String = "",
        budgetMs: Int = attemptTimeoutMs,
    ): Result<PairOutcome> {
        val b = base.trim().removeSuffix("/")
        if (b.isEmpty()) return Result.failure(IllegalArgumentException(T("нет адреса пк", "Missing PC address")))
        if (!b.startsWith("https://", true)) return Result.failure(IllegalArgumentException(T("повторно отсканируйте QR-код", "Rescan the QR code")))
        val url = b
        return runCatching {
            val (code2, text) = http(
                url,
                "/pair",
                null,
                JSONObject().put("one_time_code", code.trim()).put("device_name", deviceName),
                pin = pin,
                budgetMs = budgetMs,
            )
            if (code2 != 200) throw RuntimeException(if (code2 == 403) T("Код не подошёл: просрочен или уже использован", "Invalid code: Expired or already used") else "пк ответил ошибкой $code2")
            val v = JSONObject(text)
            val token = v.optString("paired_token")
            if (token.isBlank()) throw RuntimeException(T("пк не выдал токен", "PC didn't issue a token"))
            PairOutcome(token, v.optString("device_name"))
        }.fold({ Result.success(it) }, { Result.failure(withHint(b, clean(it))) })
    }

    internal fun selectPc(
        qr: Qr,
        connect: (String, String, Int) -> Result<PairOutcome>,
    ): Pair<String, PairOutcome> {
        val deadline = System.nanoTime() + totalTimeoutMs * 1_000_000L
        var last: Throwable? = null
        for (ip in qr.ips) {
            if (Thread.currentThread().isInterrupted) throw CancellationException()
            val left = (deadline - System.nanoTime()) / 1_000_000L
            if (left <= 0) break
            val candidate = "https://$ip:${qr.port}"
            val result = connect(candidate, qr.pin, minOf(attemptTimeoutMs.toLong(), left).toInt())
            if (Thread.currentThread().isInterrupted) throw CancellationException()
            result.onSuccess { return candidate to it }
            last = result.exceptionOrNull()
            if (last is CancellationException) throw last
        }
        throw last ?: SocketTimeoutException()
    }

    internal fun persistPair(current: JSONObject, winner: String, token: String, pin: String, name: String, save: (String) -> Unit) {
        current.put("lan_pc_url", winner)
        current.put("lan_paired_token", token)
        current.put("lan_cert_pin", pin)
        if (name.isNotBlank()) current.put("lan_device_name", name)
        try {
            save(current.toString())
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            throw IllegalStateException(T("Не удалось сохранить сопряжение.", "Could not save pairing."))
        }
    }

    /** Итог полного цикла пары+синка: имя ПК, его адрес и сколько файлов аккаунтов приехало. */
    data class SyncOutcome(val deviceName: String, val baseUrl: String, val accountFiles: Int)

    /**
     * Полный цикл после QR: `POST /pair` → сохранить адрес/токен/имя ПК →
     * `GET /lan/sync-bundle` → расшифровать и применить всё (настройки и файлы
     * аккаунтов в `files/vgd/`), ядро перечитает настройки. Вызывать из фона.
     * Ошибка после успешного pair (синк не достучался) всё равно оставляет
     * сохранённую пару — повторный синк кнопкой «Забрать аккаунты с пк» дойдёт.
     */
    fun pairAndSync(ctx: Context, qr: Qr, fallbackName: String = ""): Result<SyncOutcome> {
        if (qr.ips.isEmpty() || qr.pin.isBlank() || qr.oneTimeCode.isBlank()) return Result.failure(IllegalArgumentException(T("повторно отсканируйте QR-код", "Rescan the QR code")))
        return try {
            val (winner, paired) = selectPc(qr) { candidate, pin, budget ->
                pairFull(candidate, qr.oneTimeCode, pin = pin, budgetMs = budget)
            }
            val name = paired.deviceName.ifBlank { fallbackName }
            // Пара в настройках — до синка: даже если синк упадёт по сети, телефон спарен.
            val cur = JSONObject(io.github.vivegass.vgd.core.settingsJson())
            persistPair(cur, winner, paired.token, qr.pin, name) {
                io.github.vivegass.vgd.core.saveSettingsJson(it)
            }
            Vgd.coreOrNull()?.reloadSettings()
            if (Thread.currentThread().isInterrupted) throw InterruptedException()
            val payload = syncBundle(winner, paired.token, qr.pin).getOrElse { throw withHint(winner, it) }
            val files = applyBundle(ctx, payload)
            Result.success(SyncOutcome(name.ifBlank { T("ПК", "PC") }, winner, files))
        } catch (e: Exception) {
            Result.failure(clean(e))
        }
    }

    /**
     * «Скачать на пк»: те же ссылки, что ставятся в очередь на телефоне.
     * Возвращает null при успехе, иначе — короткую причину (сеть, 403…).
     */
    internal fun acceptedAdd(text: String): Boolean = runCatching {
        val obj = JSONObject(text)
        obj.opt("ok") == true && (obj.opt("added") as? Int ?: 0) > 0
    }.getOrDefault(false)

    fun addToPc(base: String, token: String, url: String, pin: String): String? {
        val b = base.trim().removeSuffix("/")
        if (b.isEmpty() || token.isBlank() || url.isBlank()) return T("мост не настроен", "PC bridge not set up")
        if (!url.trim().startsWith("https://", true) && !url.trim().startsWith("http://", true))
            return T("На ПК можно отправить только ссылки HTTP и HTTPS.", "Only HTTP and HTTPS links can be sent to the PC.")
        return runCatching {
            val (code, text) = http(b, "/lan/add", token, JSONObject().put("url", url.trim()), pin)
            if (code == 403) T("пк не признал токен — заново отсканируйте QR", "PC rejected the token — scan the QR code again")
            else if (code !in 200..299) T("пк ответил ошибкой $code", "PC returned error $code")
            else if (!acceptedAdd(text)) T("ПК не подтвердил добавление. Проверьте очередь на ПК.", "No confirmation received. Check the PC queue.")
            else null
        }.getOrElse { T("ПК не подтвердил добавление. Проверьте очередь на ПК.", "No confirmation received. Check the PC queue.") }
    }

    /**
     * Забрать куки аккаунтов и секретные настройки пк. Расшифровка проверяет GCM tag —
     * битый конверт или чужой токен не сохраняются. Ошибка — строкой.
     */
    fun syncBundle(base: String, token: String, pin: String = configuredPin()): Result<JSONObject> {
        val b = base.trim().removeSuffix("/")
        if (b.isEmpty() || token.isBlank()) return Result.failure(IllegalStateException(T("мост не настроен", "PC bridge not set up")))
        return runCatching {
            val (code, text) = http(b, "/lan/sync-bundle", token, null, pin)
            if (code == 403) throw RuntimeException(T("пк не признал токен — заново отсканируйте QR", "PC rejected the token — scan the QR code again"))
            if (code !in 200..299) throw RuntimeException(T("пк ответил ошибкой $code", "PC returned error $code"))
            decryptEnvelope(token, text)
        }.fold({ Result.success(it) }, { Result.failure(clean(it)) })
    }

    /** Coroutine callers get cooperative cancellation and an interrupted blocking worker. */
    suspend fun pairAndSyncCancellable(ctx: Context, qr: Qr, fallbackName: String = ""): Result<SyncOutcome> =
        runInterruptible { pairAndSync(ctx, qr, fallbackName) }

    private fun configuredPin(): String = runCatching {
        JSONObject(io.github.vivegass.vgd.core.settingsJson()).optString("lan_cert_pin")
    }.getOrDefault("")

    /** Конверт `{"v":1,"nonce":b64,"ciphertext":b64}` → содержимое (AES-256-GCM, ключ = SHA256(токен)). */
    fun decryptEnvelope(token: String, envelope: String): JSONObject = try {
        val v = JSONObject(envelope)
        if (v.optInt("v") != 1) throw RuntimeException(T("неизвестная версия конверта", "Unknown envelope version"))
        val b64 = Base64.getDecoder()
        val nonce = b64.decode(v.getString("nonce"))
        val ciphertext = b64.decode(v.getString("ciphertext"))
        if (nonce.size != 12) throw RuntimeException(T("повреждённый nonce", "Invalid nonce"))
        val key = MessageDigest.getInstance("SHA-256").digest(token.toByteArray(Charsets.UTF_8))
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
        cipher.updateAAD(AAD.toByteArray(Charsets.UTF_8))
        val plain = cipher.doFinal(ciphertext) // AES/GCM проверяет tag сам: битое не пройдёт
        JSONObject(String(plain, Charsets.UTF_8))
    } catch (e: Exception) {
        throw RuntimeException(T("конверт повреждён или токен чужой: ${e.message ?: e.javaClass.simpleName}", "Envelope is corrupted or the token doesn't match: ${e.message ?: e.javaClass.simpleName}"))
    }

    // ---------- применение bundle ----------

    /**
     * Чистое слияние настроек из bundle в текущие: только whitelist [SYNC_SETTINGS].
     * Отсутствующий в payload ключ сохраняет локальное значение, а всё не из whitelist
     * (язык, lan-токены, сессия Telegram, api_id/hash…) не трогается.
     */
    fun mergeSettings(current: JSONObject, payload: JSONObject): JSONObject {
        val got = payload.optJSONObject("settings") ?: JSONObject()
        val merged = JSONObject(current.toString())
        for (key in SYNC_SETTINGS) if (got.has(key)) merged.put(key, got.get(key))
        return merged
    }

    /**
     * Чистый отбор файлов из bundle: только whitelist [SYNC_FILES] с непустым содержимым.
     * `telegram.session`, её временные варианты, БД/WAL/SHM и прочее не принимаются.
     */
    fun acceptedFiles(payload: JSONObject): Map<String, String> {
        val f = payload.optJSONObject("files") ?: JSONObject()
        val out = LinkedHashMap<String, String>()
        for (name in SYNC_FILES) {
            val text = f.optString(name)
            if (text.isNotEmpty()) out[name] = text
        }
        return out
    }

    /**
     * Сохранить расшифрованный bundle на телефон: whitelisted настройки — в settings.json,
     * файлы аккаунтов — в папку данных ядра. Всё атомарно (tmp + переименование), ничего
     * кроме whitelist не трогается. Возвращает, сколько файлов записано.
     */
    fun applyBundle(ctx: Context, payload: JSONObject): Int {
        val dataDir = File(ctx.filesDir, "vgd")
        var files = 0

        // Файлы аккаунтов: только whitelist, атомарно.
        for ((name, text) in acceptedFiles(payload)) {
            val dst = dataDir.resolve(name.replace('/', File.separatorChar))
            atomicWrite(dst, text.toByteArray(Charsets.UTF_8))
            files++
        }

        // Настройки: вливаем только whitelist в текущий settings.json.
        val got = payload.optJSONObject("settings") ?: JSONObject()
        if (got.length() > 0) {
            val current = JSONObject(io.github.vivegass.vgd.core.settingsJson())
            io.github.vivegass.vgd.core.saveSettingsJson(mergeSettings(current, payload).toString())
        }
        // Ядро перечитает настройки при следующей загрузке.
        Vgd.coreOrNull()?.reloadSettings()
        return files
    }

    /** Записать файл так, чтобы при обрыве не остался недописанный: tmp → rename поверх. */
    private fun atomicWrite(dst: File, bytes: ByteArray) {
        dst.parentFile?.mkdirs()
        val tmp = File(dst.parentFile, dst.name + ".tmp")
        tmp.writeBytes(bytes)
        try {
            Files.move(tmp.toPath(), dst.toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
        } catch (_: java.nio.file.AtomicMoveNotSupportedException) {
            Files.move(tmp.toPath(), dst.toPath(), StandardCopyOption.REPLACE_EXISTING)
        }
    }
}

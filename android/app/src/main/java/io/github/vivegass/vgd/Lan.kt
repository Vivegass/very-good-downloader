package io.github.vivegass.vgd

import android.content.Context
import android.util.Log
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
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
 * Всё чистое HTTP + javax.crypto: без новых библиотек. Сетевые функции зовутся
 * из фоновой нити; ошибки возвращаются строкой, локальную загрузку не роняют.
 */
object Lan {
    private const val TAG = "VgdLan"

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

    /** QR с пк: адреса, порт, одноразовый код, имя пк. */
    data class Qr(val ips: List<String>, val port: Int, val oneTimeCode: String, val deviceName: String) {
        /** Первый рабочий адрес: `http://IP:порт` (порт пк из QR). */
        val baseUrl: String get() = "http://${ips.first()}:$port"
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
            if (ip.isNotEmpty()) ips += ip
        }
        if (ips.isEmpty()) return null
        val port = v.optInt("port")
        if (port !in 1..65535) return null
        val code = v.optString("one_time_code").trim()
        if (code.isEmpty()) return null
        Qr(ips, port, code, v.optString("device_name"))
    }.getOrNull()

    /** Host в `vgd://…` — именно `pair` (без учёта регистра), дальше `?`/`/`/конец. */
    private fun isPairHost(rest: String): Boolean {
        if (rest.length < 4 || !rest.regionMatches(0, "pair", 0, 4, ignoreCase = true)) return false
        val c = rest.getOrNull(4)
        return c == null || c == '?' || c == '/' || c == '&'
    }

    /** Настройки телефона: спарен ли с пк (и адрес, и токен). */
    fun paired(o: JSONObject?): Boolean =
        o != null && o.optString("lan_pc_url").isNotBlank() && o.optString("lan_paired_token").isNotBlank()

    /** Базовый адрес пк из настроек: без хвостового «/», всегда с http://. */
    fun base(o: JSONObject?): String =
        o?.optString("lan_pc_url").orEmpty().trim()
            .removeSuffix("/")
            .let { if (it.isNotEmpty() && !it.startsWith("http://") && !it.startsWith("https://")) "http://$it" else it }

    // ---------- HTTP ----------

    private fun http(base: String, path: String, token: String?, body: JSONObject?, timeoutMs: Int = 5000): Pair<Int, String> {
        val conn = URL(base + path).openConnection() as HttpURLConnection
        conn.connectTimeout = timeoutMs
        conn.readTimeout = timeoutMs
        conn.requestMethod = if (body == null) "GET" else "POST"
        token?.takeIf { it.isNotBlank() }?.let { conn.setRequestProperty("Authorization", "Bearer $it") }
        if (body != null) {
            conn.doOutput = true
            conn.setRequestProperty("Content-Type", "application/json")
            conn.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
        }
        val code = conn.responseCode
        val text = (if (code in 200..299) conn.inputStream else conn.errorStream)?.bufferedReader()?.use { it.readText() } ?: ""
        conn.disconnect()
        return code to text
    }

    /** Короткая причина для журнала: своя у наших ошибок, «не отвечает» у сетевых. */
    private fun clean(e: Throwable): RuntimeException = when {
        e is RuntimeException && e.message != null -> RuntimeException(e.message!!)
        else -> RuntimeException(T("пк не отвечает: ${e.message ?: e.toString()}", "PC isn't responding: ${e.message ?: e.toString()}"))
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
    ): Result<PairOutcome> {
        val b = base.trim().removeSuffix("/")
        if (b.isEmpty()) return Result.failure(IllegalArgumentException(T("нет адреса пк", "Missing PC address")))
        val url = if (b.startsWith("http://") || b.startsWith("https://")) b else "http://$b"
        return runCatching {
            val (code2, text) = http(
                url,
                "/pair",
                null,
                JSONObject().put("one_time_code", code.trim()).put("device_name", deviceName),
                timeoutMs = 8000,
            )
            if (code2 != 200) throw RuntimeException(if (code2 == 403) T("Код не подошёл: просрочен или уже использован", "Invalid code: Expired or already used") else "пк ответил ошибкой $code2")
            val v = JSONObject(text)
            val token = v.optString("paired_token")
            if (token.isBlank()) throw RuntimeException(T("пк не выдал токен", "PC didn't issue a token"))
            PairOutcome(token, v.optString("device_name"))
        }.recoverCatching { throw withHint(b, clean(it)) }
    }

    /** Спариться (совместимый вариант): только токен. */
    fun pair(base: String, code: String, deviceName: String = android.os.Build.MODEL.ifBlank { T("телефон", "Phone") }): Result<String> =
        pairFull(base, code, deviceName).map { it.token }

    /** Итог полного цикла пары+синка: имя ПК, его адрес и сколько файлов аккаунтов приехало. */
    data class SyncOutcome(val deviceName: String, val baseUrl: String, val accountFiles: Int)

    /**
     * Полный цикл после QR: `POST /pair` → сохранить адрес/токен/имя ПК →
     * `GET /lan/sync-bundle` → расшифровать и применить всё (настройки и файлы
     * аккаунтов в `files/vgd/`), ядро перечитает настройки. Вызывать из фона.
     * Ошибка после успешного pair (синк не достучался) всё равно оставляет
     * сохранённую пару — повторный синк кнопкой «Забрать аккаунты с пк» дойдёт.
     */
    fun pairAndSync(ctx: Context, base: String, code: String, fallbackName: String = ""): Result<SyncOutcome> {
        val b = baseUrlOf(base)
        if (b.isEmpty() || code.isBlank()) return Result.failure(IllegalArgumentException(T("нет адреса пк или кода пары", "Missing PC address or pairing code")))
        return runCatching {
            val po = pairFull(b, code).getOrElse { throw withHint(b, it) }
            val name = po.deviceName.ifBlank { fallbackName }
            // Пара в настройках — до синка: даже если синк упадёт по сети, телефон спарен.
            runCatching {
                val cur = JSONObject(io.github.vivegass.vgd.core.settingsJson())
                cur.put("lan_pc_url", b)
                cur.put("lan_paired_token", po.token)
                if (name.isNotBlank()) cur.put("lan_device_name", name)
                io.github.vivegass.vgd.core.saveSettingsJson(cur.toString())
                Vgd.coreOrNull()?.reloadSettings()
            }
            val payload = syncBundle(b, po.token).getOrElse { throw withHint(b, it) }
            val files = applyBundle(ctx, payload)
            SyncOutcome(name.ifBlank { T("ПК", "PC") }, b, files)
        }
    }

    /** Нормализация адреса ПК из QR/ручного ввода к `http://IP:порт`. */
    private fun baseUrlOf(raw: String): String = Lan.base(JSONObject().put("lan_pc_url", raw))

    /**
     * «Скачать на пк»: те же ссылки, что ставятся в очередь на телефоне.
     * Возвращает null при успехе, иначе — короткую причину (сеть, 403…).
     */
    fun addToPc(base: String, token: String, url: String): String? {
        val b = base.trim().removeSuffix("/")
        if (b.isEmpty() || token.isBlank() || url.isBlank()) return T("мост не настроен", "PC bridge not set up")
        return runCatching {
            val (code, _) = http(b, "/lan/add", token, JSONObject().put("url", url.trim()))
            if (code == 403) T("пк не признал токен — заново отсканируйте QR", "PC rejected the token — scan the QR code again")
            else if (code !in 200..299) T("пк ответил ошибкой $code", "PC returned error $code")
            else null
        }.getOrElse { "пк не отвечает: ${it.message ?: it}" }
    }

    /**
     * Забрать куки аккаунтов и секретные настройки пк. Расшифровка проверяет GCM tag —
     * битый конверт или чужой токен не сохраняются. Ошибка — строкой.
     */
    fun syncBundle(base: String, token: String): Result<JSONObject> {
        val b = base.trim().removeSuffix("/")
        if (b.isEmpty() || token.isBlank()) return Result.failure(IllegalStateException(T("мост не настроен", "PC bridge not set up")))
        return runCatching {
            val (code, text) = http(b, "/lan/sync-bundle", token, null, timeoutMs = 15000)
            if (code == 403) throw RuntimeException(T("пк не признал токен — заново отсканируйте QR", "PC rejected the token — scan the QR code again"))
            if (code !in 200..299) throw RuntimeException(T("пк ответил ошибкой $code", "PC returned error $code"))
            decryptEnvelope(token, text)
        }.recoverCatching { throw clean(it) }
    }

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
        val settings = dataDir.resolve("settings.json")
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
            val current = runCatching { JSONObject(io.github.vivegass.vgd.core.settingsJson()) }.getOrElse { JSONObject() }
            atomicWrite(settings, mergeSettings(current, payload).toString().toByteArray(Charsets.UTF_8))
        }
        // Ядро перечитает настройки при следующей загрузке.
        try {
            Vgd.coreOrNull()?.reloadSettings()
        } catch (e: Throwable) {
            Log.w(TAG, "reloadSettings", e)
        }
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

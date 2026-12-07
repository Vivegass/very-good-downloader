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
        "slsk_username",
        "slsk_password",
        "slsk_listen_port",
        "torznab_url",
        "torznab_api_key",
        "p2p_socks",
        "music_order",
        "custom_source_priority",
    )

    /** Файлы в папке данных пк, которые переселяются. */
    val SYNC_FILES = setOf("accounts/youtube.txt", "accounts/soundcloud.txt", "accounts/bandcamp.txt", "yandex_token.json")

    /** QR с пк: адреса, порт, одноразовый код, имя пк. */
    data class Qr(val ips: List<String>, val port: Int, val oneTimeCode: String, val deviceName: String) {
        /** Первый рабочий адрес: `http://IP:порт` (порт пк из QR). */
        val baseUrl: String get() = "http://${ips.first()}:$port"
    }

    /** Разбор QR (или введённого вручную текста). `null` — это не QR пары. */
    fun parseQr(text: String): Qr? = runCatching {
        val v = JSONObject(text)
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
        else -> RuntimeException("пк не отвечает: ${e.message ?: e.toString()}")
    }

    /**
     * Спариться: одноразовый код из QR → долгоживущий paired token.
     * Ошибку возвращает строкой («код просрочен», «пк не отвечает»…).
     */
    fun pair(base: String, code: String, deviceName: String = android.os.Build.MODEL.ifBlank { "телефон" }): Result<String> {
        val b = base.trim().removeSuffix("/")
        if (b.isEmpty()) return Result.failure(IllegalArgumentException("нет адреса пк"))
        return runCatching {
            val (code2, text) = http(
                b,
                "/pair",
                null,
                JSONObject().put("one_time_code", code.trim()).put("device_name", deviceName),
                timeoutMs = 8000,
            )
            if (code2 != 200) throw RuntimeException(if (code2 == 403) "Код не подошёл: просрочен или уже использован" else "пк ответил ошибкой $code2")
            val v = JSONObject(text)
            val token = v.optString("paired_token")
            if (token.isBlank()) throw RuntimeException("пк не выдал токен")
            token
        }.recoverCatching { throw clean(it) }
    }

    /**
     * «Скачать на пк»: те же ссылки, что ставятся в очередь на телефоне.
     * Возвращает null при успехе, иначе — короткую причину (сеть, 403…).
     */
    fun addToPc(base: String, token: String, url: String): String? {
        val b = base.trim().removeSuffix("/")
        if (b.isEmpty() || token.isBlank() || url.isBlank()) return "мост не настроен"
        return runCatching {
            val (code, _) = http(b, "/lan/add", token, JSONObject().put("url", url.trim()))
            if (code == 403) "пк не признал токен — заново отсканируйте QR"
            else if (code !in 200..299) "пк ответил ошибкой $code"
            else null
        }.getOrElse { "пк не отвечает: ${it.message ?: it}" }
    }

    /**
     * Забрать куки аккаунтов и секретные настройки пк. Расшифровка проверяет GCM tag —
     * битый конверт или чужой токен не сохраняются. Ошибка — строкой.
     */
    fun syncBundle(base: String, token: String): Result<JSONObject> {
        val b = base.trim().removeSuffix("/")
        if (b.isEmpty() || token.isBlank()) return Result.failure(IllegalStateException("мост не настроен"))
        return runCatching {
            val (code, text) = http(b, "/lan/sync-bundle", token, null, timeoutMs = 15000)
            if (code == 403) throw RuntimeException("пк не признал токен — заново отсканируйте QR")
            if (code !in 200..299) throw RuntimeException("пк ответил ошибкой $code")
            decryptEnvelope(token, text)
        }.recoverCatching { throw clean(it) }
    }

    /** Конверт `{"v":1,"nonce":b64,"ciphertext":b64}` → содержимое (AES-256-GCM, ключ = SHA256(токен)). */
    fun decryptEnvelope(token: String, envelope: String): JSONObject = try {
        val v = JSONObject(envelope)
        if (v.optInt("v") != 1) throw RuntimeException("неизвестная версия конверта")
        val b64 = Base64.getDecoder()
        val nonce = b64.decode(v.getString("nonce"))
        val ciphertext = b64.decode(v.getString("ciphertext"))
        if (nonce.size != 12) throw RuntimeException("повреждённый nonce")
        val key = MessageDigest.getInstance("SHA-256").digest(token.toByteArray(Charsets.UTF_8))
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
        cipher.updateAAD(AAD.toByteArray(Charsets.UTF_8))
        val plain = cipher.doFinal(ciphertext) // AES/GCM проверяет tag сам: битое не пройдёт
        JSONObject(String(plain, Charsets.UTF_8))
    } catch (e: Exception) {
        throw RuntimeException("конверт повреждён или токен чужой: ${e.message ?: e.javaClass.simpleName}")
    }

    // ---------- применение bundle ----------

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
        val f = payload.optJSONObject("files") ?: JSONObject()
        for (name in SYNC_FILES) {
            val text = f.optString(name)
            if (text.isEmpty()) continue
            val dst = dataDir.resolve(name.replace('/', File.separatorChar))
            atomicWrite(dst, text.toByteArray(Charsets.UTF_8))
            files++
        }

        // Настройки: вливаем только whitelist в текущий settings.json.
        val got = payload.optJSONObject("settings") ?: JSONObject()
        if (got.length() > 0) {
            val current = runCatching { JSONObject(io.github.vivegass.vgd.core.settingsJson()) }.getOrElse { JSONObject() }
            for (key in SYNC_SETTINGS) if (got.has(key)) current.put(key, got.get(key))
            atomicWrite(settings, current.toString().toByteArray(Charsets.UTF_8))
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

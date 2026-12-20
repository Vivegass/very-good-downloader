package io.github.vivegass.vgd

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.security.MessageDigest
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Клиент моста с пк на чистой JVM: разбор QR, адрес пк, расшифровка sync bundle
 * (AES-256-GCM, тот же формат, что шифрует desktop/src/lan.rs).
 */
class LanTest {
    @Test
    fun external_pair_requires_independent_matching_scan() {
        val qr = Lan.parseQr(qrJson().toString())!!
        assertNull(Lan.verifiedScan(qr, ""))
        for (key in listOf("pin", "one_time_code")) {
            assertNull(Lan.verifiedScan(qr, qrJson().put(key, "c".repeat(64)).toString()))
        }
        assertEquals(qr, Lan.verifiedScan(qr, qrJson().toString()))
    }

    @Test
    fun add_requires_positive_integer_acknowledgement() {
        for (body in listOf("", "{}", """{"ok":true,"added":0}""", """{"ok":false,"added":1}""",
            """{"ok":true,"added":"1"}""", """{"ok":true,"added":-1}""")) {
            assertFalse(Lan.acceptedAdd(body))
        }
        assertTrue(Lan.acceptedAdd("""{"ok":true,"added":1}"""))
    }

    private fun qrJson() = JSONObject()
        .put("type", "vgd-lan-v1")
        .put("ips", org.json.JSONArray(listOf("192.168.1.5", "10.0.0.2")))
        .put("port", 38517)
        .put("one_time_code", "a".repeat(64))
        .put("device_name", "ПК-гостинная")
        .put("pin", "b".repeat(64))

    @Test
    fun parses_qr_from_pc() {
        val qr = Lan.parseQr(qrJson().toString())!!
        assertEquals(listOf("192.168.1.5", "10.0.0.2"), qr.ips)
        assertEquals(38517, qr.port)
        assertEquals("a".repeat(64), qr.oneTimeCode)
        assertEquals("ПК-гостинная", qr.deviceName)
        assertEquals("b".repeat(64), qr.pin)
        assertEquals("https://192.168.1.5:38517", qr.baseUrl)
    }

    @Test
    fun parses_uri_from_system_camera() {
        // Новый формат ПК: compact URI vgd://pair?d=<base64url-no-pad JSON>.
        val json = qrJson().toString()
        val d = Base64.getUrlEncoder().withoutPadding().encodeToString(json.toByteArray(Charsets.UTF_8))
        val uri = "vgd://pair?d=$d"
        val qr = Lan.parseQr(uri)!!
        assertEquals(listOf("192.168.1.5", "10.0.0.2"), qr.ips)
        assertEquals(38517, qr.port)
        assertEquals("a".repeat(64), qr.oneTimeCode)
        assertEquals("ПК-гостинная", qr.deviceName)
        assertEquals("https://192.168.1.5:38517", qr.baseUrl)
        // Регистр схемы/host и хвост после d= терпимы; чужой host — нет.
        assertEquals(qr, Lan.parseQr("VGD://PAIR?d=$d&x=1"))
        assertNull(Lan.parseQr("vgd://other?d=$d"))
        assertNull(Lan.parseQr("vgd://pair?d=%%%"))
        assertNull(Lan.parseQr("vgd://pair"))
        // Сырой JSON по-прежнему разбирается (внутренний сканер, старые QR).
        assertEquals(qr, Lan.parseQr(json))
    }

    @Test
    fun sync_whitelist_covers_music_u_flags_and_vk_state() {
        // Контракт синка с ПК: токены, флаги аккаунтов и файлы кук/состояния.
        assertTrue(Lan.SYNC_SETTINGS.containsAll(setOf(
            "music_order", "torznab_url", "torznab_api_key",
            "slsk_username", "slsk_password", "deezer_arl",
            "zvuk_token", "netease_music_u",
            "vk_search", "yandex_acc", "ytm_acc", "sc_acc", "bc_acc",
            "telegram_channels_enabled", "telegram_bot_enabled", "telegram_custom_channels",
        )))
        assertTrue(Lan.SYNC_FILES.containsAll(setOf(
            "accounts/youtube.txt", "accounts/soundcloud.txt", "accounts/bandcamp.txt",
            "yandex_token.json", "vk_state.json",
        )))
    }

    @Test
    fun rejects_foreign_or_broken_qr() {
        assertNull(Lan.parseQr("https://youtube.com/watch?v=x"))
        assertNull(Lan.parseQr(qrJson().put("type", "other-app-v9").toString()))
        assertNull(Lan.parseQr(qrJson().put("ips", org.json.JSONArray()).toString()))
        assertNull(Lan.parseQr(qrJson().put("port", 0).toString()))
        assertNull(Lan.parseQr(qrJson().put("port", 70000).toString()))
        assertNull(Lan.parseQr(qrJson().put("one_time_code", "").toString()))
        assertNull(Lan.parseQr("не json"))
        assertNull(Lan.parseQr(""))
        assertNull(Lan.parseQr(qrJson().put("pin", "A".repeat(64)).toString()))
        assertNull(Lan.parseQr(qrJson().put("pin", "").toString()))
    }

    @Test
    fun lan_qr_requires_lowercase_sha256_pin_and_keeps_all_ipv4_candidates() {
        val qr = Lan.parseQr(qrJson().toString())!!
        assertEquals(listOf("192.168.1.5", "10.0.0.2"), qr.ips)
        assertEquals("b".repeat(64), qr.pin)
        assertTrue(qr.baseUrl.startsWith("https://"))
    }

    @Test
    fun legacy_http_pairing_is_rejected_without_network_access() {
        val result = Lan.pairFull("http://192.168.1.5:38517", "x", "test", pin = "b".repeat(64))
        assertTrue(result.isFailure)
    }

    @Test
    fun lan_pin_is_required_for_requests() {
        val result = Lan.syncBundle("https://192.168.1.5:38517", "token", "")
        assertTrue(result.isFailure)
    }

    @Test
    fun paired_needs_url_and_token() {
        assertFalse(Lan.paired(JSONObject()))
        assertFalse(Lan.paired(JSONObject().put("lan_pc_url", "http://192.168.1.5:38517")))
        assertFalse(
            Lan.paired(
                JSONObject()
                    .put("lan_pc_url", "http://192.168.1.5:38517")
                    .put("lan_paired_token", "t".repeat(64))
            )
        )
        assertTrue(
            Lan.paired(
                JSONObject()
                    .put("lan_pc_url", "https://192.168.1.5:38517")
                    .put("lan_paired_token", "t".repeat(64))
                    .put("lan_cert_pin", "b".repeat(64))
            )
        )
        assertFalse(Lan.paired(null))
    }

    @Test
    fun base_normalizes_address() {
        val o = JSONObject().put("lan_pc_url", "192.168.1.5:38517/")
        assertEquals("", Lan.base(o))
        assertEquals("", Lan.base(JSONObject().put("lan_pc_url", "http://x.y:80")))
        assertEquals("https://192.168.1.5:38517", Lan.base(o.put("lan_pc_url", "https://192.168.1.5:38517/")))
        assertEquals("", Lan.base(JSONObject()))
        assertEquals("", Lan.base(null))
    }

    @Test
    fun select_only_verified_qr_address_in_order() {
        val qr = Lan.parseQr(qrJson().toString())!!
        for (winner in 0..2) {
            val attempts = mutableListOf<String>()
            val result = runCatching {
                Lan.selectPc(qr) { url, pin, timeout ->
                    assertEquals(qr.pin, pin)
                    assertTrue(timeout in 1..3000)
                    attempts.add(url)
                    if (attempts.size == winner + 1) Result.success(Lan.PairOutcome("token", "PC"))
                    else Result.failure(javax.net.ssl.SSLHandshakeException("mismatch"))
                }
            }
            assertEquals(qr.ips.take(winner + 1).map { "https://$it:38517" }, attempts)
            assertEquals(winner < 2, result.isSuccess)
            if (winner < 2) assertEquals(attempts.last(), result.getOrThrow().first)
        }
        var calls = 0
        val cancelled = runCatching {
            Lan.selectPc(qr) { _, _, _ ->
                calls++
                Result.failure(java.util.concurrent.CancellationException())
            }
        }
        assertTrue(cancelled.exceptionOrNull() is java.util.concurrent.CancellationException)
        assertEquals(1, calls)
    }

    @Test
    fun pairing_save_is_required_and_errors_are_sanitized() {
        val qr = Lan.parseQr(qrJson().toString())!!
        Lan.persistPair(JSONObject(), qr.baseUrl, "secret", qr.pin, "test") {
            assertTrue(Lan.paired(JSONObject(it)))
        }
        val error = runCatching {
            Lan.persistPair(JSONObject(), qr.baseUrl, "secret", qr.pin, "test") {
                throw java.io.IOException("secret")
            }
        }.exceptionOrNull()
        assertTrue(error is IllegalStateException)
        assertFalse(error.toString().contains("secret"))
    }

    /** Зашифровать как desktop/src/lan.rs: AES-256-GCM, ключ = SHA256(токен), AAD vgd-lan-sync-v1. */
    private fun seal(token: String, plain: ByteArray): String {
        val key = MessageDigest.getInstance("SHA-256").digest(token.toByteArray(Charsets.UTF_8))
        val nonce = ByteArray(12).also { java.security.SecureRandom().nextBytes(it) }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
        cipher.updateAAD("vgd-lan-sync-v1".toByteArray(Charsets.UTF_8))
        val ct = cipher.doFinal(plain)
        val b64 = Base64.getEncoder()
        return JSONObject()
            .put("v", 1)
            .put("nonce", b64.encodeToString(nonce))
            .put("ciphertext", b64.encodeToString(ct))
            .toString()
    }

    @Test
    fun decrypts_sync_bundle_envelope() {
        val token = "b".repeat(64)
        val payload = JSONObject()
            .put("v", 1)
            .put(
                "settings",
                JSONObject().put("p2p_socks", "127.0.0.1:10808").put("music_order", org.json.JSONArray(listOf("vk")))
            )
            .put("files", JSONObject().put("accounts/youtube.txt", "cookies"))
        val plain = seal(token, payload.toString().toByteArray(Charsets.UTF_8))
        val back = Lan.decryptEnvelope(token, plain)
        assertEquals("127.0.0.1:10808", back.getJSONObject("settings").optString("p2p_socks"))
        assertEquals("cookies", back.getJSONObject("files").optString("accounts/youtube.txt"))
    }

    @Test
    fun telegram_bundle_rejects_session_and_credentials() {
        // Текущие локальные значения: язык, пара, адрес ПК и torznab не должны пострадать.
        val current = JSONObject()
            .put("language", "ru")
            .put("lan_paired_token", "local-pair-token")
            .put("lan_pc_url", "http://192.168.1.5:38517")
            .put("torznab_api_key", "local-torznab")
            .put("telegram_channels_enabled", false)
            .put("telegram_bot_enabled", true)
            .put("telegram_custom_channels", org.json.JSONArray(listOf("@local")))
        // Враждебный bundle: предпочтения + секреты интеграции + чужие локальные поля.
        val payload = JSONObject()
            .put(
                "settings",
                JSONObject()
                    .put("telegram_channels_enabled", true)
                    .put("telegram_custom_channels", org.json.JSONArray(listOf("@remote")))
                    .put("telegram_api_id", 123)
                    .put("telegram_api_hash", "hash-secret")
                    .put("telegram.session", "session-secret")
                    .put("telegram_session", "session-secret")
                    .put("language", "en"),
            )
            .put(
                "files",
                JSONObject()
                    .put("telegram.session", "session-secret")
                    .put("telegram.session.tmp", "session-secret")
                    .put("telegram.db", "db-secret")
                    .put("telegram.db-wal", "db-secret")
                    .put("telegram.db-shm", "db-secret"),
            )

        val merged = Lan.mergeSettings(current, payload)
        // Whitelisted-предпочтения применились.
        assertEquals(true, merged.getBoolean("telegram_channels_enabled"))
        assertEquals("@remote", merged.getJSONArray("telegram_custom_channels").getString(0))
        // Отсутствующее в payload предпочтение сохранило текущее значение.
        assertEquals(true, merged.getBoolean("telegram_bot_enabled"))
        // Локальные значения не затёрты.
        assertEquals("ru", merged.getString("language"))
        assertEquals("local-pair-token", merged.getString("lan_paired_token"))
        assertEquals("http://192.168.1.5:38517", merged.getString("lan_pc_url"))
        assertEquals("local-torznab", merged.getString("torznab_api_key"))
        // Секреты Telegram не приняты ни под каким именем.
        assertFalse(merged.has("telegram_api_id"))
        assertFalse(merged.has("telegram_api_hash"))
        assertFalse(merged.has("telegram.session"))
        assertFalse(merged.has("telegram_session"))
        assertFalse(merged.toString().contains("session-secret"))
        assertFalse(merged.toString().contains("hash-secret"))

        // Файлы: сессия, её temp-варианты и БД/WAL/SHM не проходят whitelist.
        val files = Lan.acceptedFiles(payload)
        assertTrue(files.isEmpty())
        assertFalse(files.keys.any { it.contains("telegram") })
    }

    @Test
    fun rejects_foreign_token_and_tampered_envelope() {
        val payload = """{"v":1,"settings":{},"files":{}}"""
        // Чужой токен: GCM tag не сходится — не расшифровывается, ничего не сохраняется.
        try {
            Lan.decryptEnvelope("c".repeat(64), seal("d".repeat(64), payload.toByteArray()))
            throw AssertionError("чужой токен не должен расшифровываться")
        } catch (_: RuntimeException) {
        }
        // Подменённый байт ciphertext.
        val env = JSONObject(seal("e".repeat(64), payload.toByteArray()))
        val ct = Base64.getDecoder().decode(env.getString("ciphertext"))
        ct[0] = (ct[0].toInt() xor 1).toByte()
        env.put("ciphertext", Base64.getEncoder().encodeToString(ct))
        try {
            Lan.decryptEnvelope("e".repeat(64), env.toString())
            throw AssertionError("подменённый конверт не должен расшифровываться")
        } catch (_: RuntimeException) {
        }
        // Не тот формат: версия и nonce.
        try {
            Lan.decryptEnvelope("e".repeat(64), """{"v":2,"nonce":"","ciphertext":""}""")
            throw AssertionError("чужая версия не должна расшифровываться")
        } catch (_: RuntimeException) {
        }
        try {
            Lan.decryptEnvelope("e".repeat(64), """{"v":1,"nonce":"AAAA","ciphertext":"AAAA"}""")
            throw AssertionError("короткий nonce не должен расшифровываться")
        } catch (_: RuntimeException) {
        }
    }
}

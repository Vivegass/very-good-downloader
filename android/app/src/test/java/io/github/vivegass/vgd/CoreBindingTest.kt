package io.github.vivegass.vgd

import io.github.vivegass.vgd.core.Core
import io.github.vivegass.vgd.core.JobInfo
import io.github.vivegass.vgd.core.JobState
import io.github.vivegass.vgd.core.QueueListener
import io.github.vivegass.vgd.core.ToolPaths
import io.github.vivegass.vgd.core.extractUrl
import io.github.vivegass.vgd.core.init
import io.github.vivegass.vgd.core.saveSettingsJson
import io.github.vivegass.vgd.core.settingsJson
import io.github.vivegass.vgd.core.themeList
import io.github.vivegass.vgd.core.themeSchemeJson
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * Связка Kotlin ↔ Rust через UniFFI на ПК (libvgd собрана под Windows, JNA): те же вызовы, что делает APK.
 * Вместо yt-dlp запускается локальная заглушка на JDK, без сети.
 */
class CoreBindingTest {
    private val tmp = File(System.getProperty("java.io.tmpdir"), "vgd-binding-test-${System.nanoTime()}")

    private fun paths() = ToolPaths(
        dataDir = File(tmp, "data").absolutePath,
        downloadDir = File(tmp, "dl").absolutePath,
        python = File(System.getProperty("java.home"), if (File.separatorChar == '\\') "bin/java.exe" else "bin/java").absolutePath,
        ytdlp = File(tmp, "Fixture.java").absolutePath,
        ffmpeg = File(tmp, "ffmpeg").absolutePath,
        quickjs = "",
        env = mapOf("PYTHONHOME" to tmp.absolutePath),
        minFreeGb = 0.0,
    )

    @Test
    fun everythingThroughUniffi() {
        init(paths())
        // ссылка из текста «Поделиться»
        assertEquals("https://youtu.be/abc", extractUrl("Смотри https://youtu.be/abc"))
        val magnet = "magnet:?xt=urn:btih:0123456789012345678901234567890123456789&dn=Album"
        assertEquals(magnet, extractUrl("Раздача: <$magnet>"))
        assertEquals(magnet, extractUrl(magnet.replace("magnet:", "MagNet:")))
        // первый запуск: настройки телефона, папка по умолчанию — из init
        val s = JSONObject(settingsJson())
        assertEquals("none", s.getString("cookies"))
        assertEquals(File(tmp, "dl").absolutePath, s.getString("out_dir"))
        s.put("max_height", 1080)
        saveSettingsJson(s.toString())
        assertEquals(1080, JSONObject(settingsJson()).getInt("max_height"))
        // темы с ПК
        assertTrue(themeList().any { it.key == "material" })
        assertTrue(JSONObject(themeSchemeJson("material", true)).getString("primary").startsWith("#"))

        // Пока заглушки нет, запуск завершается ошибкой → on_finished(ERROR), on_idle.
        val finished = CountDownLatch(1)
        val idle = CountDownLatch(1)
        var last: JobInfo? = null
        val logs = mutableListOf<String>()
        val listener = object : QueueListener {
            override fun onJobs(jobs: List<JobInfo>) {}
            override fun onLog(line: String) { synchronized(logs) { logs += line } }
            override fun onFinished(job: JobInfo) { last = job; finished.countDown() }
            override fun onIdle(active: Boolean) { if (!active) idle.countDown() }
        }
        val core = Core(listener)
        val id = core.add("https://example.invalid/video", false)
        assertTrue("загрузка не закончилась за 90 с", finished.await(90, TimeUnit.SECONDS))
        assertNotNull(last)
        assertEquals(id, last!!.id)
        assertEquals(JobState.ERROR, last!!.state)
        assertTrue(idle.await(30, TimeUnit.SECONDS))
        assertTrue(!core.active())
        // Следующие попытки должны оставаться активными до pause, даже на быстром ПК.
        // Ограничение ожидания — страховка на случай отказа отмены.
        File(tmp, "Fixture.java").writeText("""
            class Fixture {
                public static void main(String[] args) throws Exception {
                    new java.util.concurrent.CountDownLatch(1).await(30, java.util.concurrent.TimeUnit.SECONDS);
                }
            }
        """.trimIndent())
        core.retry(id)
        core.pause(id)
        core.clearDone()
        assertTrue(core.jobs().size <= 1)

        // параметры ссылки (фрагмент, микс → треки) доходят до ядра
        val id2 = core.addWith("https://example.invalid/clip", """{"from":"1:30","to":"2:45","split_tracks":true}""")
        val j2 = core.jobs().first { it.id == id2 }
        val opts = JSONObject(j2.optsJson)
        assertEquals("1:30", opts.getString("from"))
        assertTrue(opts.getBoolean("split_tracks"))
        core.pause(id2)
        assertTrue(core.jobs().single { it.id == id2 }.state != JobState.ERROR)
        // Новая очередь восстанавливает незаконченный трек из SQLite на паузе.
        Core(listener).use { restored ->
            val saved = restored.jobs().single { it.url == j2.url }
            assertEquals(JobState.PAUSED, saved.state)
            restored.resumeSystem()
            assertEquals(JobState.PAUSED, restored.jobs().single { it.url == j2.url }.state)
            assertEquals("1:30", JSONObject(saved.optsJson).getString("from"))
        }

        // категории раскладки
        val t = io.github.vivegass.vgd.core.topics()
        assertTrue(t.isNotEmpty())
        io.github.vivegass.vgd.core.saveTopics(t.take(1))
        assertEquals(1, io.github.vivegass.vgd.core.topics().size)
        // «Разложить папку»: пустая папка — пустой план
        File(tmp, "dl").mkdirs()
        assertTrue(io.github.vivegass.vgd.core.sortPlan(File(tmp, "dl").absolutePath).isEmpty())
        tmp.deleteRecursively()
    }
}

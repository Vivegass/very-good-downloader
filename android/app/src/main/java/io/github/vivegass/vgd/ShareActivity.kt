package io.github.vivegass.vgd

import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import io.github.vivegass.vgd.core.extractUrl
import io.github.vivegass.vgd.core.settingsJson
import io.github.vivegass.vgd.core.shareSettingsJson
import io.github.vivegass.vgd.ui.Btn
import io.github.vivegass.vgd.ui.KitButton
import io.github.vivegass.vgd.ui.Style
import io.github.vivegass.vgd.ui.VgdTheme
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONObject

/**
 * «Поделиться» → «VGD: скачать» / «VGD: звук» (или ярлык Direct Share «Видео» / «Звук»):
 * прозрачный экран берёт ссылку и сразу закрывается (как фоновая загрузка на пк).
 * Если телефон спарен с пком («Компьютер по сети» в настройках), ссылка уходит на пк
 * (`POST /lan/add`); при потере подтверждения локальную загрузку выбирает пользователь.
 *
 * Музыкальная ссылка (не «VGD: звук») — быстрый выбор пресета: Высокий / Средний / Hi-Res,
 * в один тап — в очередь с `audio_only` и пресетом (выбор сохраняется в settings.json).
 */
class ShareActivity : ComponentActivity() {

    /** один тап — одно действие (повторное нажатие не должно ставить две загрузки) */
    private var handled = false
    class Delivery : ViewModel() {
        var pending: Deferred<String?>? = null
        var music = false

        private val settings = viewModelScope.async(Dispatchers.IO) {
            runCatching {
                Vgd.core()
                JSONObject(shareSettingsJson())
            }
        }

        suspend fun readSettings() = settings.await()

        fun start(url: String, isMusic: Boolean): Deferred<String?> {
            pending?.let { return it }
            music = isMusic
            return viewModelScope.async(Dispatchers.IO) {
                val o = readSettings().getOrElse {
                    return@async T("Ошибка: настройки: ", "Error: settings: ") + it.text()
                }
                if (!Lan.paired(o)) return@async null
                Lan.addToPc(Lan.base(o), o.optString("lan_paired_token"), url, o.optString("lan_cert_pin"))
                    ?: ""
            }.also { pending = it }
        }
    }

    private val delivery by lazy { ViewModelProvider(this)[Delivery::class.java] }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val url = linkFrom(intent)
        // «VGD: звук» (вторая цель) или ярлык Direct Share «Звук» — только звук
        val shortcut = intent?.getStringExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID)
        val audio = shortcut == Shortcuts.AUDIO || componentName.className.endsWith(".ShareAudio")
        if (url == null) {
            Toast.makeText(this, R.string.share_no_link, Toast.LENGTH_SHORT).show()
            finish()
        } else if (savedInstanceState?.getBoolean("handled") == true && delivery.pending == null) {
            finish()
        } else if (audio || delivery.pending != null) {
            sendToPc(url, audio, delivery.music)
        } else if (runCatching { io.github.vivegass.vgd.core.detectMusicInput(url) }.getOrDefault(false)) {
            // Музыкальная ссылка — быстрый выбор пресета (в 1 тап, без открытия программы).
            lifecycleScope.launch {
                val settings = delivery.readSettings().getOrElse {
                    Toast.makeText(this@ShareActivity, T("Ошибка: настройки: ", "Error: settings: ") + it.text(), Toast.LENGTH_LONG).show()
                    finish()
                    return@launch
                }
                if (!isFinishing && !isDestroyed) showMusic(url, settings)
            }
        } else {
            sendToPc(url, false, false)
        }
    }

    private fun showMusic(url: String, settings: JSONObject) {
        val paired = Lan.paired(settings)
        setContent {
            VgdTheme(Style.pref(this), Style.colors(this)) {
                AlertDialog(
                    onDismissRequest = { finish() },
                    title = { Text(T("Скачать музыку", "Download music")) },
                    text = {
                        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            listOf("high" to T("Высокий", "High"), "medium" to T("Средний", "Medium"), "hi_res" to "Hi-Res").forEach { (key, label) ->
                                KitButton(label, { addMusic(url, key, settings) }, modifier = Modifier.fillMaxWidth())
                            }
                            if (paired) {
                                KitButton(T("Отправить на ПК", "To PC"), {
                                    sendToPc(url, true, true)
                                }, kind = Btn.TONAL, modifier = Modifier.fillMaxWidth())
                            }
                        }
                    },
                    confirmButton = { KitButton(T("Отмена", "Cancel"), { finish() }, kind = Btn.TEXT) },
                )
            }
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        outState.putBoolean("handled", handled)
        super.onSaveInstanceState(outState)
    }

    /** Тап по пресету: сохранить выбор (`music_preset`, `main_mode="music"`) и поставить в очередь. */
    private fun addMusic(url: String, key: String, o: JSONObject) {
        if (handled) return
        handled = true
        runCatching {
            o.put("music_preset", key)
            o.put("main_mode", "music")
            io.github.vivegass.vgd.core.saveSettingsJson(o.toString())
            Vgd.coreOrNull()?.reloadSettings()
        }.onFailure { Vgd.addLog(T("Ошибка: настройки: ", "Error: settings: ") + it.text()) }
        Vgd.addWith(this, url, JSONObject().put("audio_only", true).put("music_preset", key).toString())
        Shortcuts.used(this, Shortcuts.AUDIO)
        Toast.makeText(this, R.string.share_added_audio, Toast.LENGTH_SHORT).show()
        finish()
    }

    /** Пк не принял — поставить локально с сохранённым пресетом (тост «пк не отвечает» уже показан). */
    private fun localMusic(url: String) {
        val key = runCatching { JSONObject(settingsJson()).optString("music_preset") }.getOrDefault("").ifEmpty { "high" }
        Vgd.addWith(this, url, JSONObject().put("audio_only", true).put("music_preset", key).toString())
        Shortcuts.used(this, Shortcuts.AUDIO)
        Toast.makeText(this, R.string.share_added_audio, Toast.LENGTH_SHORT).show()
        finish()
    }

    private fun sendToPc(url: String, audio: Boolean, music: Boolean) {
        if (handled) return
        handled = true
        fun local() {
            if (music) return localMusic(url)
            Vgd.add(this, url, audio)
            Shortcuts.used(this, if (audio) Shortcuts.AUDIO else Shortcuts.VIDEO)
            Toast.makeText(this, if (audio) R.string.share_added_audio else R.string.share_added, Toast.LENGTH_SHORT).show()
            finish()
        }
        lifecycleScope.launch {
            val error = delivery.start(url, music).await()
            if (isFinishing || isDestroyed) return@launch
            when (error) {
                null -> local()
                "" -> {
                    Toast.makeText(this@ShareActivity, R.string.lan_sent_to_pc, Toast.LENGTH_SHORT).show()
                    Vgd.addLog(getString(R.string.lan_sent_to_pc))
                    finish()
                }
                else -> {
                    Vgd.addLog(error)
                    android.app.AlertDialog.Builder(this@ShareActivity)
                        .setMessage(error)
                        .setPositiveButton(T("Скачать на телефоне", "Download on phone")) { _, _ -> local() }
                        .setNegativeButton(android.R.string.cancel) { _, _ -> finish() }
                        .setOnCancelListener { finish() }
                        .show()
                }
            }
        }
    }

    companion object {
        /** Ссылка из «Поделиться» (текст), «Открыть с помощью» (адрес) или выделенного текста. */
        fun linkFrom(intent: Intent?): String? {
            intent ?: return null
            val text = when (intent.action) {
                Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)
                Intent.ACTION_PROCESS_TEXT -> intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()
                Intent.ACTION_VIEW -> intent.dataString
                else -> null
            } ?: return null
            return extractUrl(text)
        }
    }
}

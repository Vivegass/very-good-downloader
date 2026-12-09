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
import io.github.vivegass.vgd.core.extractUrl
import io.github.vivegass.vgd.core.settingsJson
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
 * (`POST /lan/add`); пк не отвечает — локальная загрузка не страдает и ставится как обычно.
 *
 * Музыкальная ссылка (не «VGD: звук») — быстрый выбор пресета: Высокий / Средний / Hi-Res,
 * в один тап — в очередь с `audio_only` и пресетом (выбор сохраняется в settings.json).
 */
class ShareActivity : ComponentActivity() {

    /** один тап — одно действие (повторное нажатие не должно ставить две загрузки) */
    private var handled = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val url = linkFrom(intent)
        // «VGD: звук» (вторая цель) или ярлык Direct Share «Звук» — только звук
        val shortcut = intent?.getStringExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID)
        val audio = shortcut == Shortcuts.AUDIO || componentName.className.endsWith(".ShareAudio")
        if (url == null) {
            Toast.makeText(this, R.string.share_no_link, Toast.LENGTH_SHORT).show()
            finish()
        } else if (audio) {
            if (!sendToPc(url, true)) {
                Vgd.add(this, url, true)
                Shortcuts.used(this, Shortcuts.AUDIO)
                Toast.makeText(this, R.string.share_added_audio, Toast.LENGTH_SHORT).show()
            }
            finish()
        } else if (runCatching { io.github.vivegass.vgd.core.detectMusicInput(url) }.getOrDefault(false)) {
            // Музыкальная ссылка — быстрый выбор пресета (в 1 тап, без открытия программы).
            val paired = runCatching { Lan.paired(JSONObject(settingsJson())) }.getOrDefault(false)
            setContent {
                VgdTheme(Style.pref(this), Style.colors(this)) {
                    AlertDialog(
                        onDismissRequest = { finish() },
                        title = { Text(T("Скачать музыку", "Download music")) },
                        text = {
                            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                listOf("high" to T("Высокий", "High"), "medium" to T("Средний", "Medium"), "hi_res" to "Hi-Res").forEach { (key, label) ->
                                    KitButton(label, { addMusic(url, key) }, modifier = Modifier.fillMaxWidth())
                                }
                                if (paired) {
                                    KitButton(T("Отправить на ПК", "To PC"), {
                                        if (handled) return@KitButton
                                        handled = true
                                        if (!sendToPc(url, true)) localMusic(url) else finish()
                                    }, kind = Btn.TONAL, modifier = Modifier.fillMaxWidth())
                                }
                            }
                        },
                        confirmButton = { KitButton(T("Отмена", "Cancel"), { finish() }, kind = Btn.TEXT) },
                    )
                }
            }
        } else {
            if (!sendToPc(url, false)) {
                Vgd.add(this, url, false)
                Shortcuts.used(this, Shortcuts.VIDEO)
                Toast.makeText(this, R.string.share_added, Toast.LENGTH_SHORT).show()
            }
            finish()
        }
    }

    /** Тап по пресету: сохранить выбор (`music_preset`, `main_mode="music"`) и поставить в очередь. */
    private fun addMusic(url: String, key: String) {
        if (handled) return
        handled = true
        runCatching {
            val o = JSONObject(settingsJson())
            o.put("music_preset", key)
            o.put("main_mode", "music")
            io.github.vivegass.vgd.core.saveSettingsJson(o.toString())
            Vgd.coreOrNull()?.reloadSettings()
        }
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

    /**
     * Спарен ли телефон с пком — и если да, отправить ссылку туда (синхронно, короткий таймаут).
     * true — пк принял (локальная очередь не нужна); false — качаем на телефоне как раньше.
     */
    private fun sendToPc(url: String, audio: Boolean): Boolean {
        val o = runCatching { JSONObject(settingsJson()) }.getOrNull() ?: return false
        if (!Lan.paired(o)) return false
        val base = Lan.base(o)
        val err = Lan.addToPc(base, o.optString("lan_paired_token"), url)
        if (err == null) {
            Toast.makeText(this, R.string.lan_sent_to_pc, Toast.LENGTH_SHORT).show()
            Vgd.addLog(T("Мост с пк: ссылка отправлена на $base", "PC bridge: Link sent to $base"))
            return true
        }
        // Пк недоступен — локальная загрузка не должна страдать.
        Toast.makeText(this, R.string.lan_pc_unreachable, Toast.LENGTH_LONG).show()
        Vgd.addLog(T("Мост с пк: $err — скачаю на телефоне", "PC bridge: $err — downloading on this phone"))
        return false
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

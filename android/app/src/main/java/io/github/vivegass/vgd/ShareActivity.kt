package io.github.vivegass.vgd

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.core.content.pm.ShortcutManagerCompat
import io.github.vivegass.vgd.core.extractUrl
import io.github.vivegass.vgd.core.settingsJson
import org.json.JSONObject

/**
 * «Поделиться» → «VGD: скачать» / «VGD: звук» (или ярлык Direct Share «Видео» / «Звук»):
 * прозрачный экран берёт ссылку и сразу закрывается (как фоновая загрузка на пк).
 * Если телефон спарен с пком («Компьютер по сети» в настройках), ссылка уходит на пк
 * (`POST /lan/add`); пк не отвечает — локальная загрузка не страдает и ставится как обычно.
 */
class ShareActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val url = linkFrom(intent)
        // «VGD: звук» (вторая цель) или ярлык Direct Share «Звук» — только звук
        val shortcut = intent?.getStringExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID)
        val audio = shortcut == Shortcuts.AUDIO || componentName.className.endsWith(".ShareAudio")
        if (url == null) {
            Toast.makeText(this, R.string.share_no_link, Toast.LENGTH_SHORT).show()
        } else if (!sendToPc(url, audio)) {
            Vgd.add(this, url, audio)
            Shortcuts.used(this, if (audio) Shortcuts.AUDIO else Shortcuts.VIDEO)
            Toast.makeText(this, if (audio) R.string.share_added_audio else R.string.share_added, Toast.LENGTH_SHORT).show()
        }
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
            Vgd.addLog("Мост с пк: ссылка отправлена на $base")
            return true
        }
        // Пк недоступен — локальная загрузка не должна страдать.
        Toast.makeText(this, R.string.lan_pc_unreachable, Toast.LENGTH_LONG).show()
        Vgd.addLog("Мост с пк: $err — скачаю на телефоне")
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

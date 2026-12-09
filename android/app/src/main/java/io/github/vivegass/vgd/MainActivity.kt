package io.github.vivegass.vgd

import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.vivegass.vgd.ui.App
import io.github.vivegass.vgd.ui.Palette
import io.github.vivegass.vgd.ui.Style
import io.github.vivegass.vgd.ui.VgdTheme

class MainActivity : ComponentActivity() {
    override fun onResume() {
        super.onResume()
        // вернулись из «Установки неизвестных приложений» — поставить обновление
        Updater.resumeInstall(this)
    }

    private var style by mutableStateOf(Style.AUTO)
    private var colors by mutableStateOf(Palette.AUTO)

    /** Последний обработанный deep link пары: singleTask присылает тот же intent повторно. */
    private var handledPairUri: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        style = Style.pref(this)
        colors = Style.colors(this)
        setContent {
            VgdTheme(style, colors) {
                App(
                    style = style,
                    colors = colors,
                    onStyle = { Style.setPref(this, it); style = it },
                    onColors = { Style.setColors(this, it); colors = it },
                )
            }
        }
        handlePairIntent(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handlePairIntent(intent)
    }

    /**
     * Системная камера просканировала QR ПК: `vgd://pair?d=…`.
     * Запускаем полный цикл (pair → sync-bundle → применить) в фоне;
     * экран настроек перечитает ядро по тику [Vgd.bumpSettingsTick].
     */
    private fun handlePairIntent(intent: Intent?) {
        val uri = intent?.data ?: return
        if (!uri.scheme.equals("vgd", ignoreCase = true) || !uri.host.equals("pair", ignoreCase = true)) return
        val text = uri.toString()
        if (text == handledPairUri) return
        handledPairUri = text
        val qr = Lan.parseQr(text) ?: return
        Thread {
            runCatching { Vgd.core() }
            Lan.pairAndSync(applicationContext, qr.baseUrl, qr.oneTimeCode, qr.deviceName)
                .onSuccess { out ->
                    val msg = T("Подключено к ${out.deviceName} · синхронизировано аккаунтов: ${out.accountFiles}", "Connected to ${out.deviceName} · accounts synced: ${out.accountFiles}")
                    Vgd.addLog(T("Мост с пк: $msg", "PC bridge: $msg"))
                    Vgd.bumpSettingsTick()
                    runOnUiThread { Toast.makeText(this, msg, Toast.LENGTH_LONG).show() }
                }
                .onFailure { e ->
                    val msg = e.text()
                    Vgd.addLog(T("Ошибка: мост с пк: $msg", "Error: PC bridge: $msg"))
                    Vgd.bumpSettingsTick()
                    runOnUiThread { Toast.makeText(this, msg, Toast.LENGTH_LONG).show() }
                }
        }.start()
    }
}

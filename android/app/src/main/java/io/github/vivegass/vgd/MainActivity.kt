package io.github.vivegass.vgd

import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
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
    private var pendingPair: Lan.Qr? = null
    private val verifyPc = registerForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.StartActivityForResult()
    ) { result ->
        val expected = pendingPair ?: return@registerForActivityResult
        pendingPair = null
        if (result.resultCode != RESULT_OK) return@registerForActivityResult
        val scanned = result.data?.getStringExtra(ScanActivity.RESULT_QR).orEmpty()
        val verified = Lan.verifiedScan(expected, scanned)
        if (verified == null) {
            Toast.makeText(this, T("QR-код не совпадает. Сопряжение отменено.", "QR code mismatch. Pairing cancelled."), Toast.LENGTH_LONG).show()
        } else pairVerified(verified)
    }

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
        intent.data = null
        if (text == handledPairUri || pendingPair != null) return
        handledPairUri = text
        val qr = Lan.parseQr(text) ?: run {
            Toast.makeText(this, T("Обновите приложение на ПК и отсканируйте новый QR-код.", "Update the desktop app and scan a new QR code."), Toast.LENGTH_LONG).show()
            return
        }
        pendingPair = qr
        android.app.AlertDialog.Builder(this)
            .setTitle(T("Подключить ПК?", "Connect a PC?"))
            .setMessage(T(
                "Сопряжение заменит текущий ПК и импортирует настройки и аккаунты. Для подтверждения отсканируйте QR-код с экрана своего ПК.",
                "Pairing will replace your current PC and import settings and accounts. To confirm, scan the QR code on your own PC."
            ))
            .setNegativeButton(android.R.string.cancel) { _, _ -> pendingPair = null }
            .setOnCancelListener { pendingPair = null }
            .setPositiveButton(T("Сверить QR-код", "Verify QR code")) { _, _ ->
                verifyPc.launch(Intent(this, ScanActivity::class.java))
            }
            .show()
    }

    private fun pairVerified(qr: Lan.Qr) {
        lifecycleScope.launch(Dispatchers.IO) {
            Vgd.core()
            Lan.pairAndSyncCancellable(applicationContext, qr, qr.deviceName)
                .onSuccess { out ->
                    val msg = T("Подключено к ${out.deviceName} · синхронизировано аккаунтов: ${out.accountFiles}", "Connected to ${out.deviceName} · accounts synced: ${out.accountFiles}")
                    Vgd.addLog(T("Мост с пк: $msg", "PC bridge: $msg"))
                    Vgd.bumpSettingsTick()
                    runOnUiThread { Toast.makeText(this@MainActivity, msg, Toast.LENGTH_LONG).show() }
                }
                .onFailure { e ->
                    val msg = e.text()
                    Vgd.addLog(T("Ошибка: мост с пк: $msg", "Error: PC bridge: $msg"))
                    Vgd.bumpSettingsTick()
                    runOnUiThread { Toast.makeText(this@MainActivity, msg, Toast.LENGTH_LONG).show() }
                }
        }
    }
}

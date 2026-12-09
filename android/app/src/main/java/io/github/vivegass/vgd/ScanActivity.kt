package io.github.vivegass.vgd

import android.Manifest
import android.annotation.SuppressLint
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import android.text.InputType
import android.view.Gravity
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.annotation.OptIn
import androidx.camera.core.CameraSelector
import androidx.camera.core.ExperimentalGetImage
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * Камера сканирует QR с пк (настройки пк → «мост с телефоном»). Находка — обратно в
 * настройки (`RESULT_QR`): там проходит спаривание. Без камеры или без разрешения —
 * ввод адреса и кода руками (второй сценарий, не вместо камеры).
 */
class ScanActivity : ComponentActivity() {

    private var found = false
    private val analysisExecutor = Executors.newSingleThreadExecutor()
    private lateinit var cameraPermission: androidx.activity.result.ActivityResultLauncher<String>

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        cameraPermission = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) { granted ->
            if (granted) startCamera() else {
                Toast.makeText(this, T("Без камеры — введите адрес и код вручную", "No camera — enter the address and code manually"), Toast.LENGTH_LONG).show()
                manualDialog()
            }
        }
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            startCamera()
        } else {
            cameraPermission.launch(Manifest.permission.CAMERA)
        }
    }

    @SuppressLint("MissingPermission")
    private fun startCamera() {
        val previewView = PreviewView(this)
        val hint = TextView(this).apply {
            text = T("Наведите камеру на QR-код на пк\\n(настройки пк → «мост с телефоном»)", "Point your camera at the QR code on your PC\\n(PC settings → «phone bridge»)")
            setGravity(Gravity.CENTER)
            setPadding(0, 48, 0, 24)
        }
        val manual = Button(this).apply {
            text = T("Ввести вручную", "Enter manually")
            setOnClickListener { manualDialog() }
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            addView(previewView, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f))
            addView(hint)
            addView(manual, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply { setMargins(0, 0, 0, 48) })
        }
        setContentView(root)

        val future = ProcessCameraProvider.getInstance(this)
        future.addListener({
            runCatching {
                val provider = future.get()
                val preview = Preview.Builder().build().also { it.setSurfaceProvider(previewView.surfaceProvider) }
                val analysis = ImageAnalysis.Builder()
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                analysis.setAnalyzer(analysisExecutor, ::analyze)
                provider.unbindAll()
                provider.bindToLifecycle(this, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
            }.onFailure { e ->
                Vgd.addLog(T("Ошибка: камера: ${e.message ?: e}", "Error: Camera: ${e.message ?: e}"))
                manualDialog() // камера не открылась — код руками всё равно работает
            }
        }, ContextCompat.getMainExecutor(this))
    }

    /** Кадр → MLKit barcode: первый QR — наружу (один раз, дальше камера не нужна). */
    @OptIn(ExperimentalGetImage::class)
    private fun analyze(image: ImageProxy) {
        val media = image.image
        if (media == null) {
            image.close()
            return
        }
        val input = com.google.mlkit.vision.common.InputImage.fromMediaImage(media, image.imageInfo.rotationDegrees)
        com.google.mlkit.vision.barcode.BarcodeScanning.getClient()
            .process(input)
            .addOnSuccessListener { codes ->
                for (c in codes) {
                    val text = c.rawValue ?: continue
                    if (Lan.parseQr(text) != null) {
                        found(text)
                        break
                    }
                }
            }
            .addOnCompleteListener { image.close() }
    }

    /** Не отсюда? Адрес и код руками — тот же результат, что у QR. */
    private fun manualDialog() {
        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(48, 24, 48, 0)
        }
        val address = EditText(this).apply { hint = T("адрес пк: 192.168.1.5:38517", "PC address: 192.168.1.5:38517"); inputType = InputType.TYPE_CLASS_TEXT }
        val code = EditText(this).apply { hint = T("одноразовый код с пк", "One-time PC code"); inputType = InputType.TYPE_CLASS_TEXT }
        box.addView(address)
        box.addView(code)
        android.app.AlertDialog.Builder(this)
            .setTitle(T("Мост с пк", "PC bridge"))
            .setView(box)
            .setPositiveButton(T("Готово", "Done")) { _, _ ->
                val base = address.text.toString().trim()
                val c = code.text.toString().trim()
                if (base.isNotEmpty() && c.isNotEmpty()) {
                    found(JSONObject().put("manual_base", base).put("manual_code", c).toString())
                } else {
                    Toast.makeText(this, T("Нужны и адрес, и код", "Enter the address, then the code"), Toast.LENGTH_SHORT).show()
                }
            }
            .setNegativeButton(T("Отмена", "Cancel"), null)
            .show()
    }

    private fun found(text: String) {
        if (found) return
        found = true
        lifecycleScope.launch(Dispatchers.Main) {
            setResult(RESULT_OK, Intent().putExtra(RESULT_QR, text))
            finish()
        }
    }

    override fun onDestroy() {
        analysisExecutor.shutdown()
        super.onDestroy()
    }

    companion object {
        /** Строка, отсканированная с QR (или manual_base/manual_code из ручного ввода). */
        const val RESULT_QR = "vgd_qr"
    }
}

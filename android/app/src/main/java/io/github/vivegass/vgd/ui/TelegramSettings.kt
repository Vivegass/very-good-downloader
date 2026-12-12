@file:OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)

package io.github.vivegass.vgd.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import io.github.vivegass.vgd.T
import io.github.vivegass.vgd.Vgd
import io.github.vivegass.vgd.tg
import io.github.vivegass.vgd.core.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

@Composable
fun TelegramSettingsSheet(onDismiss: () -> Unit, onSaved: (JSONObject) -> Unit = {}) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    fun text(key: String) = tg(context, "telegram_$key")
    var settings by remember { mutableStateOf<JSONObject?>(null) }
    var channels by remember { mutableStateOf(true) }
    var bot by remember { mutableStateOf(false) }
    var channelList by remember { mutableStateOf("") }
    var apiId by remember { mutableStateOf("") }
    var apiHash by remember { mutableStateOf("") }
    var phone by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var stage by remember { mutableStateOf(0) }
    var status by remember { mutableStateOf<TelegramAccountStatus?>(null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var result by remember { mutableStateOf<String?>(null) }

    fun errorText(e: Throwable): String = text(when (e) {
        is TelegramBridgeException.Configuration -> "error_configuration"
        is TelegramBridgeException.NotAuthorized -> "error_not_authorized"
        is TelegramBridgeException.NoPendingLogin -> "error_no_pending_login"
        is TelegramBridgeException.InvalidCode -> "error_invalid_code"
        is TelegramBridgeException.InvalidPassword -> "error_invalid_password"
        is TelegramBridgeException.Cancelled -> "error_cancelled"
        is TelegramBridgeException.Timeout -> "error_timeout"
        is TelegramBridgeException.Network -> "error_network"
        is TelegramBridgeException.Storage -> "error_storage"
        is TelegramBridgeException.Unavailable -> "error_unavailable"
        else -> "error"
    })
    fun runWork(work: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        result = null
        scope.launch {
            try { work() }
            catch (e: CancellationException) { throw e }
            catch (e: Exception) { error = errorText(e) }
            finally { busy = false }
        }
    }
    fun refresh() { runWork { status = withContext(Dispatchers.IO) { telegramAccountStatus() } } }
    LaunchedEffect(Unit) {
        runWork {
            val pair = withContext(Dispatchers.IO) {
                JSONObject(settingsJson()) to runCatching { telegramAccountStatus() }.getOrNull()
            }
            val o = pair.first
            settings = o
            status = pair.second
            channels = o.optBoolean("telegram_channels_enabled", true)
            bot = o.optBoolean("telegram_bot_enabled", false)
            val arr = o.optJSONArray("telegram_custom_channels")
            channelList = (0 until (arr?.length() ?: 0)).joinToString("\n") { arr!!.optString(it) }
            apiId = if (o.isNull("telegram_api_id")) "" else o.optString("telegram_api_id", "")
            apiHash = o.optString("telegram_api_hash", "")
        }
    }
    fun open(primary: String, fallback: String = primary) {
        try { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(primary))) }
        catch (_: Exception) {
            try { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(fallback))) }
            catch (_: Exception) { error = text("error_unavailable") }
        }
    }
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 32.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(text("settings_title"), style = MaterialTheme.typography.titleLarge)
            Text(text("lan_note"), style = MaterialTheme.typography.bodyMedium)
            Text(if (status?.authorized == true) listOfNotNull(text("status_signed_in"), status?.accountName).joinToString(" · ") else text("status_signed_out"))
            if (busy) {
                LinearProgressIndicator(Modifier.fillMaxWidth())
                Text(text("loading"))
            }
            error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            result?.let { Text(it) }
            if (settings != null) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(text("channels_enabled"), Modifier.weight(1f))
                    Switch(channels, onCheckedChange = { channels = it }, enabled = !busy)
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(text("bot_enabled"), Modifier.weight(1f))
                    Switch(bot, onCheckedChange = { bot = it }, enabled = !busy)
                }
                OutlinedTextField(channelList, { channelList = it }, label = { Text(text("channels_input")) }, modifier = Modifier.fillMaxWidth(), enabled = !busy)
                Text(T("По одному каналу на строку.", "One channel per line."), style = MaterialTheme.typography.bodySmall)
                OutlinedTextField(apiId, { apiId = it }, label = { Text(text("api_id")) }, modifier = Modifier.fillMaxWidth(), singleLine = true, enabled = !busy)
                OutlinedTextField(apiHash, { apiHash = it }, label = { Text(text("api_hash")) }, modifier = Modifier.fillMaxWidth(), singleLine = true, visualTransformation = PasswordVisualTransformation(), enabled = !busy)
                Text(T("При отсутствии встроенных ключей получите свои на my.telegram.org и сохраните их перед входом.", "If built-in credentials are unavailable, get your own at my.telegram.org and save them before signing in."), style = MaterialTheme.typography.bodySmall)
                Button(enabled = !busy, onClick = {
                    val id = apiId.trim()
                    if (id.isNotEmpty() && (id.toIntOrNull() == null || id.toIntOrNull()!! <= 0)) {
                        error = text("error_configuration")
                    } else runWork {
                        val saved = withContext(Dispatchers.IO) {
                            val o = JSONObject(settingsJson())
                            o.put("telegram_channels_enabled", channels)
                            o.put("telegram_bot_enabled", bot)
                            o.put("telegram_custom_channels", JSONArray(channelList.lines().map { it.trim() }.filter { it.isNotEmpty() }))
                            o.put("telegram_api_id", id.toIntOrNull() ?: JSONObject.NULL)
                            o.put("telegram_api_hash", apiHash.trim())
                            saveSettingsJson(o.toString())
                            Vgd.coreOrNull()?.reloadSettings()
                            o
                        }
                        settings = saved
                        onSaved(saved)
                        result = T("Настройки сохранены", "Settings saved")
                    }
                }) { Text(T("Сохранить настройки", "Save settings")) }
            }
            HorizontalDivider()
            if (status?.authorized != true) {
                when (stage) {
                    0 -> {
                        OutlinedTextField(phone, { phone = it }, label = { Text(text("phone")) }, modifier = Modifier.fillMaxWidth(), singleLine = true, enabled = !busy)
                        Button(enabled = !busy && phone.isNotBlank(), onClick = { runWork {
                            withContext(Dispatchers.IO) { telegramRequestPhoneCode(phone.trim()) }
                            stage = 1
                        } }) { Text(text("login_request_code")) }
                    }
                    1 -> {
                        OutlinedTextField(code, { code = it }, label = { Text(text("code")) }, modifier = Modifier.fillMaxWidth(), singleLine = true, enabled = !busy)
                        Button(enabled = !busy && code.isNotBlank(), onClick = { runWork {
                            val state = withContext(Dispatchers.IO) { telegramSubmitCode(code.trim()) }
                            code = ""
                            stage = if (state == TelegramAuthState.PASSWORD_REQUIRED) 2 else if (state == TelegramAuthState.SIGNED_IN) 0 else 1
                            if (state == TelegramAuthState.SIGNED_IN) status = withContext(Dispatchers.IO) { telegramAccountStatus() }
                        } }) { Text(text("login_submit_code")) }
                    }
                    else -> {
                        OutlinedTextField(password, { password = it }, label = { Text(text("password")) }, modifier = Modifier.fillMaxWidth(), singleLine = true, visualTransformation = PasswordVisualTransformation(), enabled = !busy)
                        Button(enabled = !busy && password.isNotEmpty(), onClick = { runWork {
                            val state = withContext(Dispatchers.IO) { telegramSubmitPassword(password) }
                            password = ""
                            if (state == TelegramAuthState.SIGNED_IN) {
                                stage = 0
                                status = withContext(Dispatchers.IO) { telegramAccountStatus() }
                            }
                        } }) { Text(text("login_submit_password")) }
                    }
                }
                if (busy || stage != 0) TextButton(onClick = {
                    scope.launch {
                        try { withContext(Dispatchers.IO) { telegramCancelQr() }; stage = 0; code = ""; password = "" }
                        catch (e: Exception) { error = errorText(e) }
                    }
                }) { Text(text("cancel")) }
            } else {
                TextButton(enabled = !busy, onClick = { runWork {
                    withContext(Dispatchers.IO) { telegramLogout() }
                    status = null
                    stage = 0
                } }) { Text(text("logout")) }
            }
            TextButton(enabled = !busy, onClick = { refresh() }) { Text(T("Обновить статус", "Refresh status")) }
            HorizontalDivider()
            TextButton(onClick = { open("https://t.me/+znafqvGCHmMyM2Vi") }) { Text(text("archive_invite")) }
            TextButton(enabled = !busy && status?.authorized == true, onClick = { runWork {
                result = if (withContext(Dispatchers.IO) { telegramCheckPrivateArchive() }) text("archive_joined") else text("archive_not_found")
            } }) { Text(text("archive_check")) }
            TextButton(onClick = { open("tg://resolve?domain=deezload2bot", "https://t.me/deezload2bot") }) { Text(text("bot_open")) }
            TextButton(enabled = !busy && status?.authorized == true, onClick = { runWork {
                result = when (withContext(Dispatchers.IO) { telegramConfigureBotFlac(false) }) {
                    TelegramBotFlacSetup.CONFIGURED, TelegramBotFlacSetup.ALREADY_CONFIGURED -> T("FLAC подтверждён", "FLAC confirmed")
                    TelegramBotFlacSetup.NEEDS_START -> T("Откройте бота и нажмите Start, затем проверьте снова.", "Open the bot and press Start, then check again.")
                    TelegramBotFlacSetup.USER_ACTION_REQUIRED -> T("Завершите настройку в боте и проверьте снова.", "Complete setup in the bot and check again.")
                    TelegramBotFlacSetup.UNCONFIRMED -> T("FLAC не подтверждён. Проверьте настройки бота.", "FLAC is not confirmed. Check the bot settings.")
                }
            } }) { Text(text("bot_check_flac")) }
        }
    }
}

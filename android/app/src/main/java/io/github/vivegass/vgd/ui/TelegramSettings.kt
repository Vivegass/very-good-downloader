@file:OptIn(
    androidx.compose.material3.ExperimentalMaterial3Api::class,
    androidx.compose.foundation.layout.ExperimentalLayoutApi::class,
)

package io.github.vivegass.vgd.ui

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import io.github.vivegass.vgd.Vgd
import io.github.vivegass.vgd.core.*
import io.github.vivegass.vgd.tg
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

private enum class LoginStep { Idle, App, Phone, Code, Password }

private fun openTelegramLogin(context: Context, url: String): Boolean {
    val uri = Uri.parse(url)
    if (uri.scheme != "tg" || uri.host != "login" || uri.getQueryParameter("token").isNullOrEmpty()) return false
    // Login tokens must not go through a generic intent chooser or browser.
    for (client in listOf("org.telegram.messenger", "org.telegram.messenger.web")) {
        try {
            context.startActivity(Intent(Intent.ACTION_VIEW, uri).setPackage(client))
            return true
        } catch (_: ActivityNotFoundException) {
            // Try the other official distribution.
        } catch (_: SecurityException) {
            // A disabled or restricted client cannot receive the token.
        }
    }
    return false
}

@Composable
fun TelegramSettingsSheet(onDismiss: () -> Unit, onSaved: (JSONObject) -> Unit = {}) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    fun text(key: String) = tg(context, "telegram_$key")
    var loaded by remember { mutableStateOf(false) }
    var channels by remember { mutableStateOf(true) }
    var bot by remember { mutableStateOf(false) }
    var channelList by remember { mutableStateOf("") }
    var savedChannels by remember { mutableStateOf("") }
    var apiId by remember { mutableStateOf("") }
    var apiHash by remember { mutableStateOf("") }
    var showCredentials by remember { mutableStateOf(false) }
    var phone by remember { mutableStateOf("") }
    var verification by remember { mutableStateOf("") }
    var step by remember { mutableStateOf(LoginStep.Idle) }
    var localSession by remember { mutableStateOf(false) }
    var loggedOutHere by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf<TelegramAccountStatus?>(null) }
    var archiveConnected by remember { mutableStateOf(false) }
    var botConfigured by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var workJob by remember { mutableStateOf<Job?>(null) }
    var cancelling by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var botNote by remember { mutableStateOf<String?>(null) }

    fun errorText(e: Exception): String = if (e is TelegramBridgeException.Deferred) {
        if (e.seconds == 0u) text("error_unknown_wait")
        else text("error_wait").replace("{seconds}", e.seconds.toString())
    } else text(when (e) {
        is TelegramBridgeException.ReviewRequired -> "error_review_required"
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
        if (busy || cancelling) return
        busy = true
        loggedOutHere = false
        error = null
        workJob = scope.launch {
            try {
                work()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = errorText(e)
            } finally {
                busy = false
            }
        }
    }

    fun applyStatus(value: TelegramAccountStatus?) {
        status = value
        archiveConnected = value?.archiveConnected == true
        botConfigured = value?.botFlacConfigured == true
        botNote = null
    }

    suspend fun refreshStatus() = applyStatus(withContext(Dispatchers.IO) { telegramAccountStatus() })

    suspend fun save(change: (JSONObject) -> Unit) {
        val saved = withContext(Dispatchers.IO) {
            val current = JSONObject(settingsJson())
            change(current)
            saveSettingsJson(current.toString())
            Vgd.coreOrNull()?.reloadSettings()
            current
        }
        onSaved(saved)
    }

    fun stopLogin(dismiss: Boolean = false, nextStep: LoginStep = LoginStep.Idle) {
        if (cancelling) return
        cancelling = true
        val activeJob = workJob
        activeJob?.cancel()
        scope.launch {
            try {
                withContext(Dispatchers.IO) { telegramCancelQr() }
                activeJob?.join()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                error = errorText(e)
            } finally {
                step = nextStep
                verification = ""
                cancelling = false
                if (dismiss) onDismiss()
            }
        }
    }

    fun open(vararg links: String) {
        for (link in links) {
            try {
                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(link)))
                return
            } catch (_: ActivityNotFoundException) {
                // Try the public HTTPS link if available.
            } catch (_: SecurityException) {
                // Try the public HTTPS link if available.
            }
        }
        error = text("error_unavailable")
    }

    LaunchedEffect(Unit) {
        runWork {
            val o = withContext(Dispatchers.IO) { JSONObject(settingsJson()) }
            channels = o.optBoolean("telegram_channels_enabled", true)
            bot = o.optBoolean("telegram_bot_enabled", false)
            val saved = o.optJSONArray("telegram_custom_channels") ?: JSONArray()
            savedChannels = (0 until saved.length()).joinToString("\n") { saved.optString(it) }
            channelList = savedChannels
            apiId = if (o.isNull("telegram_api_id")) "" else o.optString("telegram_api_id")
            apiHash = o.optString("telegram_api_hash")
            localSession = withContext(Dispatchers.IO) { telegramHasLocalSession() }
            loaded = true
            try {
                refreshStatus()
            } catch (_: TelegramBridgeException.Configuration) {
                // First run can still open personal API settings.
            }
        }
    }

    val signedIn = status?.authorized == true
    val authActive = step == LoginStep.App || step == LoginStep.Code ||
        step == LoginStep.Password || (step == LoginStep.Phone && busy)

    ModalBottomSheet(onDismissRequest = { if (authActive) stopLogin(dismiss = true) else onDismiss() }) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            TelegramCard {
                Text(text("account_title"), style = MaterialTheme.typography.titleLarge)
                TelegramBadge(
                    if (signedIn) status?.accountName?.let { "@${it.trimStart('@')}" } ?: text("status_signed_in")
                    else text("status_signed_out"),
                    signedIn,
                )
                if (signedIn || localSession) {
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton(enabled = !busy, onClick = { runWork { refreshStatus() } }) { Text(text("check")) }
                        TextButton(enabled = !busy, onClick = { runWork {
                            withContext(Dispatchers.IO) { telegramLogout() }
                            applyStatus(null)
                            step = LoginStep.Idle
                            localSession = false
                            loggedOutHere = true
                        } }) { Text(text("logout")) }
                    }
                } else {
                    if (step == LoginStep.Idle) {
                        Button(enabled = loaded && !busy, modifier = Modifier.fillMaxWidth(), onClick = {
                            runWork {
                                step = LoginStep.App
                                try {
                                    val challenge = withContext(Dispatchers.IO) { telegramStartQr() }
                                    if (!openTelegramLogin(context, challenge.url)) {
                                        error = text("login_app_unavailable")
                                        return@runWork
                                    }
                                    while (step == LoginStep.App) {
                                        delay(2_000)
                                        val poll = withContext(Dispatchers.IO) { telegramPollQr() }
                                        when (poll.state) {
                                            TelegramQrPollState.PASSWORD_REQUIRED -> step = LoginStep.Password
                                            TelegramQrPollState.SIGNED_IN -> {
                                                step = LoginStep.Idle
                                                refreshStatus()
                                            }
                                            TelegramQrPollState.PENDING -> if (poll.refreshed != null) {
                                                error = text("login_link_expired")
                                                break
                                            }
                                        }
                                    }
                                } finally {
                                    if (step == LoginStep.App) {
                                        try {
                                            if (!cancelling) {
                                                withContext(NonCancellable + Dispatchers.IO) { telegramCancelQr() }
                                            }
                                        } finally {
                                            step = LoginStep.Idle
                                        }
                                    }
                                }
                            }
                        }) { Text(text("login_app")) }
                    }
                    if (step == LoginStep.Idle || (step == LoginStep.Phone && !busy)) {
                        TextButton(enabled = loaded && !busy, onClick = {
                            step = if (step == LoginStep.Phone) LoginStep.Idle else LoginStep.Phone
                        }) { Text(text("login_phone")) }
                    }
                    if (step == LoginStep.App) {
                        Text(text("login_app_pending"), style = MaterialTheme.typography.bodySmall)
                        TextButton(enabled = !cancelling, onClick = {
                            stopLogin(nextStep = LoginStep.Phone)
                        }) { Text(text("login_phone")) }
                    }
                    if (step in listOf(LoginStep.Phone, LoginStep.Code, LoginStep.Password)) {
                        val phoneStep = step == LoginStep.Phone
                        val passwordStep = step == LoginStep.Password
                        val value = if (phoneStep) phone else verification
                        OutlinedTextField(
                            value = value,
                            onValueChange = { if (phoneStep) phone = it else verification = it },
                            label = { Text(text(if (phoneStep) "phone" else if (passwordStep) "password" else "code")) },
                            supportingText = if (passwordStep) ({ Text(text("cloud_password_hint")) }) else null,
                            modifier = Modifier.fillMaxWidth(),
                            enabled = !busy,
                            singleLine = true,
                            visualTransformation = if (phoneStep) VisualTransformation.None else PasswordVisualTransformation(),
                            keyboardOptions = KeyboardOptions(keyboardType = when {
                                phoneStep -> KeyboardType.Phone
                                passwordStep -> KeyboardType.Password
                                else -> KeyboardType.NumberPassword
                            }),
                        )
                        FilledTonalButton(enabled = !busy && value.isNotBlank(), onClick = { runWork {
                            if (phoneStep) {
                                withContext(Dispatchers.IO) { telegramRequestPhoneCode(value.trim()) }
                                step = LoginStep.Code
                            } else {
                                verification = ""
                                val auth = withContext(Dispatchers.IO) {
                                    if (passwordStep) telegramSubmitPassword(value) else telegramSubmitCode(value.trim())
                                }
                                when (auth) {
                                    TelegramAuthState.PASSWORD_REQUIRED -> step = LoginStep.Password
                                    TelegramAuthState.SIGNED_IN -> {
                                        step = LoginStep.Idle
                                        phone = ""
                                        refreshStatus()
                                    }
                                    TelegramAuthState.PENDING -> Unit
                                }
                            }
                        } }) { Text(text(if (phoneStep) "login_request_code" else "confirm")) }
                    }
                    if (authActive) TextButton(enabled = !cancelling, onClick = { stopLogin() }) { Text(text("cancel")) }
                    TextButton(enabled = loaded && !busy && !authActive,
                        onClick = { showCredentials = !showCredentials }) { Text(text("credentials")) }
                    if (showCredentials) {
                        OutlinedTextField(apiId, { apiId = it }, label = { Text(text("api_id")) },
                            modifier = Modifier.fillMaxWidth(), singleLine = true, enabled = !busy && !authActive,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number))
                        OutlinedTextField(apiHash, { apiHash = it }, label = { Text(text("api_hash")) },
                            modifier = Modifier.fillMaxWidth(), singleLine = true, enabled = !busy && !authActive,
                            visualTransformation = PasswordVisualTransformation())
                        Text(text("credentials_hint"), style = MaterialTheme.typography.bodySmall)
                        TextButton(enabled = !busy && !authActive, onClick = {
                            val id = apiId.trim()
                            val parsed = id.toIntOrNull()?.takeIf { it > 0 }
                            if (id.isNotEmpty() && parsed == null) {
                                error = text("error_configuration")
                            } else runWork {
                                val hash = apiHash.trim()
                                save {
                                    it.put("telegram_api_id", parsed ?: JSONObject.NULL)
                                    it.put("telegram_api_hash", hash)
                                }
                                showCredentials = false
                            }
                        }) { Text(text("save_credentials")) }
                    }
                }
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                if (loggedOutHere) Text(text("local_logout_done"))
                error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            }

            TelegramCard {
                TelegramSwitch(text("channels_enabled"), channels, loaded && !busy) { value ->
                    runWork {
                        save { it.put("telegram_channels_enabled", value) }
                        channels = value
                    }
                }
                HorizontalDivider()
                Text(text("archive_title"), style = MaterialTheme.typography.titleMedium)
                TelegramBadge(text(if (archiveConnected) "archive_joined" else "status_signed_out"), archiveConnected)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (!archiveConnected) TextButton(onClick = { open("https://t.me/+znafqvGCHmMyM2Vi") }) { Text(text("archive_invite")) }
                    TextButton(enabled = signedIn && !busy, onClick = { runWork {
                        archiveConnected = withContext(Dispatchers.IO) { telegramCheckPrivateArchive() }
                    } }) { Text(text("check")) }
                }
                OutlinedTextField(channelList, { channelList = it },
                    label = { Text(text("channels_input")) }, supportingText = { Text(text("channels_hint")) },
                    modifier = Modifier.fillMaxWidth(), enabled = loaded && !busy, maxLines = 4)
                if (channelList != savedChannels) {
                    TextButton(enabled = !busy, onClick = { runWork {
                        val updated = channelList.lines().map(String::trim).filter(String::isNotEmpty).distinct()
                        save { it.put("telegram_custom_channels", JSONArray(updated)) }
                        savedChannels = updated.joinToString("\n")
                        channelList = savedChannels
                    } }) { Text(text("save_channels")) }
                }
            }

            TelegramCard {
                Text(text("bot_title"), style = MaterialTheme.typography.titleMedium)
                TelegramSwitch(text("bot_enabled"), bot, loaded && !busy) { value ->
                    runWork {
                        save { it.put("telegram_bot_enabled", value) }
                        bot = value
                    }
                }
                TelegramBadge(text(if (botConfigured) "flac_ready" else "bot_not_configured"), botConfigured)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TextButton(onClick = { open("tg://resolve?domain=deezload2bot", "https://t.me/deezload2bot") }) { Text(text("bot_open")) }
                    TextButton(enabled = signedIn && !busy, onClick = { runWork {
                        val setup = withContext(Dispatchers.IO) { telegramConfigureBotFlac(true) }
                        botConfigured = setup == TelegramBotFlacSetup.CONFIGURED || setup == TelegramBotFlacSetup.ALREADY_CONFIGURED
                        botNote = when (setup) {
                            TelegramBotFlacSetup.CONFIGURED, TelegramBotFlacSetup.ALREADY_CONFIGURED -> null
                            TelegramBotFlacSetup.NEEDS_START -> text("bot_needs_start")
                            TelegramBotFlacSetup.USER_ACTION_REQUIRED -> text("bot_action_required")
                            TelegramBotFlacSetup.UNCONFIRMED -> text("flac_unconfirmed")
                        }
                    } }) { Text(text("bot_check_flac")) }
                }
                botNote?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            }
        }
    }
}

@Composable
private fun TelegramCard(content: @Composable ColumnScope.() -> Unit) {
    ElevatedCard(Modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp), content = content)
    }
}

@Composable
private fun TelegramBadge(value: String, ready: Boolean) {
    val colors = MaterialTheme.colorScheme
    Surface(
        shape = MaterialTheme.shapes.small,
        color = if (ready) colors.tertiaryContainer else colors.surfaceVariant,
        contentColor = if (ready) colors.onTertiaryContainer else colors.onSurfaceVariant,
    ) {
        Text(value, Modifier.padding(horizontal = 8.dp, vertical = 4.dp), style = MaterialTheme.typography.labelMedium)
    }
}

@Composable
private fun TelegramSwitch(label: String, checked: Boolean, enabled: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(label, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
        Switch(checked = checked, onCheckedChange = onChange, enabled = enabled)
    }
}

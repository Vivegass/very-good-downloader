@file:OptIn(ExperimentalMaterial3Api::class)

package io.github.vivegass.vgd.ui

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.PowerManager
import android.provider.DocumentsContract
import android.provider.Settings as AndroidSettings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Album
import androidx.compose.material.icons.rounded.AutoFixHigh
import androidx.compose.material.icons.rounded.BatteryChargingFull
import androidx.compose.material.icons.rounded.Category
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Cloud
import androidx.compose.material.icons.rounded.CloudDownload
import androidx.compose.material.icons.rounded.ColorLens
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentCut
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.DragHandle
import androidx.compose.material.icons.rounded.DriveFileMove
import androidx.compose.material.icons.rounded.FactCheck
import androidx.compose.material.icons.rounded.FindReplace
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.FolderSpecial
import androidx.compose.material.icons.rounded.FormatListNumbered
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.HighQuality
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material.icons.rounded.LinkOff
import androidx.compose.material.icons.rounded.Movie
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.People
import androidx.compose.material.icons.rounded.PlaylistPlay
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.QueueMusic
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Science
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SlowMotionVideo
import androidx.compose.material.icons.rounded.SmartDisplay
import androidx.compose.material.icons.rounded.Subtitles
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.SystemUpdate
import androidx.compose.material.icons.rounded.VpnKey
import androidx.compose.material.icons.rounded.ViewAgenda
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.LifecycleResumeEffect
import io.github.vivegass.vgd.BuildConfig
import io.github.vivegass.vgd.LoginActivity
import io.github.vivegass.vgd.Vgd
import io.github.vivegass.vgd.text
import io.github.vivegass.vgd.VkAgent
import io.github.vivegass.vgd.core.MovePlan
import io.github.vivegass.vgd.core.Topic
import io.github.vivegass.vgd.core.defaultTopics
import io.github.vivegass.vgd.core.saveSettingsJson
import io.github.vivegass.vgd.core.saveTopics
import io.github.vivegass.vgd.core.settingsJson
import io.github.vivegass.vgd.core.sortApply
import io.github.vivegass.vgd.core.sortPlan
import io.github.vivegass.vgd.core.themeList
import io.github.vivegass.vgd.core.topics
import io.github.vivegass.vgd.core.updateYtdlp
import io.github.vivegass.vgd.core.accountLoggedIn
import io.github.vivegass.vgd.core.accountLogout
import io.github.vivegass.vgd.core.accountSaveNetscape
import io.github.vivegass.vgd.core.khinsiderState
import io.github.vivegass.vgd.core.yandexLoggedIn
import io.github.vivegass.vgd.core.yandexLogout
import io.github.vivegass.vgd.core.yandexPoll
import io.github.vivegass.vgd.core.yandexPollDeviceAuth
import io.github.vivegass.vgd.core.yandexStart
import io.github.vivegass.vgd.core.yandexStartDeviceAuth
import io.github.vivegass.vgd.core.YandexDevicePollStatus
import io.github.vivegass.vgd.core.ytdlpVersion
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

/** Что показывают настройки помимо settings.json (состояние телефона и аккаунтов). */
data class SettingsEnv(
    val ytdlp: String = "…",
    val updating: Boolean = false,
    val checking: Boolean = false,
    val vkLogged: Boolean = false,
    val yaLogged: Boolean = false,
    val yaCode: String? = null,
    val hasCookies: Boolean = false,
    /** вход в YouTube / SoundCloud / Bandcamp (accounts/<сервис>.txt в ядре) */
    val ytLogged: Boolean = false,
    val scLogged: Boolean = false,
    val bcLogged: Boolean = false,
    /** проверка cloudflare у khinsider: "ready" | "expired" | "none" */
    val khiState: String = "none",
    val battery: Boolean = false,
    /** темы с ПК: ключ, название, цвет акцента */
    val themes: List<Triple<String, String, Color>> = emptyList(),
    val version: String = "",
    val appVersion: String = "",
    val updAuto: Boolean = true,
    val updBeta: Boolean = false,
)

/** Действия настроек (на телефоне — системные окна и ядро; в скриншот-тестах — ничего). */
interface SettingsHandler {
    fun save(change: (JSONObject) -> Unit) {}
    fun pickFolder() {}
    fun vkLogin(mode: String = LoginActivity.MODE_DEFAULT) {}
    fun vkLogout() {}
    fun yandex() {}
    /** Вход в Яндекс Музыку «по коду» (диалог кода устройства). */
    fun yandexCodeLogin() {}
    fun youtubeLogin() {}
    fun soundcloud() {}
    fun bandcamp() {}
    /** окно проверки cloudflare у khinsider */
    fun khinsider() {}
    fun openSite(url: String) {}
    fun pickCookies() {}
    fun clearCookies() {}
    fun battery() {}
    fun updateYtdlp() {}
    fun check() {}
    fun sortFolder() {}
    fun topics() {}
    fun checkUpdate() {}
    fun updatePrefs(auto: Boolean, beta: Boolean) {}
    /** мост с пк: спариться по QR/руками, отцепить, забрать куки аккаунтов с пк */
    fun lanPair(base: String, code: String) {}
    fun lanScan() {}
    fun lanUnpair() {}
    fun lanSync() {}
}

private val HEIGHTS = listOf(0 to "Максимальное", 2160 to "2160p (4K)", 1440 to "1440p", 1080 to "1080p", 720 to "720p", 480 to "480p")
private val MUSIC = listOf("best" to "Как есть", "mp3" to "MP3 320", "m4a" to "M4A", "flac" to "FLAC")

/** Источники звука (как accounts::SOURCES в ядре): ключ и название. */
private val SOURCES = listOf(
    "vk" to "VK",
    "yandex" to "Яндекс Музыка",
    "ytmusic" to "YouTube Music",
    "soundcloud" to "SoundCloud",
    "audius" to "Audius",
    "youtube" to "YouTube",
    "soulseek" to "Soulseek",
    "trackers" to "Трекеры",
    "deezer" to "Deezer",
    "hires" to "Hi-Res (Tidal/Qobuz)",
    "khinsider" to "KHInsider",
    "ia" to "Internet Archive",
    "netease" to "NetEase",
    "zvuk" to "Звук",
    "bandcamp" to "Bandcamp",
    "hitmoz" to "Hitmoz (MP3) — из коробки / только lossy",
)

/** Сервисы, у которых программа берёт только список треков (звук защищён): название, что даёт, сайт. */
private val LIST_ONLY = listOf(
    Triple("Spotify", "Плейлисты и «Любимые треки» — ссылкой «Поделиться»", "https://open.spotify.com/"),
    Triple("Deezer", "Плейлисты и альбомы — ссылкой «Поделиться»", "https://www.deezer.com/"),
    Triple("Tidal", "Треки и альбомы — ссылкой «Поделиться»", "https://tidal.com/"),
    Triple("Qobuz", "Введите «исполнитель — название» или передайте список расширением", "https://www.qobuz.com/"),
    Triple("Звук", "Свой токен (Настройки → Аккаунты) — FLAC и плейлисты по ссылке", "https://zvuk.com/"),
    Triple("Splice", "Название, BPM и тональность сэмпла; сами сэмплы — только в приложении Splice", "https://splice.com/sounds"),
)

/** Порядок источников из настроек: неизвестное отброшено, недостающее — в конце. */
private fun sourceOrder(o: JSONObject?): List<String> {
    val arr = o?.optJSONArray("music_order")
    val out = mutableListOf<String>()
    for (i in 0 until (arr?.length() ?: 0)) {
        val k = arr!!.optString(i)
        if (SOURCES.any { it.first == k } && k !in out) out += k
    }
    SOURCES.forEach { if (it.first !in out) out += it.first }
    return out
}
/** Путь короче: /storage/emulated/0/Download/X → Download/X. */
private fun shortPath(p: String) = p.removePrefix(Environment.getExternalStorageDirectory().absolutePath).trimStart('/').ifEmpty { p }

/** Маленький образец стиля для листа выбора: форма карточки и цвет марки. */
@Composable
private fun StylePreview(style: String, dark: Boolean) {
    val s = styleOf(style)
    val scheme = brandScheme(if (style == Style.YOU) Style.HARMONY else style, dark)
    val accent = when (style) {
        Style.YOU -> MaterialTheme.colorScheme.primary
        else -> scheme.primary
    }
    Box(
        Modifier.size(44.dp, 30.dp).clip(RoundedCornerShape((s.groupRadius.value / 2.4f).dp))
            .background(if (style == Style.YOU) MaterialTheme.colorScheme.primaryContainer else scheme.surfaceContainer)
            .border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape((s.groupRadius.value / 2.4f).dp)),
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(18.dp, 8.dp).clip(RoundedCornerShape(4.dp)).background(accent))
    }
}

@Composable
private fun Swatch(c: Color) {
    Box(Modifier.size(26.dp).clip(RoundedCornerShape(50)).background(c).border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(50)))
}

@Composable
fun SettingsContent(
    src: JSONObject?,
    env: SettingsEnv,
    h: SettingsHandler,
    style: String,
    colors: String,
    onStyle: (String) -> Unit,
    onColors: (String) -> Unit,
    nav: @Composable () -> Unit,
    readiness: io.github.vivegass.vgd.core.ReadinessInfo? = null,
) {
    var rev by remember { mutableIntStateOf(0) }
    var sheet by remember { mutableStateOf<String?>(null) }
    var guide by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var category by remember { mutableStateOf("all") }
    var listsOpen by remember { mutableStateOf(false) }
    fun shown(key: String) = query.isNotEmpty() || category == "all" || category == key
    // Пункты списка читают свежую копию: тот же изменённый JSONObject Compose считает «не изменился»
    // и пропускает перерисовку — тогда подпись качества и переключатели застывали на старом значении.
    val o = remember(src, rev) { src?.let { JSONObject(it.toString()) } }
    fun save(change: (JSONObject) -> Unit) {
        val obj = src ?: return
        change(obj)
        rev++
        h.save(change)
    }
    val dark = MaterialTheme.colorScheme.isDark()
    VgdScaffold(title = "Настройки", bottomBar = nav) { inner ->
        CompositionLocalProvider(LocalGroupFilter provides query) {
        LazyColumn(
            contentPadding = PaddingValues(top = inner.calculateTopPadding(), bottom = inner.calculateBottomPadding() + 24.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            item(key = "search") {
                KitTextField(
                    value = query,
                    onChange = { query = it },
                    placeholder = "Поиск по настройкам",
                    singleLine = true,
                    leading = { Icon(Icons.Rounded.Search, contentDescription = null) },
                    trailing = if (query.isEmpty()) null else ({ IconButton(onClick = { query = "" }) { Icon(Icons.Rounded.Close, contentDescription = "Очистить") } }),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                )
            }
            if (query.isEmpty()) item(key = "categories") {
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    listOf("all" to "Все", "save" to "Сохранение", "video" to "Видео", "music" to "Музыка", "accounts" to "Аккаунты", "system" to "Система").forEach { (key, label) ->
                        FilterChip(selected = category == key, onClick = { category = key }, label = { Text(label) })
                    }
                }
            }
            if (o == null) {
                item { Text("Загружаю…", modifier = Modifier.padding(24.dp)) }
                return@LazyColumn
            }
            if (shown("save")) item(key = "save") {
                Group("Сохранение") {
                    nav("Папка", value = shortPath(o.optString("out_dir")), icon = Icons.Rounded.Folder, tint = Tint.BLUE) { h.pickFolder() }
                    toggle("Плейлисты и каналы целиком", o.optBoolean("playlist", true), icon = Icons.Rounded.PlaylistPlay, tint = Tint.PURPLE) { v -> save { it.put("playlist", v) } }
                    toggle("Раскладывать по папкам", o.optBoolean("sort"), "Тема / Канал", Icons.Rounded.FolderSpecial, Tint.ORANGE) { v -> save { it.put("sort", v) } }
                    nav("Разложить папку", subtitle = "По «Тема / Канал» — сначала покажу план", icon = Icons.Rounded.AutoFixHigh, tint = Tint.INDIGO) { h.sortFolder() }
                    nav("Категории", subtitle = "Ключевые слова тем", icon = Icons.Rounded.Category, tint = Tint.ORANGE) { h.topics() }
                    toggle("Файл «_откуда скачано.txt»", o.optBoolean("source_log", true), "Ссылки рядом с файлами", Icons.Rounded.Description, Tint.GRAY) { v -> save { it.put("source_log", v) } }
                }
            }
            if (shown("video")) item(key = "video") {
                val h264 = o.optString("edit", "none") == "h264"
                Group("Видео", footer = "H.264 MP4 + AAC для After Effects и Premiere: VP9, AV1 и Opus они не открывают. ProRes на телефоне не делаем — медленно, телефон греется.") {
                    nav("Качество видео", value = HEIGHTS.firstOrNull { it.first == o.optInt("max_height") }?.second ?: "${o.optInt("max_height")}p", icon = Icons.Rounded.HighQuality, tint = Tint.RED) { sheet = "height" }
                    custom("Кадров в секунду fps частота") {
                        val fps = listOf(0, 60, 30, 24)
                        Column {
                            KitRow("Кадров в секунду", subtitle = "Если такой частоты нет — пересчёт", icon = Icons.Rounded.SlowMotionVideo, tint = Tint.ORANGE)
                            KitSegmented(
                                listOf("Макс.", "60", "30", "24"),
                                fps.indexOf(o.optInt("max_fps")).coerceAtLeast(0),
                                { i -> save { it.put("max_fps", fps[i]) } },
                                Modifier.padding(start = rowPad(), end = rowPad(), bottom = 12.dp),
                            )
                        }
                    }
                    toggle("Копия H.264", h264, icon = Icons.Rounded.Movie, tint = Tint.PINK) { v -> save { it.put("edit", if (v) "h264" else "none") } }
                    toggle("Вместо оригинала", o.optBoolean("edit_replace"), "MKV не остаётся", Icons.Rounded.SwapHoriz, Tint.ORANGE, enabled = h264) { v -> save { it.put("edit_replace", v) } }
                    toggle("Субтитры", o.optBoolean("subs"), o.optString("sub_langs", "ru,en").replace(",", ", "), Icons.Rounded.Subtitles, Tint.GRAY) { v -> save { it.put("subs", v) } }
                    toggle("Обложка рядом с видео", o.optBoolean("thumbnail", true), icon = Icons.Rounded.Image, tint = Tint.TEAL) { v -> save { it.put("thumbnail", v) } }
                    toggle("Вырезать спонсорские вставки", o.optBoolean("sponsorblock"), "SponsorBlock", Icons.Rounded.ContentCut, Tint.GREEN) { v -> save { it.put("sponsorblock", v) } }
                    toggle("Разбивать по главам", o.optBoolean("split_chapters"), icon = Icons.Rounded.ViewAgenda, tint = Tint.INDIGO) { v -> save { it.put("split_chapters", v) } }
                }
            }
            if (shown("music")) item(key = "music") {
                val replace = !o.optBoolean("music_no_replace")
                val footer = if (o.optBoolean("custom_source_priority")) {
                    "Свой порядок — истина в последней инстанции: источники используются строго сверху вниз, выключенные пропускаются, аккаунты и P2P автоматически не поднимаются."
                } else {
                    "В автоматическом режиме сервисы с входом идут первыми; Soulseek и трекеры поднимаются для «Как есть» и FLAC."
                }
                Group("Музыка и источники", footer = footer) {
                    nav("Формат", value = MUSIC.firstOrNull { it.first == o.optString("music_format", "best") }?.second ?: "Как есть", icon = Icons.Rounded.MusicNote, tint = Tint.PINK) { sheet = "music" }
                    custom("Свой порядок источников порядок источник отключение deezer arl токен flac netease music_u звук zvuk " + SOURCES.joinToString(" ") { "${it.first} ${it.second}" }) {
                        SourcePriorityCard(o, env, ::save)
                    }
                    toggle("Номер трека в имени файла", o.optBoolean("music_numbers", true), icon = Icons.Rounded.FormatListNumbered, tint = Tint.BLUE) { v -> save { it.put("music_numbers", v) } }
                    toggle("Тексты песен", o.optBoolean("lyrics"), "LRCLIB, с таймингом — .lrc рядом", Icons.Rounded.Lyrics, Tint.TEAL) { v -> save { it.put("lyrics", v) } }
                    toggle("Искать замену недоступным", replace, "На YouTube Music, SoundCloud и других", Icons.Rounded.FindReplace, Tint.ORANGE) { v -> save { it.put("music_no_replace", !v) } }
                    toggle("Замены — в отдельную папку", o.optBoolean("music_replace_dir"), "«_из других мест»", Icons.Rounded.DriveFileMove, Tint.GRAY, enabled = replace) { v -> save { it.put("music_replace_dir", v) } }
                    toggle("Проверять замену по звуку", o.optBoolean("music_verify", true), "Сравнение с образцом Deezer", Icons.Rounded.GraphicEq, Tint.PURPLE) { v -> save { it.put("music_verify", v) } }
                    toggle("Отсеивать фейковый FLAC", o.optBoolean("music_anti_fake_flac", true), "Проверка спектра против апскейла из MP3", Icons.Rounded.GraphicEq, Tint.GREEN) { v -> save { it.put("music_anti_fake_flac", v) } }
                }
            }
            if (shown("accounts")) item(key = "accounts") {
                val footer = if (o.optBoolean("custom_source_priority")) {
                    "При своём порядке приоритет задаёт только список источников. Пароли программа не видит: вход — на страницах самих сервисов."
                } else {
                    "Где вы вошли — оттуда звук берётся первым и в лучшем качестве (при формате «Как есть»). Пароли программа не видит: вход — на страницах самих сервисов."
                }
                Group("Аккаунты", footer = footer) {
                    custom("? какие аккаунты нужны гид шпаргалка источники") {
                        Row(Modifier.fillMaxWidth().padding(horizontal = rowPad(), vertical = 10.dp)) {
                            KitButton("? Какие аккаунты нужны", { guide = true }, kind = Btn.TONAL)
                        }
                    }
                    nav(
                        "VK",
                        value = if (env.vkLogged) "Вход выполнен" else "Войти",
                        subtitle = "Быстрый вход через VK ID или по паролю",
                        icon = Icons.Rounded.People,
                        tint = Tint.BLUE,
                    ) { sheet = "vk" }
                    nav(
                        "Яндекс Музыка",
                        value = if (env.yaLogged) "Вход выполнен" else "Войти по коду",
                        subtitle = if (env.yaLogged) "Звук прямо с Яндекса и поиск замены" else "Код устройства: пароль программа не видит",
                        icon = Icons.Rounded.Album,
                        tint = Tint.YELLOW,
                    ) {
                        if (env.yaLogged) h.yandex() else h.yandexCodeLogin()
                    }
                    if (env.yaLogged) {
                        toggle("Звук прямо с Яндекса", o.optBoolean("yandex_acc"), "FLAC и поиск замены там") { v -> save { it.put("yandex_acc", v) } }
                    }
                    nav(
                        "YouTube и YouTube Music",
                        value = if (env.ytLogged) "Вход выполнен" else if (env.hasCookies) "Куки есть" else "Без входа",
                        subtitle = "Premium — AAC 256 в музыке; 18+ и закрытые видео",
                        icon = Icons.Rounded.SmartDisplay,
                        tint = Tint.RED,
                    ) { sheet = "youtube" }
                    if (env.ytLogged) {
                        toggle("Музыка от аккаунта YouTube", o.optBoolean("ytm_acc"), "С Premium — AAC 256 kbps, поиск там первым") { v -> save { it.put("ytm_acc", v) } }
                    }
                    nav(
                        "SoundCloud",
                        value = if (env.scLogged) "Выйти" else "Войти",
                        subtitle = "Go+ — AAC 256 и полные треки Go+",
                        icon = Icons.Rounded.Cloud,
                        tint = Tint.ORANGE,
                    ) { h.soundcloud() }
                    if (env.scLogged) {
                        toggle("Музыка от аккаунта SoundCloud", o.optBoolean("sc_acc"), "Поиск там первым") { v -> save { it.put("sc_acc", v) } }
                    }
                    nav(
                        "Bandcamp",
                        value = if (env.bcLogged) "Выйти" else "Войти",
                        subtitle = "Прямой FLAC бесплатных ($0) и купленных релизов",
                        icon = Icons.Rounded.Album,
                        tint = Tint.TEAL,
                    ) { h.bandcamp() }
                    nav(
                        "Soulseek",
                        value = if (o.optString("slsk_username").isNotBlank() && o.optString("slsk_password").isNotEmpty()) "Настроен" else "Нужен вход",
                        subtitle = "P2P: отдельные FLAC-треки; magnet работает и без входа",
                        icon = Icons.Rounded.People,
                        tint = Tint.GRAY,
                    ) { sheet = "soulseek" }
                    nav(
                        "Deezer (ARL)",
                        value = if (o.optString("deezer_arl").isNotBlank()) "Задан" else "Не задан",
                        subtitle = "Токен своего аккаунта: FLAC вместо MP3 320",
                        icon = Icons.Rounded.Key,
                        tint = Tint.PURPLE,
                    ) { sheet = "deezer_arl" }
                    nav(
                        "NetEase (MUSIC_U)",
                        value = if (o.optString("netease_music_u").isNotBlank()) "Задана" else "Не задана",
                        subtitle = "Необязательная VIP-cookie: резерв после пула публичных шлюзов",
                        icon = Icons.Rounded.Key,
                        tint = Tint.RED,
                    ) { sheet = "netease_music_u" }
                    nav(
                        "KHInsider",
                        value = when (env.khiState) {
                            "ready" -> "Активен"
                            "expired" -> "Нужно обновить"
                            else -> "Не пройдена"
                        },
                        subtitle = "Осты игр: FLAC/MP3 с khinsider.com — после проверки Cloudflare в окне входа",
                        icon = Icons.Rounded.MusicNote,
                        tint = Tint.PURPLE,
                    ) { h.khinsider() }
                    nav(
                        "Звук (токен)",
                        value = if (o.optString("zvuk_token").isNotBlank()) "Задан" else "Не задан",
                        subtitle = "x-auth-token своего аккаунта: прямой FLAC без DRM",
                        icon = Icons.Rounded.Key,
                        tint = Tint.BLUE,
                    ) { sheet = "zvuk_token" }
                    nav(
                        "P2P через SOCKS",
                        value = if (o.optString("p2p_socks").isNotBlank()) "Задан" else "Напрямую",
                        subtitle = "Прокси для P2P: обходит резку peer-протокола провайдером",
                        icon = Icons.Rounded.VpnKey,
                        tint = Tint.GRAY,
                    ) { sheet = "p2p_socks" }
                    custom("Прокси для сервисов режим прокси весь трафик напрямую по доменам youtube") {
                        val modes = listOf("auto_selective", "global", "direct")
                        Column {
                            KitRow(
                                "Прокси для сервисов",
                                "YouTube — через прокси; Soulseek-пиеры и российские сервисы — напрямую",
                                Icons.Rounded.VpnKey,
                                Tint.BLUE,
                            )
                            KitSegmented(
                                listOf("Авто по доменам", "Весь трафик", "Напрямую"),
                                modes.indexOf(o.optString("proxy_mode", "auto_selective").ifEmpty { "auto_selective" }).coerceAtLeast(0),
                                { i -> save { it.put("proxy_mode", modes[i]) } },
                                Modifier.padding(start = rowPad(), end = rowPad(), bottom = 12.dp),
                            )
                        }
                    }
                    nav(
                        "Torznab (Prowlarr/Jackett)",
                        value = if (o.optString("torznab_url").isNotBlank()) "Задан" else "Не задан",
                        subtitle = "Поиск FLAC на приватных трекерах через Prowlarr или Jackett",
                        icon = Icons.Rounded.Cloud,
                        tint = Tint.TEAL,
                    ) { sheet = "torznab" }
                    toggle(
                        "Искать в DHT (Bitsearch)",
                        o.optBoolean("dht_fallback_enabled"),
                        "Тихий fallback после трекеров: медленнее, ошибки — пусто",
                        icon = Icons.Rounded.Search,
                        tint = Tint.GRAY,
                    ) { v -> save { it.put("dht_fallback_enabled", v) } }
                    nav(
                        "Компьютер по сети",
                        value = when {
                            o.optString("lan_pc_url").isNotBlank() && o.optString("lan_paired_token").isNotEmpty() ->
                                o.optString("lan_device_name").ifBlank { "пк" }
                            else -> "Подключить"
                        },
                        subtitle = "«Скачать на пк» из «Поделиться» и куки аккаунтов пк — по Wi-Fi, после QR",
                        icon = Icons.Rounded.Computer,
                        tint = Tint.BLUE,
                    ) { sheet = "lan" }
                }
            }
            if (shown("accounts")) item(key = "account-lists") {
                val expanded = listsOpen || query.isNotEmpty()
                Group(footer = if (expanded && query.isEmpty()) "Звук этих сервисов защищён — программа находит тот же трек в источниках выше. Поделитесь плейлистом или треком, и названия возьмутся автоматически." else null) {
                    custom("Только списки треков Spotify Deezer Tidal Qobuz Звук Splice " + LIST_ONLY.joinToString(" ") { "${it.first} ${it.second}" }) {
                        Column {
                            KitRow(
                                "Только списки треков (Spotify, Deezer и др.)",
                                icon = Icons.Rounded.QueueMusic,
                                tint = Tint.GRAY,
                                divider = expanded,
                                onClick = { listsOpen = !listsOpen },
                            ) { Icon(if (expanded) Icons.Rounded.KeyboardArrowUp else Icons.Rounded.KeyboardArrowDown, contentDescription = if (expanded) "Свернуть" else "Развернуть") }
                            AnimatedVisibility(visible = expanded, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                                Column {
                                    LIST_ONLY.forEachIndexed { i, row ->
                                        val (name, gives, url) = row
                                        KitRow(name, gives, Icons.Rounded.QueueMusic, Tint.GRAY, divider = i < LIST_ONLY.lastIndex, nav = true, onClick = { h.openSite(url) })
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if (shown("system")) item(key = "look") {
                val colorsLabel = when {
                    colors == Palette.WALLPAPER -> "Из обоев"
                    colors.startsWith(Palette.THEME_PREFIX) -> env.themes.firstOrNull { it.first == colors.removePrefix(Palette.THEME_PREFIX) }?.second ?: "Тема с ПК"
                    else -> "Как в стиле"
                }
                Group("Оформление") {
                    nav(
                        "Стиль",
                        value = if (style == Style.AUTO) "По марке (${Style.label(Style.brandStyle())})" else Style.label(style),
                        icon = Icons.Rounded.Palette,
                        tint = Tint.PURPLE,
                    ) { sheet = "style" }
                    nav("Цвета", value = colorsLabel, icon = Icons.Rounded.ColorLens, tint = Tint.PINK) { sheet = "colors" }
                }
            }
            if (shown("system")) item(key = "phone") {
                Group("Телефон") {
                    nav(
                        "Не оптимизировать батарею",
                        value = if (env.battery) "Готово" else null,
                        subtitle = if (env.battery) "Система не остановит долгие загрузки" else "Чтобы система не останавливала долгие загрузки",
                        icon = Icons.Rounded.BatteryChargingFull,
                        tint = Tint.GREEN,
                        enabled = !env.battery,
                    ) { h.battery() }
                }
            }
            if (shown("system")) item(key = "update") {
                val ust by io.github.vivegass.vgd.Updater.state.collectAsState()
                Group("Обновления", footer = "С GitHub (общий релиз с ПК), файл сверяется по SHA-256. Ставится поверх, если APK подписан тем же ключом.") {
                    nav(
                        "Проверить обновления",
                        value = when (val u = ust) {
                            is io.github.vivegass.vgd.Updater.State.Checking -> "Проверяю…"
                            is io.github.vivegass.vgd.Updater.State.Latest -> "Последняя версия"
                            is io.github.vivegass.vgd.Updater.State.Found -> "Есть ${u.info.version}"
                            is io.github.vivegass.vgd.Updater.State.Downloading -> "Скачиваю…"
                            is io.github.vivegass.vgd.Updater.State.Error -> "Ошибка"
                            else -> "Версия ${env.appVersion}"
                        },
                        subtitle = (ust as? io.github.vivegass.vgd.Updater.State.Error)?.message,
                        icon = Icons.Rounded.SystemUpdate,
                        tint = Tint.BLUE,
                    ) { h.checkUpdate() }
                    toggle("Проверять автоматически", env.updAuto, "Раз в 6 часов", icon = Icons.Rounded.Schedule, tint = Tint.GREEN) { h.updatePrefs(it, env.updBeta) }
                    toggle("Бета-версии", env.updBeta, "Предлагать предварительные выпуски", icon = Icons.Rounded.Science, tint = Tint.ORANGE) { h.updatePrefs(env.updAuto, it) }
                    toggle(
                        "Экономия мобильного трафика",
                        o.optBoolean("mobile_data_saver", true),
                        "Обновления не качаются по мобильному интернету и точке доступа — откладываются до Wi-Fi",
                        icon = Icons.Rounded.CloudDownload,
                        tint = Tint.PURPLE,
                    ) { v -> save { it.put("mobile_data_saver", v) } }
                }
            }
            if (shown("system")) item(key = "ytdlp") {
                Group("yt-dlp", footer = "YouTube регулярно ломает старые версии yt-dlp — если видео перестали качаться, обновите.") {
                    nav(if (env.updating) "Обновляю…" else "Обновить yt-dlp", value = env.ytdlp, icon = Icons.Rounded.SystemUpdate, tint = Tint.BLUE, enabled = !env.updating) { h.updateYtdlp() }
                    nav(if (env.checking) "Проверяю…" else "Проверка", subtitle = "yt-dlp, ffmpeg, форматы YouTube — результат в «Журнале»", icon = Icons.Rounded.FactCheck, tint = Tint.GREEN, enabled = !env.checking) { h.check() }
                }
            }
            if (query.isEmpty()) item(key = "ver") {
                Text(
                    env.version,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 8.dp),
                )
            }
        }
        }
    }

    // ---------- листы выбора ----------
    val obj = o ?: return
    when (sheet) {
        "height" -> ChoiceSheet(
            "Качество видео",
            HEIGHTS.map { Choice(it.first.toString(), it.second, if (it.first == 0) "Лучшее, что есть у ролика" else null) },
            obj.optInt("max_height").toString(),
            onSelect = { k -> save { it.put("max_height", k.toInt()) }; sheet = null },
            onDismiss = { sheet = null },
        )
        "music" -> ChoiceSheet(
            "Формат музыки",
            MUSIC.map {
                Choice(it.first, it.second, when (it.first) {
                    "best" -> "Без перекодирования (обычно Opus или M4A)"
                    "flac" -> "Только из lossless-источников; lossy остаётся в исходном формате без пережатия"
                    else -> null
                })
            },
            obj.optString("music_format", "best"),
            onSelect = { k -> save { it.put("music_format", k) }; sheet = null },
            onDismiss = { sheet = null },
        )
        "soulseek" -> SoulseekDialog(
            initialUsername = obj.optString("slsk_username"),
            initialPassword = obj.optString("slsk_password"),
            initialPort = obj.optInt("slsk_listen_port", 0),
            onSave = { username, password, port ->
                save {
                    it.put("slsk_username", username)
                    it.put("slsk_password", password)
                    it.put("slsk_listen_port", port)
                }
                sheet = null
            },
            onDismiss = { sheet = null },
        )
        "deezer_arl" -> DeezerArlDialog(
            initialArl = obj.optString("deezer_arl"),
            onSave = { value ->
                save { it.put("deezer_arl", value.trim()) }
                sheet = null
            },
            onClear = {
                save { it.put("deezer_arl", "") }
                sheet = null
            },
            onDismiss = { sheet = null },
        )
        "netease_music_u" -> TokenDialog(
            title = "NetEase (MUSIC_U)",
            hint = "необязательная VIP-cookie NetEase Cloud Music: резерв после пула публичных шлюзов — с ней NetEase отдаёт FLAC, который шлюзы недодали",
            initial = obj.optString("netease_music_u"),
            onSave = { value ->
                save { it.put("netease_music_u", value.trim()) }
                sheet = null
            },
            onClear = {
                save { it.put("netease_music_u", "") }
                sheet = null
            },
            onDismiss = { sheet = null },
        )
        "zvuk_token" -> TokenDialog(
            title = "Звук (токен)",
            hint = "x-auth-token своего аккаунта: без него источник «Звук» пропускается, с ним — прямой FLAC без DRM и свои плейлисты по ссылке. Взять: zvuk.com → войти → F12 → Network → любой запрос → заголовок x-auth-token",
            initial = obj.optString("zvuk_token"),
            onSave = { value ->
                save { it.put("zvuk_token", value.trim()) }
                sheet = null
            },
            onClear = {
                save { it.put("zvuk_token", "") }
                sheet = null
            },
            onDismiss = { sheet = null },
        )
        "p2p_socks" -> P2pSocksDialog(
            initialSocks = obj.optString("p2p_socks"),
            onSave = { value ->
                save { it.put("p2p_socks", value.trim()) }
                sheet = null
            },
            onClear = {
                save { it.put("p2p_socks", "") }
                sheet = null
            },
            onDismiss = { sheet = null },
        )
        "torznab" -> TorznabDialog(
            initialUrl = obj.optString("torznab_url"),
            initialKey = obj.optString("torznab_api_key"),
            onSave = { url, key ->
                save {
                    it.put("torznab_url", url.trim())
                    it.put("torznab_api_key", key.trim())
                }
                sheet = null
            },
            onClear = {
                save {
                    it.put("torznab_url", "")
                    it.put("torznab_api_key", "")
                }
                sheet = null
            },
            onDismiss = { sheet = null },
        )
        "lan" -> LanSheet(
            o = obj,
            onScan = { sheet = null; h.lanScan() },
            onManual = { base, code -> sheet = null; h.lanPair(base, code) },
            onSync = { sheet = null; h.lanSync() },
            onUnpair = { sheet = null; h.lanUnpair() },
            onDismiss = { sheet = null },
        )
        "style" -> ChoiceSheet(
            "Стиль",
            listOf(Choice(Style.AUTO, "По марке телефона", "${Style.brandName()}: ${Style.label(Style.brandStyle())}")) +
                Style.ALL.map { k -> Choice(k, Style.label(k), Style.hint(k)) { StylePreview(k, dark) } },
            style,
            onSelect = { onStyle(it); sheet = null },
            onDismiss = { sheet = null },
        )
        "colors" -> ChoiceSheet(
            "Цвета",
            buildList {
                add(Choice(Palette.AUTO, "Как в стиле", "Material You — из обоев, у марок — фирменные"))
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) add(Choice(Palette.WALLPAPER, "Из обоев", "Material You для любого стиля"))
                env.themes.forEach { (k, name, c) -> add(Choice(Palette.THEME_PREFIX + k, name, "Тема с ПК") { Swatch(c) }) }
            },
            colors,
            onSelect = { onColors(it); sheet = null },
            onDismiss = { sheet = null },
        )
        "vk" -> ChoiceSheet(
            "Вход в VK",
            buildList {
                add(Choice("app", "Быстрый вход через VK ID", "Через приложение VK на телефоне"))
                add(Choice("web", "Войти по номеру или QR", "Страница входа m.vk.com"))
                if (env.vkLogged) add(Choice("logout", "Выйти из аккаунта"))
            },
            "",
            onSelect = { k ->
                sheet = null
                when (k) {
                    "app" -> h.vkLogin(LoginActivity.MODE_VK_APP)
                    "web" -> h.vkLogin(LoginActivity.MODE_DEFAULT)
                    "logout" -> h.vkLogout()
                }
            },
            onDismiss = { sheet = null },
        )
        "youtube" -> ChoiceSheet(
            "YouTube",
            buildList {
                add(Choice("login", "Быстрый вход через Google", "Введите почту и нажмите «Да» в уведомлении на телефоне"))
                add(Choice("file", "Выбрать cookies.txt", "Выгрузите на ПК расширением «Get cookies.txt»"))
                if (env.hasCookies || env.ytLogged) add(Choice("clear", "Убрать куки"))
            },
            "",
            onSelect = { k ->
                sheet = null
                when (k) {
                    "login" -> h.youtubeLogin()
                    "file" -> h.pickCookies()
                    "clear" -> h.clearCookies()
                }
            },
            onDismiss = { sheet = null },
        )
    }

    if (guide) {
        MusicGuideSheet(
            readiness = readiness,
            torznabConfigured = obj.optString("torznab_url").isNotBlank(),
            onDismiss = { guide = false },
            onVkLogin = { guide = false; h.vkLogin() },
            onYandexLogin = { guide = false; h.yandex() },
            onSoulseek = { guide = false; sheet = "soulseek" },
            onKhinsider = { guide = false; h.khinsider() },
            onBandcampZvuk = { guide = false },
            onTorznab = { guide = false; sheet = "torznab" },
            onScanQr = { guide = false; h.lanScan() },
        )
    }
}
/** Единая карточка порядка: плавное перетаскивание пальцем с цельной M3-плашкой и сохранением по отпусканию. */
@Composable
private fun SourcePriorityCard(
    o: JSONObject,
    env: SettingsEnv,
    save: ((JSONObject) -> Unit) -> Unit,
) {
    val custom = o.optBoolean("custom_source_priority")
    val savedArr = o.optJSONArray("music_order")

    // Начальное множество включённых источников (если массив ещё не задан — включены все)
    val initialEnabled = remember(savedArr?.toString()) {
        if (savedArr == null) {
            SOURCES.map { it.first }.toSet()
        } else {
            buildSet {
                for (i in 0 until savedArr.length()) {
                    val k = savedArr.optString(i)
                    if (SOURCES.any { it.first == k }) add(k)
                }
            }
        }
    }

    var workingOrder by remember { mutableStateOf(sourceOrder(o)) }
    var enabledSet by remember(initialEnabled) { mutableStateOf(initialEnabled) }
    var draggingKey by remember { mutableStateOf<String?>(null) }
    var dragOffset by remember { mutableFloatStateOf(0f) }
    val heights = remember { mutableStateMapOf<String, Int>() }

    val haptics = LocalHapticFeedback.current
    val c = MaterialTheme.colorScheme
    val cardBg = groupColor()
    val liftedBg = if (c.isDark()) c.surfaceContainerHighest else c.surfaceContainerLow

    val lossless = o.optString("music_format", "best") in listOf("best", "flac")
    val soulseek = o.optString("slsk_username").isNotBlank() && o.optString("slsk_password").isNotEmpty()
    val zvukToken = o.optString("zvuk_token").isNotBlank()
    val active = mapOf(
        "vk" to env.vkLogged,
        "yandex" to (o.optBoolean("yandex_acc") && env.yaLogged),
        "ytmusic" to (o.optBoolean("ytm_acc") && env.ytLogged),
        "soundcloud" to (o.optBoolean("sc_acc") && env.scLogged),
        "soulseek" to soulseek,
        "trackers" to true,
        // Deezer качает через пул публичных ARL-токенов — вход пользователю не нужен, готов всегда.
        "deezer" to true,
        // Hi-Res шлюз отдаёт настоящий FLAC, но в mp3-формате пропускается — работает только в lossless.
        "hires" to lossless,
        // KHInsider качает напрямую (FLAC в lossless, MP3 в lossy) — вход не нужен.
        "khinsider" to true,
        // Internet Archive отдаёт только FLAC — работает только в lossless.
        "ia" to lossless,
        // NetEase — пул публичных шлюзов, тоже только настоящий FLAC.
        "netease" to lossless,
        // Звук качает FLAC напрямую только по своему токену (x-auth-token).
        "zvuk" to (zvukToken && lossless),
        // Bandcamp: $0 релизы отдают FLAC и без входа, купленные — с bc_acc;
        // платные отсекаются поиском за секунды. Только lossless, как ia/netease.
        "bandcamp" to lossless,
        // Hitmoz качает русские и поп-треки mp3 320 напрямую, без входа; в lossless-проходах пропускается.
        "hitmoz" to true,
    )

    fun commitToCore(order: List<String> = workingOrder, enabled: Set<String> = enabledSet) {
        save {
            it.put("music_order", org.json.JSONArray(order.filter { k -> k in enabled }))
        }
    }

    fun setCustom(enabled: Boolean) {
        save {
            it.put("custom_source_priority", enabled)
            if (enabled) {
                it.put("music_order", org.json.JSONArray(workingOrder.filter { k -> k in enabledSet }))
            }
        }
    }

    Column {
        KitRow(
            "Свой порядок источников",
            "Удерживайте строку и перетаскивайте; выключенные источники пропускаются",
            Icons.Rounded.FormatListNumbered,
            Tint.PURPLE,
            divider = custom,
            onClick = { setCustom(!custom) },
        ) { KitSwitch(custom, ::setCustom) }

        AnimatedVisibility(
            visible = custom,
            enter = expandVertically() + fadeIn(),
            exit = shrinkVertically() + fadeOut(),
        ) {
            Column {
                workingOrder.forEachIndexed { i, key ->
                    androidx.compose.runtime.key(key) {
                        val isDragging = draggingKey == key
                        val name = SOURCES.first { it.first == key }.second
                        val sourceEnabled = key in enabledSet
                        val p2p = key == "soulseek" || key == "trackers"
                        val status = when {
                            !sourceEnabled -> "Отключён"
                            key == "soulseek" && !soulseek -> "Без логина пропускается"
                            p2p && !lossless -> "Только «Как есть» и FLAC"
                            (key == "hires" || key == "ia" || key == "netease" || key == "bandcamp") && !lossless -> "Только lossless"
                            key == "zvuk" && !lossless -> "Только lossless"
                            key == "zvuk" && !zvukToken -> "Нужен токен"
                            // Hitmoz — только lossy: в FLAC-проходах пропускается
                            key == "hitmoz" && lossless -> "Только lossy"
                            active[key] == true -> "Доступен"
                            key == "vk" || key == "yandex" -> "Без входа пропускается"
                            else -> null
                        }

                        val liftedShape = RoundedCornerShape(if (isDragging) 14.dp else 0.dp)

                        androidx.compose.material3.Surface(
                            shape = liftedShape,
                            color = if (isDragging) liftedBg else cardBg,
                            shadowElevation = if (isDragging) 10.dp else 0.dp,
                            border = if (isDragging) androidx.compose.foundation.BorderStroke(1.dp, c.outlineVariant) else null,
                            modifier = Modifier
                                .fillMaxWidth()
                                .zIndex(if (isDragging) 10f else 0f)
                                .onGloballyPositioned { heights[key] = it.size.height }
                                .graphicsLayer {
                                    translationY = if (isDragging) dragOffset else 0f
                                    val sc = if (isDragging) 1.02f else 1f
                                    scaleX = sc
                                    scaleY = sc
                                }
                                .pointerInput(key) {
                                    detectDragGesturesAfterLongPress(
                                        onDragStart = {
                                            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                            draggingKey = key
                                            dragOffset = 0f
                                        },
                                        onDragEnd = {
                                            draggingKey = null
                                            dragOffset = 0f
                                            commitToCore()
                                        },
                                        onDragCancel = {
                                            draggingKey = null
                                            dragOffset = 0f
                                            commitToCore()
                                        },
                                        onDrag = { change, amount ->
                                            change.consume()
                                            dragOffset += amount.y
                                            var idx = workingOrder.indexOf(key)
                                            while (idx >= 0) {
                                                if (idx < workingOrder.lastIndex && dragOffset > 0f) {
                                                    val nextH = (heights[workingOrder[idx + 1]] ?: 0).toFloat()
                                                    if (nextH <= 0f || dragOffset <= nextH * 0.5f) break
                                                    val moved = workingOrder.toMutableList()
                                                    java.util.Collections.swap(moved, idx, idx + 1)
                                                    workingOrder = moved
                                                    dragOffset -= nextH
                                                    idx++
                                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                } else if (idx > 0 && dragOffset < 0f) {
                                                    val prevH = (heights[workingOrder[idx - 1]] ?: 0).toFloat()
                                                    if (prevH <= 0f || -dragOffset <= prevH * 0.5f) break
                                                    val moved = workingOrder.toMutableList()
                                                    java.util.Collections.swap(moved, idx, idx - 1)
                                                    workingOrder = moved
                                                    dragOffset += prevH
                                                    idx--
                                                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                                } else {
                                                    break
                                                }
                                            }
                                        },
                                    )
                                },
                        ) {
                            KitRow(
                                name,
                                status,
                                Icons.Rounded.DragHandle,
                                Tint.GRAY,
                                divider = !isDragging && i < workingOrder.lastIndex,
                                modifier = Modifier.alpha(if (sourceEnabled) 1f else 0.5f),
                            ) {
                                KitSwitch(sourceEnabled) { enabled ->
                                    val next = if (enabled) enabledSet + key else enabledSet - key
                                    enabledSet = next
                                    commitToCore(workingOrder, next)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SoulseekDialog(
    initialUsername: String,
    initialPassword: String,
    initialPort: Int,
    onSave: (String, String, Int) -> Unit,
    onDismiss: () -> Unit,
) {
    var username by remember(initialUsername) { mutableStateOf(initialUsername) }
    var password by remember(initialPassword) { mutableStateOf(initialPassword) }
    var portText by remember(initialPort) { mutableStateOf(initialPort.toString()) }
    val port = portText.ifBlank { "0" }.toIntOrNull()
    val validPort = port != null && port in 0..65535
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Soulseek") },
        text = {
            Column(
                Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    "Логин и пароль нужны для поиска отдельных FLAC-треков. Без них продолжают работать трекеры и magnet-ссылки. После смены учётных данных перезапустите приложение.",
                    style = MaterialTheme.typography.bodySmall,
                )
                KitTextField(username, { username = it }, "Логин", singleLine = true)
                androidx.compose.material3.OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("Пароль") },
                    singleLine = true,
                    visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation(),
                )
                KitTextField(portText, { portText = it.filter(Char::isDigit).take(5) }, "Входящий порт", singleLine = true)
                Text(
                    if (validPort) "0 — выбрать свободный порт автоматически" else "Порт должен быть от 0 до 65535",
                    color = if (validPort) MaterialTheme.colorScheme.onSurfaceVariant else MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        },
        confirmButton = {
            KitButton(
                "Сохранить",
                { onSave(username.trim(), password, port ?: 0) },
                kind = Btn.TEXT,
                enabled = validPort,
            )
        },
        dismissButton = { KitButton("Отмена", onDismiss, kind = Btn.TEXT) },
    )
}

/** Вход в Яндекс Музыку «по коду» (OAuth Device Flow): код устройства, подтверждение на ya.ru/device и поллинг. */
@Composable
private fun YandexCodeDialog(onLoggedIn: () -> Unit, onDismiss: () -> Unit) {
    val ctx = LocalContext.current
    var code by remember { mutableStateOf<String?>(null) }
    var url by remember { mutableStateOf("https://ya.ru/device") }
    var intervalSec by remember { mutableIntStateOf(5) }
    var status by remember { mutableStateOf("Получаю код…") }
    LaunchedEffect(Unit) {
        withContext(Dispatchers.IO) {
            try {
                val d = yandexStartDeviceAuth()
                code = d.userCode
                url = d.verificationUrl
                intervalSec = d.intervalSec.toInt()
                status = "Введите код на $url"
                val end = System.currentTimeMillis() + d.expiresInSec.toLong() * 1000
                while (System.currentTimeMillis() < end) {
                    delay(intervalSec.toLong() * 1000)
                    when (val r = yandexPollDeviceAuth(d.deviceCode)) {
                        YandexDevicePollStatus.Pending -> {}
                        YandexDevicePollStatus.Success -> {
                            onLoggedIn()
                            return@withContext
                        }
                        YandexDevicePollStatus.Expired -> {
                            status = "Время на вход вышло — попробуйте ещё раз"
                            return@withContext
                        }
                        is YandexDevicePollStatus.Error -> {
                            status = "Вход не удался: ${r.reason}"
                            return@withContext
                        }
                    }
                }
                status = "Время на вход вышло — попробуйте ещё раз"
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                status = "Ошибка: ${e.text()}"
            }
        }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Яндекс Музыка") },
        text = {
            Column(Modifier.heightIn(max = 460.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(status, style = MaterialTheme.typography.bodySmall)
                code?.let { c ->
                    Text(
                        c,
                        style = MaterialTheme.typography.displaySmall,
                        color = MaterialTheme.colorScheme.primary,
                        fontFamily = FontFamily.Monospace,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        },
        confirmButton = {
            KitButton(
                "Скопировать и открыть ya.ru/device",
                {
                    code?.let { c ->
                        (ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager)
                            .setPrimaryClip(ClipData.newPlainText("код яндекса", c))
                        runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
                    }
                },
                kind = Btn.TEXT,
                enabled = code != null,
            )
        },
        dismissButton = { KitButton("Закрыть", onDismiss, kind = Btn.TEXT) },
    )
}

/** Диалог токена ARL Deezer: со своим аккаунтом источник отдаёт FLAC, без него — общедоступные токены. */
@Composable
private fun DeezerArlDialog(
    initialArl: String,
    onSave: (String) -> Unit,
    onClear: () -> Unit,
    onDismiss: () -> Unit,
) {
    var arl by remember(initialArl) { mutableStateOf(initialArl) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Deezer (ARL)") },
        text = {
            Column(
                Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    "Токен своего аккаунта Deezer: с ним Deezer отдаёт FLAC. Взять: deezer.com → войти → F12 → Application → Cookies → arl",
                    style = MaterialTheme.typography.bodySmall,
                )
                KitTextField(arl, { arl = it }, "ARL (192 hex)", singleLine = true)
            }
        },
        confirmButton = { KitButton("Сохранить", { onSave(arl) }, kind = Btn.TEXT) },
        dismissButton = {
            Row {
                KitButton("Очистить", onClear, kind = Btn.TEXT)
                KitButton("Отмена", onDismiss, kind = Btn.TEXT)
            }
        },
    )
}

/** Диалог общего токена (NetEase MUSIC_U, токен «Звука»): secret одной строкой, с очисткой. */
@Composable
private fun TokenDialog(
    title: String,
    hint: String,
    initial: String,
    onSave: (String) -> Unit,
    onClear: () -> Unit,
    onDismiss: () -> Unit,
) {
    var token by remember(initial) { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(
                Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(hint, style = MaterialTheme.typography.bodySmall)
                KitTextField(token, { token = it }, "токен", singleLine = true)
            }
        },
        confirmButton = { KitButton("Сохранить", { onSave(token) }, kind = Btn.TEXT) },
        dismissButton = {
            Row {
                KitButton("Очистить", onClear, kind = Btn.TEXT)
                KitButton("Отмена", onDismiss, kind = Btn.TEXT)
            }
        },
    )
}

/** Диалог SOCKS-прокси для P2P-движка (Soulseek + BitTorrent). */
@Composable
private fun P2pSocksDialog(
    initialSocks: String,
    onSave: (String) -> Unit,
    onClear: () -> Unit,
    onDismiss: () -> Unit,
) {
    var socks by remember(initialSocks) { mutableStateOf(initialSocks) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("P2P через SOCKS") },
        text = {
            Column(
                Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    "Прокси для P2P-трафика (Soulseek + BitTorrent): прячет peer-рукопожатия от провайдера. Укажите адрес локального прокси вашего VPN-приложения — обычно 127.0.0.1:10808 (порт смотрите в настройках Happ/v2rayNG, SOCKS, не HTTP). Пустое поле — работает напрямую. Применяется после перезапуска приложения.",
                    style = MaterialTheme.typography.bodySmall,
                )
                KitTextField(socks, { socks = it }, "127.0.0.1:10808", singleLine = true)
                Text(
                    "Формат: host:port или socks5://логин:пароль@host:port. На ПК пустое поле ищет прокси автоматически.",
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        },
        confirmButton = { KitButton("Сохранить", { onSave(socks) }, kind = Btn.TEXT) },
        dismissButton = {
            Row {
                KitButton("Очистить", onClear, kind = Btn.TEXT)
                KitButton("Отмена", onDismiss, kind = Btn.TEXT)
            }
        },
    )
}

/** Диалог Torznab (Prowlarr/Jackett): адреса API и общий ключ, кнопка проверки t=caps. */
@Composable
private fun TorznabDialog(
    initialUrl: String,
    initialKey: String,
    onSave: (String, String) -> Unit,
    onClear: () -> Unit,
    onDismiss: () -> Unit,
) {
    var url by remember(initialUrl) { mutableStateOf(initialUrl) }
    var key by remember(initialKey) { mutableStateOf(initialKey) }
    var checking by remember { mutableStateOf(false) }
    var checkResult by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    fun check() {
        val u = url.trim()
        if (u.isEmpty() || checking) return
        checking = true
        checkResult = null
        scope.launch(Dispatchers.IO) {
            val result = try {
                "Проверено: " + io.github.vivegass.vgd.core.torznabCheck(u, key.trim())
            } catch (e: Throwable) {
                e.text()
            }
            checkResult = result
            checking = false
        }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Torznab (Prowlarr/Jackett)") },
        text = {
            Column(
                Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    "Адреса API индексаторов: Prowlarr (/api/v1/search) или Jackett (/api). Несколько — через запятую или с новой строки. Ключ — общий apikey; пусто, если ключ уже внутри адреса.",
                    style = MaterialTheme.typography.bodySmall,
                )
                KitTextField(url, { url = it }, "Адрес Torznab", singleLine = true)
                androidx.compose.material3.OutlinedTextField(
                    value = key,
                    onValueChange = { key = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("Ключ (apikey)") },
                    singleLine = true,
                    visualTransformation = androidx.compose.ui.text.input.PasswordVisualTransformation(),
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    KitButton(if (checking) "Проверяю…" else "Проверить", { check() }, kind = Btn.TEXT, enabled = !checking && url.isNotBlank())
                    checkResult?.let {
                        Text(
                            it,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        },
        confirmButton = { KitButton("Сохранить", { onSave(url, key) }, kind = Btn.TEXT) },
        dismissButton = {
            Row {
                KitButton("Очистить", onClear, kind = Btn.TEXT)
                KitButton("Отмена", onDismiss, kind = Btn.TEXT)
            }
        },
    )
}

/** Диалог моста с пк: QR с камеры, ручной ввод адреса и кода, синхронизация и отключение. */
@Composable
private fun LanSheet(
    o: JSONObject,
    onScan: () -> Unit,
    onManual: (base: String, code: String) -> Unit,
    onSync: () -> Unit,
    onUnpair: () -> Unit,
    onDismiss: () -> Unit,
) {
    val paired = io.github.vivegass.vgd.Lan.paired(o)
    var manual by remember { mutableStateOf(false) }
    var base by remember { mutableStateOf(o.optString("lan_pc_url").removeSuffix("/").ifBlank { "" }) }
    var code by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(if (paired) "Компьютер: ${o.optString("lan_device_name").ifBlank { "пк" }}" else "Компьютер по сети") },
        text = {
            Column(
                Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (paired && !manual) {
                    Text(
                        "Пк: ${io.github.vivegass.vgd.Lan.base(o)}\nКуки аккаунтов и секретные настройки пк можно забрать на телефон, телефон может отправлять ему ссылки из «Поделиться».",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    KitRow("Забрать аккаунты с пк", subtitle = "YouTube, SoundCloud, Bandcamp, Яндекс, ARL, Soulseek, прокси", icon = Icons.Rounded.CloudDownload, tint = Tint.BLUE, nav = true, onClick = onSync)
                    KitRow("Подключить другой пк", icon = Icons.Rounded.QrCodeScanner, tint = Tint.GRAY, nav = true, onClick = { manual = true })
                    KitRow("Отключить", icon = Icons.Rounded.LinkOff, tint = Tint.RED, nav = true, onClick = onUnpair)
                } else {
                    Text(
                        "На пк откройте «Настройки → аккаунты и доступ → мост с телефоном», включите «приём с телефона» и покажите QR.",
                        style = MaterialTheme.typography.bodySmall,
                    )
                    KitRow("Сканировать QR", icon = Icons.Rounded.QrCodeScanner, tint = Tint.BLUE, nav = true, onClick = onScan)
                    KitTextField(base, { base = it }, "Адрес пк (192.168.1.5:38517)", singleLine = true)
                    KitTextField(code, { code = it }, "Одноразовый код с пк", singleLine = true)
                    Text(
                        "Ручной ввод — вместо камеры: адрес и код те же, что в QR.",
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        },
        confirmButton = {
            if (manual) {
                KitButton("Спариться", { onManual(base.trim(), code.trim()) }, kind = Btn.TEXT, enabled = base.isNotBlank() && code.isNotBlank())
            }
        },
        dismissButton = { KitButton("Закрыть", onDismiss, kind = Btn.TEXT) },
    )
}

// ---------- на телефоне: данные и системные окна ----------

/** Состояние проверки khinsider («ready»/«expired»/«none»); ядро может быть ещё не готово. */
internal fun khiStateNow(): String = runCatching { khinsiderState() }.getOrDefault("none")

@Composable
internal fun SettingsScreen(nav: @Composable () -> Unit, style: String, colors: String, onStyle: (String) -> Unit, onColors: (String) -> Unit) {
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var json by remember { mutableStateOf<JSONObject?>(null) }
    var env by remember { mutableStateOf(SettingsEnv(vkLogged = VkAgent.loggedIn(), hasCookies = LoginActivity.cookiesFile(ctx).isFile, battery = ignoresBattery(ctx))) }
    // готовность источников для шпаргалки (UniFFI-символ из ядра)
    var readiness by remember { mutableStateOf<io.github.vivegass.vgd.core.ReadinessInfo?>(null) }
    var plan by remember { mutableStateOf<List<MovePlan>?>(null) }
    var topicsOpen by remember { mutableStateOf(false) }
    // вход в Яндекс Музыку «по коду»: окно с кодом устройства и поллингом
    var yaDeviceOpen by remember { mutableStateOf(false) }
    val dark = MaterialTheme.colorScheme.isDark()
    LaunchedEffect(Unit) {
        withContext(Dispatchers.IO) {
            try {
                Vgd.core()
                json = JSONObject(settingsJson())
                val themes = runCatching {
                    themeList().map { t -> Triple(t.key, t.name, runCatching { schemeOfTheme(t.key, dark).primary }.getOrDefault(Color.Gray)) }
                }.getOrDefault(emptyList())
                val up = runCatching { io.github.vivegass.vgd.core.updatePrefs() }.getOrNull()
                env = env.copy(
                    appVersion = BuildConfig.VERSION_NAME,
                    updAuto = up?.auto ?: true,
                    updBeta = up?.beta ?: false,
                    ytdlp = ytdlpVersion() ?: "не найден",
                    yaLogged = runCatching { yandexLoggedIn() }.getOrDefault(false),
                    ytLogged = runCatching { accountLoggedIn("youtube") }.getOrDefault(false),
                    scLogged = runCatching { accountLoggedIn("soundcloud") }.getOrDefault(false),
                    bcLogged = runCatching { accountLoggedIn("bandcamp") }.getOrDefault(false),
                    khiState = khiStateNow(),
                    themes = themes,
                    version = "Very Good Downloader для Android ${BuildConfig.VERSION_NAME} · ядро ${io.github.vivegass.vgd.core.version()}\n${ctx.packageName}",
                )
            } catch (e: Throwable) {
                env = env.copy(ytdlp = "ошибка: ${e.text()}")
            }
        }
    }
    LifecycleResumeEffect(Unit) {
        env = env.copy(battery = ignoresBattery(ctx), vkLogged = VkAgent.loggedIn(), hasCookies = LoginActivity.cookiesFile(ctx).isFile, khiState = khiStateNow())
        scope.launch(Dispatchers.IO) {
            readiness = runCatching { io.github.vivegass.vgd.core.sourcesReadiness() }.getOrNull()
        }
        onPauseOrDispose { }
    }
    val cookies = LoginActivity.cookiesFile(ctx)
    fun saveNow(change: (JSONObject) -> Unit) {
        val o = json ?: return
        change(o)
        scope.launch(Dispatchers.IO) {
            try {
                saveSettingsJson(o.toString())
                Vgd.coreOrNull()?.reloadSettings()
            } catch (e: Throwable) {
                Vgd.addLog("Ошибка: настройки: ${e.text()}")
            }
        }
    }
    fun useCookies() = saveNow {
        it.put("cookies", "file")
        it.put("cookies_file", cookies.absolutePath)
    }
    val pickFolder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        val p = uri?.let { treeToPath(it) } ?: return@rememberLauncherForActivityResult
        saveNow { it.put("out_dir", p) }
    }
    val vkLogin = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        env = env.copy(vkLogged = VkAgent.loggedIn())
        saveNow { it.put("vk_search", env.vkLogged) }
    }
    val khiLogin = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        env = env.copy(khiState = khiStateNow())
    }
    fun accounts() = env.copy(
        hasCookies = cookies.isFile,
        ytLogged = runCatching { accountLoggedIn("youtube") }.getOrDefault(false),
        scLogged = runCatching { accountLoggedIn("soundcloud") }.getOrDefault(false),
        bcLogged = runCatching { accountLoggedIn("bandcamp") }.getOrDefault(false),
    )
    val ytLogin = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        env = accounts()
        if (cookies.isFile) useCookies()
        // Вошли — музыка YouTube Music сразу от аккаунта (Premium — AAC 256).
        if (env.ytLogged) saveNow { it.put("ytm_acc", true) }
    }
    val scLogin = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        env = accounts()
        if (env.scLogged) saveNow { it.put("sc_acc", true) }
    }
    val bcLogin = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        env = accounts()
        if (env.bcLogged) saveNow { it.put("bc_acc", true) }
    }
    val pickCookies = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        uri ?: return@rememberLauncherForActivityResult
        try {
            cookies.parentFile?.mkdirs()
            ctx.contentResolver.openInputStream(uri)?.use { inp -> cookies.outputStream().use { inp.copyTo(it) } }
            useCookies()
            runCatching { accountSaveNetscape("youtube", cookies.readText()) }
            env = accounts()
            Vgd.addLog("YouTube: cookies.txt загружен" + if (env.ytLogged) " — вход для музыки тоже" else "")
        } catch (e: Exception) {
            Vgd.addLog("Ошибка: cookies.txt: ${e.text()}")
        }
    }
    // QR с пк: камера вернула строку → спариться и запомнить адрес пк и токен.
    fun lanPairNow(base: String, code: String) {
        if (base.isBlank() || code.isBlank()) return
        scope.launch(Dispatchers.IO) {
            io.github.vivegass.vgd.Lan.pair(base, code)
                .onSuccess { token ->
                    saveNow {
                        it.put("lan_pc_url", base.trim())
                        it.put("lan_paired_token", token)
                    }
                    Vgd.addLog("Мост с пк: спарено (${base.trim()}) — «Забрать аккаунты с пк» перенесёт куки и секреты")
                }
                .onFailure { Vgd.addLog("Ошибка: мост с пк: ${it.text()}") }
        }
    }
    val lanScan = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        val text = r.data?.getStringExtra(io.github.vivegass.vgd.ScanActivity.RESULT_QR) ?: return@rememberLauncherForActivityResult
        val qr = io.github.vivegass.vgd.Lan.parseQr(text)
        if (qr != null) {
            lanPairNow(qr.baseUrl, qr.oneTimeCode)
        } else {
            // Ручной ввод из окна камеры: {"manual_base":…,"manual_code":…}
            runCatching { JSONObject(text) }.getOrNull()?.let { m ->
                lanPairNow(m.optString("manual_base"), m.optString("manual_code"))
            }
        }
    }
    val handler = object : SettingsHandler {
        override fun save(change: (JSONObject) -> Unit) = saveNow {}
        override fun pickFolder() = pickFolder.launch(null)
        override fun vkLogin(mode: String) = vkLogin.launch(LoginActivity.intent(ctx, LoginActivity.VK, mode))
        override fun khinsider() = khiLogin.launch(LoginActivity.intent(ctx, LoginActivity.KHINSIDER, LoginActivity.MODE_KHINSIDER))
        override fun vkLogout() {
            LoginActivity.logoutVk()
            env = env.copy(vkLogged = false)
            saveNow { it.put("vk_search", false) }
        }
        override fun youtubeLogin() = ytLogin.launch(LoginActivity.intent(ctx, LoginActivity.YOUTUBE))
        override fun soundcloud() {
            if (env.scLogged) {
                runCatching { accountLogout("soundcloud") }
                env = accounts()
                saveNow { it.put("sc_acc", false) }
            } else {
                scLogin.launch(LoginActivity.intent(ctx, LoginActivity.SOUNDCLOUD))
            }
        }
        override fun bandcamp() {
            if (env.bcLogged) {
                runCatching { accountLogout("bandcamp") }
                LoginActivity.logoutBandcamp()
                env = accounts()
                saveNow { it.put("bc_acc", false) }
            } else {
                bcLogin.launch(LoginActivity.intent(ctx, LoginActivity.BANDCAMP))
            }
        }
        override fun openSite(url: String) {
            runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
        }
        override fun pickCookies() = pickCookies.launch(arrayOf("text/plain", "*/*"))
        override fun clearCookies() {
            cookies.delete()
            runCatching { accountLogout("youtube") }
            env = accounts()
            saveNow {
                it.put("cookies", "none")
                it.put("ytm_acc", false)
            }
        }

        @SuppressLint("BatteryLife")
        override fun battery() {
            try {
                ctx.startActivity(Intent(AndroidSettings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + ctx.packageName)))
            } catch (_: Exception) {
                ctx.startActivity(Intent(AndroidSettings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
            }
        }

        override fun yandex() {
            if (env.yaLogged) {
                yandexLogout()
                env = env.copy(yaLogged = false)
                saveNow { it.put("yandex_acc", false) }
                return
            }
            if (env.yaCode != null) return
            scope.launch(Dispatchers.IO) {
                try {
                    val d = yandexStart()
                    env = env.copy(yaCode = d.userCode)
                    withContext(Dispatchers.Main) { runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(d.url))) } }
                    val end = System.currentTimeMillis() + d.expiresIn.toLong() * 1000
                    while (System.currentTimeMillis() < end) {
                        delay(d.interval.toLong() * 1000)
                        if (yandexPoll(d.deviceCode)) {
                            env = env.copy(yaLogged = true)
                            break
                        }
                    }
                } catch (e: Throwable) {
                    Vgd.addLog("Ошибка: вход в Яндекс: ${e.text()}")
                }
                env = env.copy(yaCode = null)
                if (env.yaLogged) saveNow { it.put("yandex_acc", true) }
            }
        }

        override fun yandexCodeLogin() {
            yaDeviceOpen = true
        }

        override fun updateYtdlp() {
            env = env.copy(updating = true)
            scope.launch(Dispatchers.IO) {
                val v = try {
                    io.github.vivegass.vgd.core.updateYtdlp()
                } catch (e: Throwable) {
                    Vgd.addLog("Ошибка: обновление yt-dlp: ${e.text()}")
                    ytdlpVersion() ?: "?"
                }
                env = env.copy(updating = false, ytdlp = v)
            }
        }

        override fun check() {
            env = env.copy(checking = true)
            scope.launch(Dispatchers.IO) {
                Vgd.addLog("Проверка: ролик 240p (Me at the zoo) и ролик 4K (Big Buck Bunny)…")
                try {
                    Vgd.core()
                    for (url in listOf("https://www.youtube.com/watch?v=jNQXAC9IVRw", "https://www.youtube.com/watch?v=aqz-KE-bpKQ")) {
                        Vgd.addLog("— $url")
                        io.github.vivegass.vgd.core.diagnose(url).forEach { Vgd.addLog(it) }
                    }
                } catch (e: Throwable) {
                    Vgd.addLog("Ошибка: проверка: ${e.text()}")
                }
                env = env.copy(checking = false)
            }
        }

        override fun sortFolder() {
            val root = json?.optString("out_dir") ?: return
            scope.launch(Dispatchers.IO) {
                plan = try {
                    Vgd.core()
                    sortPlan(root).ifEmpty {
                        Vgd.addLog("Разложить: в корне папки нет неразложенных видео, скачанных программой.")
                        null
                    }
                } catch (e: Throwable) {
                    Vgd.addLog("Ошибка: разложить: ${e.text()}")
                    null
                }
            }
        }

        override fun topics() {
            topicsOpen = true
        }

        override fun checkUpdate() = io.github.vivegass.vgd.Updater.check(ctx, manual = true)

        override fun updatePrefs(auto: Boolean, beta: Boolean) {
            env = env.copy(updAuto = auto, updBeta = beta)
            scope.launch(Dispatchers.IO) { io.github.vivegass.vgd.core.setUpdatePrefs(auto, beta) }
            io.github.vivegass.vgd.Updater.schedule(ctx, auto)
        }

        override fun lanPair(base: String, code: String) = lanPairNow(base, code)

        override fun lanScan() = lanScan.launch(Intent(ctx, io.github.vivegass.vgd.ScanActivity::class.java))

        override fun lanUnpair() = saveNow {
            it.put("lan_pc_url", "")
            it.put("lan_paired_token", "")
        }

        override fun lanSync() {
            val o = json
            scope.launch(Dispatchers.IO) {
                if (!io.github.vivegass.vgd.Lan.paired(o)) {
                    Vgd.addLog("Мост с пк: не настроен")
                    return@launch
                }
                io.github.vivegass.vgd.Lan.syncBundle(io.github.vivegass.vgd.Lan.base(o), o!!.optString("lan_paired_token"))
                    .onSuccess { payload ->
                        val files = io.github.vivegass.vgd.Lan.applyBundle(ctx, payload)
                        Vgd.addLog("Мост с пк: аккаунты и секреты перенесены (файлов: $files) — перезапуск не нужен")
                    }
                    .onFailure { Vgd.addLog("Ошибка: мост с пк: ${it.text()}") }
            }
        }
    }
    SettingsContent(json, env, handler, style, colors, onStyle, onColors, nav, readiness)
    plan?.let { p -> SortDialog(p, json?.optString("out_dir").orEmpty()) { plan = null } }
    if (topicsOpen) TopicsDialog { topicsOpen = false }
    if (yaDeviceOpen) {
        YandexCodeDialog(
            onLoggedIn = {
                yaDeviceOpen = false
                env = env.copy(yaLogged = true)
                saveNow { it.put("yandex_acc", true) }
            },
            onDismiss = { yaDeviceOpen = false },
        )
    }
}

// ---------- папка: системный выбор ----------

/** content://…/tree/primary:Download/X → /storage/emulated/0/Download/X (с «Доступом ко всем файлам» — обычный путь). */
internal fun treeToPath(uri: Uri): String? {
    val id = try { DocumentsContract.getTreeDocumentId(uri) } catch (_: Exception) { return null }
    val (vol, rel) = id.split(':', limit = 2).let { it[0] to it.getOrElse(1) { "" } }
    val root = if (vol.equals("primary", ignoreCase = true)) Environment.getExternalStorageDirectory().absolutePath else "/storage/$vol"
    return if (rel.isEmpty()) root else "$root/$rel"
}

internal fun ignoresBattery(ctx: Context): Boolean =
    (ctx.getSystemService(Context.POWER_SERVICE) as PowerManager).isIgnoringBatteryOptimizations(ctx.packageName)

// ---------- «Разложить папку» ----------

@Composable
private fun SortDialog(p: List<MovePlan>, root: String, onClose: () -> Unit) {
    val scope = rememberCoroutineScope()
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text("Разложить ${p.size} файл(ов)?") },
        text = {
            Column(Modifier.heightIn(max = 360.dp).verticalScroll(rememberScrollState())) {
                p.take(200).forEach { m ->
                    Text(File(m.from).name + " → " + m.to.removePrefix(root).trimStart('/'), style = MaterialTheme.typography.bodySmall)
                }
            }
        },
        confirmButton = {
            KitButton("Разложить", {
                onClose()
                scope.launch(Dispatchers.IO) { Vgd.addLog("Разложено файлов: ${sortApply(p)}") }
            }, kind = Btn.TEXT)
        },
        dismissButton = { KitButton("Отмена", onClose, kind = Btn.TEXT) },
    )
}

// ---------- категории (topics.json) ----------

@Composable
private fun TopicsDialog(onClose: () -> Unit) {
    var rows by remember { mutableStateOf(runCatching { topics() }.getOrDefault(emptyList()).map { it.name to it.keywords.joinToString(", ") }) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text("Категории") },
        text = {
            Column(Modifier.heightIn(max = 460.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Тема видео — по ключевым словам (название ×3, плейлист ×4, теги, ник канала). Выше — важнее.", style = MaterialTheme.typography.bodySmall)
                rows.forEachIndexed { i, (name, kw) ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            KitTextField(name, { v -> rows = rows.toMutableList().also { it[i] = v to kw } }, "Название", singleLine = true)
                            KitTextField(kw, { v -> rows = rows.toMutableList().also { it[i] = name to v } }, "Ключевые слова через запятую")
                        }
                        IconButton(onClick = { rows = rows.toMutableList().also { it.removeAt(i) } }) { Icon(Icons.Rounded.Close, contentDescription = "Убрать") }
                    }
                }
                Row {
                    KitButton("Добавить", { rows = rows + ("" to "") }, kind = Btn.TEXT)
                    KitButton("Как было", { rows = defaultTopics().map { it.name to it.keywords.joinToString(", ") } }, kind = Btn.TEXT)
                }
            }
        },
        confirmButton = {
            KitButton("Сохранить", {
                try {
                    saveTopics(rows.map { (n, k) -> Topic(n, k.split(',').map { it.trim() }.filter { it.isNotEmpty() }) })
                } catch (e: Throwable) {
                    Vgd.addLog("Ошибка: категории: ${e.text()}")
                }
                onClose()
            }, kind = Btn.TEXT)
        },
        dismissButton = { KitButton("Отмена", onClose, kind = Btn.TEXT) },
    )
}

/** Строка-переключатель вне группы (подписки). */
@Composable
internal fun Toggle(label: String, value: Boolean, onChange: (Boolean) -> Unit) {
    var v by remember(value) { mutableStateOf(value) }
    KitRow(label, onClick = { v = !v; onChange(v) }) { KitSwitch(v) }
}
